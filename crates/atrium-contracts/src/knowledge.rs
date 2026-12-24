//! Additive wire contracts for project/role knowledge documents, proposals and curation (P3-05).
//!
//! Validation delegates to the pure `atrium-core` knowledge rules so the wire layer, server and
//! tests share one definition of caps, stable keys, citations, role scopes and secret scanning.
//! General proposal requests can never select `active` status; lifecycle transitions are owned by
//! the server approval service and trusted curator service.
//!
//! `KnowledgeScope` is reused from the event contract registry so REST views and event payloads
//! serialize the same `project`/`role` values.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use atrium_core::knowledge as core_knowledge;
use atrium_core::knowledge::{
    KnowledgeCaps, KnowledgeCitation as CoreCitation, KnowledgeDocumentDraft,
    validate_decision_note, validate_proposal_draft as validate_core_proposal,
};

use crate::common::{ActorRef, CursorPage, Metadata};
use crate::ids::{AccountId, DesignDecisionId, KnowledgeDocumentId, ProjectId, RunId, TeamId};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue};

pub use crate::events::KnowledgeScope;

impl From<core_knowledge::KnowledgeScope> for KnowledgeScope {
    fn from(value: core_knowledge::KnowledgeScope) -> Self {
        match value {
            core_knowledge::KnowledgeScope::Project => Self::Project,
            core_knowledge::KnowledgeScope::Role => Self::Role,
        }
    }
}

impl From<KnowledgeScope> for core_knowledge::KnowledgeScope {
    fn from(value: KnowledgeScope) -> Self {
        match value {
            KnowledgeScope::Project => Self::Project,
            KnowledgeScope::Role => Self::Role,
        }
    }
}

/// Maximum knowledge title UTF-8 bytes (mirrors the core default).
pub const MAX_KNOWLEDGE_TITLE_BYTES: usize = core_knowledge::DEFAULT_MAX_TITLE_BYTES;
/// Maximum knowledge summary UTF-8 bytes (mirrors the core default).
pub const MAX_KNOWLEDGE_SUMMARY_BYTES: usize = core_knowledge::DEFAULT_MAX_SUMMARY_BYTES;
/// Maximum knowledge body UTF-8 bytes (mirrors the core default).
pub const MAX_KNOWLEDGE_BODY_BYTES: usize = core_knowledge::DEFAULT_MAX_BODY_BYTES;
/// Maximum complete document content UTF-8 bytes (title + summary + body).
pub const MAX_KNOWLEDGE_DOCUMENT_BYTES: usize = core_knowledge::DEFAULT_MAX_DOCUMENT_BYTES;
/// Maximum citations per knowledge document.
pub const MAX_KNOWLEDGE_CITATIONS: usize = core_knowledge::DEFAULT_MAX_CITATIONS;
/// Maximum citation label UTF-8 bytes.
pub const MAX_KNOWLEDGE_CITATION_LABEL_BYTES: usize =
    core_knowledge::DEFAULT_MAX_CITATION_LABEL_BYTES;
/// Maximum decision note UTF-8 bytes.
pub const MAX_KNOWLEDGE_DECISION_NOTE_BYTES: usize =
    core_knowledge::DEFAULT_MAX_DECISION_NOTE_BYTES;

/// Wire lifecycle status of a knowledge document/version.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeDocumentStatus {
    /// Proposed and waiting for human approval (never returned in active reads/prompts).
    Proposed,
    /// Active knowledge returned to reads and prompts.
    Active,
    /// Previously active version replaced by a newer version with the same stable key.
    Superseded,
    /// Human-rejected proposal.
    Rejected,
}

impl KnowledgeDocumentStatus {
    /// Every status in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Proposed,
        Self::Active,
        Self::Superseded,
        Self::Rejected,
    ];

    /// Returns the stable `snake_case` wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Active => "active",
            Self::Superseded => "superseded",
            Self::Rejected => "rejected",
        }
    }

    /// Parses a wire/query/database status name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "proposed" => Some(Self::Proposed),
            "active" => Some(Self::Active),
            "superseded" => Some(Self::Superseded),
            "rejected" => Some(Self::Rejected),
            _ => None,
        }
    }
}

impl fmt::Display for KnowledgeDocumentStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<core_knowledge::DocumentStatus> for KnowledgeDocumentStatus {
    fn from(value: core_knowledge::DocumentStatus) -> Self {
        match value {
            core_knowledge::DocumentStatus::Proposed => Self::Proposed,
            core_knowledge::DocumentStatus::Active => Self::Active,
            core_knowledge::DocumentStatus::Superseded => Self::Superseded,
            core_knowledge::DocumentStatus::Rejected => Self::Rejected,
        }
    }
}

impl From<KnowledgeDocumentStatus> for core_knowledge::DocumentStatus {
    fn from(value: KnowledgeDocumentStatus) -> Self {
        match value {
            KnowledgeDocumentStatus::Proposed => Self::Proposed,
            KnowledgeDocumentStatus::Active => Self::Active,
            KnowledgeDocumentStatus::Superseded => Self::Superseded,
            KnowledgeDocumentStatus::Rejected => Self::Rejected,
        }
    }
}

/// Origin of a knowledge document version.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeDocumentOrigin {
    /// Created through the general proposal path and activated only by human approval.
    Proposal,
    /// Created or updated by the trusted server-internal auto-curator.
    Curator,
}

impl KnowledgeDocumentOrigin {
    /// Returns the stable `snake_case` wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Proposal => "proposal",
            Self::Curator => "curator",
        }
    }

    /// Parses a persisted/wire origin name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "proposal" => Some(Self::Proposal),
            "curator" => Some(Self::Curator),
            _ => None,
        }
    }
}

impl fmt::Display for KnowledgeDocumentOrigin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Wire citation kind: typed entity reference or allowlisted HTTPS URL identifier.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeCitationKind {
    /// Project `UUIDv7` reference.
    Project,
    /// Task `UUIDv7` reference.
    Task,
    /// Run `UUIDv7` reference.
    Run,
    /// Artifact `UUIDv7` reference.
    Artifact,
    /// HTTPS URL identifier without userinfo/query/fragment.
    Url,
}

impl KnowledgeCitationKind {
    /// Every citation kind in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Project,
        Self::Task,
        Self::Run,
        Self::Artifact,
        Self::Url,
    ];

    /// Returns the stable `snake_case` wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Task => "task",
            Self::Run => "run",
            Self::Artifact => "artifact",
            Self::Url => "url",
        }
    }

    /// Parses a persisted/wire citation kind.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "project" => Some(Self::Project),
            "task" => Some(Self::Task),
            "run" => Some(Self::Run),
            "artifact" => Some(Self::Artifact),
            "url" => Some(Self::Url),
            _ => None,
        }
    }
}

impl fmt::Display for KnowledgeCitationKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<core_knowledge::CitationKind> for KnowledgeCitationKind {
    fn from(value: core_knowledge::CitationKind) -> Self {
        match value {
            core_knowledge::CitationKind::Project => Self::Project,
            core_knowledge::CitationKind::Task => Self::Task,
            core_knowledge::CitationKind::Run => Self::Run,
            core_knowledge::CitationKind::Artifact => Self::Artifact,
            core_knowledge::CitationKind::Url => Self::Url,
        }
    }
}

impl From<KnowledgeCitationKind> for core_knowledge::CitationKind {
    fn from(value: KnowledgeCitationKind) -> Self {
        match value {
            KnowledgeCitationKind::Project => Self::Project,
            KnowledgeCitationKind::Task => Self::Task,
            KnowledgeCitationKind::Run => Self::Run,
            KnowledgeCitationKind::Artifact => Self::Artifact,
            KnowledgeCitationKind::Url => Self::Url,
        }
    }
}

/// Wire citation attached to a knowledge document.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeCitation {
    /// Citation reference kind.
    pub kind: KnowledgeCitationKind,
    /// Canonical `UUIDv7` for entity kinds or an allowed HTTPS URL identifier for `url`.
    pub reference: String,
    /// Optional short human-readable label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl From<KnowledgeCitation> for CoreCitation {
    fn from(value: KnowledgeCitation) -> Self {
        Self {
            kind: value.kind.into(),
            reference: value.reference,
            label: value.label,
        }
    }
}

impl From<CoreCitation> for KnowledgeCitation {
    fn from(value: CoreCitation) -> Self {
        Self {
            kind: value.kind.into(),
            reference: value.reference,
            label: value.label,
        }
    }
}

impl Validate for KnowledgeCitation {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let draft = KnowledgeDocumentDraft {
            stable_key: None,
            scope: core_knowledge::KnowledgeScope::Project,
            role_key: None,
            title: "Citation validation".to_owned(),
            summary: None,
            body: "Citation validation body".to_owned(),
            citations: vec![self.clone().into()],
        };
        match core_knowledge::validate_document_fields(&draft, &KnowledgeCaps::default()) {
            Ok(_) => Vec::new(),
            Err(errors) => errors.iter().map(core_error_issue).collect(),
        }
    }
}

fn core_error_issue(error: &core_knowledge::KnowledgeError) -> ValidationIssue {
    ValidationIssue::body(error.path(), error.code(), error.message())
}

/// `POST /api/v1/projects/{project_id}/knowledge/proposals` request body.
///
/// Always creates a `Proposed` document; there is no status field on the request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposeKnowledgeRequest {
    /// Document title (1..=200 UTF-8 bytes).
    pub title: String,
    /// Optional summary (at most 1024 UTF-8 bytes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Document body (1..=8192 UTF-8 bytes).
    pub body: String,
    /// Document scope (`project` or `role`).
    pub scope: KnowledgeScope,
    /// Canonical role key (`orchestrator`, `designer`, `programmer`, `reviewer`, `qa`) for role scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Optional team scope restricting the document to one team (omitted = project-wide).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Optional stable key for supersede chains; curator keys are reserved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_key: Option<String>,
    /// Optional typed citations (at most 16).
    #[serde(default)]
    pub citations: Vec<KnowledgeCitation>,
}

impl ProposeKnowledgeRequest {
    /// Converts the request into the pure core draft representation.
    #[must_use]
    pub fn to_core_draft(&self) -> KnowledgeDocumentDraft {
        KnowledgeDocumentDraft {
            stable_key: self.stable_key.clone(),
            scope: self.scope.into(),
            role_key: self.role_key.clone(),
            title: self.title.clone(),
            summary: self.summary.clone(),
            body: self.body.clone(),
            citations: self.citations.iter().cloned().map(Into::into).collect(),
        }
    }

    /// Validates using the shared pure core rules, returning normalized content or errors.
    ///
    /// # Errors
    ///
    /// Returns sorted validation issues for caps, scope/role, citations, stable keys or secrets.
    pub fn validate_core(
        &self,
    ) -> Result<core_knowledge::ValidatedKnowledgeDocument, Vec<ValidationIssue>> {
        validate_core_proposal(&self.to_core_draft(), &KnowledgeCaps::default()).map_err(|errors| {
            let mut issues: Vec<ValidationIssue> = errors.iter().map(core_error_issue).collect();
            crate::validation::sort_issues(&mut issues);
            issues
        })
    }
}

impl Validate for ProposeKnowledgeRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        validate_core_proposal(&self.to_core_draft(), &KnowledgeCaps::default()).map_or_else(
            |errors| errors.iter().map(core_error_issue).collect(),
            |_| Vec::new(),
        )
    }
}

/// Query parameters for `GET /api/v1/projects/{project_id}/knowledge`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque keyset cursor returned as `next_cursor` by a previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Status filters; omitted means `active` only.
    #[serde(default)]
    pub status: Vec<KnowledgeDocumentStatus>,
    /// Optional scope filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<KnowledgeScope>,
    /// Optional role key filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Optional team scope filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Optional exact stable key filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_key: Option<String>,
}

impl Validate for KnowledgeListQuery {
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
        if self.status.len() > KnowledgeDocumentStatus::ALL.len() {
            issues.push(ValidationIssue::query(
                "/status",
                "out_of_range",
                "Too many status filters.",
            ));
        }
        if let Some(role_key) = self.role_key.as_deref()
            && !core_knowledge::is_canonical_role_key(role_key)
        {
            issues.push(ValidationIssue::query(
                "/role_key",
                "invalid_enum",
                "Role key must be orchestrator, designer, programmer, reviewer or qa.",
            ));
        }
        if let Some(stable_key) = self.stable_key.as_deref()
            && !core_knowledge::is_valid_stable_key(stable_key)
        {
            issues.push(ValidationIssue::query(
                "/stable_key",
                "invalid_format",
                "Stable key must be 1-64 lowercase letters, digits and single hyphens.",
            ));
        }
        issues
    }
}

/// Cursor-paginated knowledge document list response.
pub type KnowledgePage = CursorPage<KnowledgeDocumentView>;

/// Curator provenance exposed on curated document views (no content or secrets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KnowledgeCurationView {
    /// Trusted actor label (for example `orchestrator`).
    pub actor: String,
    /// Internal source/path label (for example `auto_curator`).
    pub source: String,
    /// Optional caller-supplied idempotency key for the curator write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// Knowledge document/version read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KnowledgeDocumentView {
    /// Document id.
    pub id: KnowledgeDocumentId,
    /// Owning project id.
    pub project_id: ProjectId,
    /// Optional stable key for supersede chains.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_key: Option<String>,
    /// Document scope.
    pub scope: KnowledgeScope,
    /// Canonical role key for role-scoped documents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Team scope when restricted to one team (omitted = project-wide).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Run that produced this proposal when extracted from run evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_run_id: Option<RunId>,
    /// Design decision that produced this proposal when proposed from a design approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_design_decision_id: Option<DesignDecisionId>,
    /// Lifecycle status.
    pub status: KnowledgeDocumentStatus,
    /// Origin of this version (`proposal` or `curator`).
    pub origin: KnowledgeDocumentOrigin,
    /// Document title.
    pub title: String,
    /// Optional summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Document body.
    pub body: String,
    /// Typed citations in canonical deterministic order.
    #[serde(default)]
    pub citations: Vec<KnowledgeCitation>,
    /// UTF-8 bytes of title + summary + body.
    pub content_bytes: u64,
    /// Version number within a stable-key chain (starts at 1).
    pub version: u32,
    /// Previous active version superseded by this version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supersedes_id: Option<KnowledgeDocumentId>,
    /// Replacement version that superseded this version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<KnowledgeDocumentId>,
    /// Proposing account (absent for curator-created versions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Human approver account (absent for curator-created versions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_by: Option<AccountId>,
    /// Approval timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_at: Option<Timestamp>,
    /// Rejecting account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejected_by: Option<AccountId>,
    /// Rejection timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejected_at: Option<Timestamp>,
    /// Bounded human rejection/approval note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_note: Option<String>,
    /// Trusted curator provenance for curated versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curation: Option<KnowledgeCurationView>,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// `POST .../knowledge/{document_id}/approve` and `/reject` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeDecisionRequest {
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
    /// Optional bounded decision note (shown for rejection; audited without content bodies).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Validate for KnowledgeDecisionRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        match validate_decision_note(self.note.as_deref()) {
            Ok(_) => Vec::new(),
            Err(error) => vec![core_error_issue(&error)],
        }
    }
}

/// History action recorded for an immutable knowledge document version/transition.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeHistoryAction {
    /// Proposal created as `Proposed`.
    Proposed,
    /// Human approval activated a proposal.
    Approved,
    /// Human rejection rejected a proposal.
    Rejected,
    /// A version was superseded by a newer active version.
    Superseded,
    /// Trusted auto-curator created or updated an allowlisted guideline.
    Curated,
}

impl KnowledgeHistoryAction {
    /// Returns the stable `snake_case` wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Superseded => "superseded",
            Self::Curated => "curated",
        }
    }

    /// Parses a persisted action name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "proposed" => Some(Self::Proposed),
            "approved" => Some(Self::Approved),
            "rejected" => Some(Self::Rejected),
            "superseded" => Some(Self::Superseded),
            "curated" => Some(Self::Curated),
            _ => None,
        }
    }
}

impl fmt::Display for KnowledgeHistoryAction {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// One immutable history entry for a knowledge document version/transition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KnowledgeHistoryEntryView {
    /// Action/transition recorded.
    pub action: KnowledgeHistoryAction,
    /// Resulting document status.
    pub status_after: KnowledgeDocumentStatus,
    /// Version number after the transition.
    pub version: u32,
    /// Actor that performed the action.
    pub actor: ActorRef,
    /// Internal provenance metadata (no content, no secrets).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<Metadata>,
    /// Predecessor version superseded by this version, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supersedes_id: Option<KnowledgeDocumentId>,
    /// Replacement version that superseded this version, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<KnowledgeDocumentId>,
    /// Optional human decision note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Timestamp of the transition.
    pub created_at: Timestamp,
}

/// Version/supersede chain and immutable history for a knowledge document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KnowledgeHistoryView {
    /// Document id requested.
    pub document_id: KnowledgeDocumentId,
    /// Owning project id.
    pub project_id: ProjectId,
    /// Stable key when the document belongs to a keyed chain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_key: Option<String>,
    /// Scope of the requested document.
    pub scope: KnowledgeScope,
    /// Role key of the requested document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Visible versions in the supersede chain, oldest first.
    #[serde(default)]
    pub versions: Vec<KnowledgeDocumentView>,
    /// Immutable history entries, oldest first.
    #[serde(default)]
    pub history: Vec<KnowledgeHistoryEntryView>,
}

/// One bounded, redacted active knowledge entry returned by the active-slice read endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KnowledgeActiveDocumentView {
    /// Document id.
    pub document_id: KnowledgeDocumentId,
    /// Optional stable key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_key: Option<String>,
    /// Document scope.
    pub scope: KnowledgeScope,
    /// Role key for role-scoped entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Team scope when restricted to one team (omitted = project-wide).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Bounded redacted title.
    pub title: String,
    /// Bounded redacted summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Bounded redacted body.
    pub body: String,
    /// Typed citations attached to the entry.
    #[serde(default)]
    pub citations: Vec<KnowledgeCitation>,
    /// UTF-8 bytes of this bounded entry.
    pub content_bytes: u64,
    /// Persisted revision.
    pub revision: u64,
}

/// Active knowledge slice for a project and optional role (Active documents only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KnowledgeActiveSliceView {
    /// Project id requested.
    pub project_id: ProjectId,
    /// Role key requested (`None` selects project-scoped guidance only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Team scope requested (`None` selects project-wide guidance only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Ordered bounded active entries.
    #[serde(default)]
    pub documents: Vec<KnowledgeActiveDocumentView>,
    /// Total UTF-8 bytes across included entries.
    pub total_bytes: u64,
    /// True when any entry was dropped or truncated to satisfy caps.
    pub truncated: bool,
}
