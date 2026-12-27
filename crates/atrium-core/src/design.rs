//! Pure Design Studio lifecycle, variant, human-decision, render-job and handoff rules (P4-06).
//!
//! Design Studio is **human-only**: studies, rounds and variants move through deterministic
//! states and only a human session or human PAT with `design:decide` may record brief or variant
//! decisions. Agents, workers, MCP clients and server automation never decide and no design
//! mutation ever enqueues a merge or auto-merges a design branch/task.
//!
//! The module is deliberately I/O-free so the server, worker-facing helpers and tests share one
//! definition of the state machines, caps, failure classification and implementation handoff.
//!
//! # State mapping
//!
//! The richer study workflow state maps onto the legacy wire `DesignStudyStatus` values:
//! `Draft -> draft`, `BriefApproved -> brief_ready`, `Rendering -> rendering`,
//! `VariantsReady -> awaiting_decision`, `RevisionRequested -> brief_ready`, `Approved -> approved`,
//! `Rejected -> rejected`, `Archived -> rejected` (read-only legacy mapping; `state` is the
//! authoritative richer value).

use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::failure::{FailureClass, FailureReason, RunFailureClassifier};
use crate::model::TaskKind;
use crate::redaction::{RedactionConfig, bound_text};

/// Maximum study title characters.
pub const MAX_STUDY_TITLE_CHARS: usize = 200;
/// Maximum brief text characters.
pub const MAX_BRIEF_CHARS: usize = 16_000;
/// Maximum comment/note characters.
pub const MAX_COMMENT_CHARS: usize = 4_000;
/// Maximum decision feedback characters.
pub const MAX_FEEDBACK_CHARS: usize = 8_000;
/// Maximum variant display-name characters.
pub const MAX_VARIANT_NAME_CHARS: usize = 120;
/// Maximum variants requested in one render plan.
pub const MAX_VARIANTS_PER_RENDER: usize = 8;
/// Maximum active render jobs per study.
pub const MAX_ACTIVE_RENDER_JOBS_PER_STUDY: u32 = 1;
/// Maximum infrastructure render attempts before requiring human remediation.
pub const MAX_RENDER_INFRA_ATTEMPTS: u32 = 3;
/// Maximum task-attributable render attempts before requiring human remediation.
pub const MAX_RENDER_TASK_ATTEMPTS: u32 = 2;
/// Minimum candidate variants produced by one deterministic design generation job.
pub const MIN_GENERATION_VARIANTS: usize = 2;
/// Maximum candidate variants produced by one deterministic design generation job.
pub const MAX_GENERATION_VARIANTS: usize = 3;
/// Maximum infrastructure generation attempts before requiring human remediation.
pub const MAX_GENERATION_INFRA_ATTEMPTS: u32 = 3;
/// Maximum task-attributable generation attempts before requiring human remediation.
pub const MAX_GENERATION_TASK_ATTEMPTS: u32 = 2;

/// Kind of principal attempting a human-only Design Studio action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignActorKind {
    /// Interactive browser/desktop session cookie.
    HumanSession,
    /// Human-owned personal access token.
    HumanPat,
    /// Agent/worker machine token.
    Agent,
    /// Registered worker execution identity.
    Worker,
    /// Server/system automation.
    System,
    /// MCP tool call (agents/MCP clients may never decide).
    Mcp,
}

impl DesignActorKind {
    /// Returns true only for human sessions and human-owned PATs.
    #[must_use]
    pub const fn is_human(self) -> bool {
        matches!(self, Self::HumanSession | Self::HumanPat)
    }

    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HumanSession => "human_session",
            Self::HumanPat => "human_pat",
            Self::Agent => "agent",
            Self::Worker => "worker",
            Self::System => "system",
            Self::Mcp => "mcp",
        }
    }
}

/// Principal facts evaluated by the human-only decision guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignDecisionActor {
    /// Principal/credential kind.
    pub kind: DesignActorKind,
    /// Owning human account id when account-backed.
    pub account_id: Option<Uuid>,
    /// Token read-only flag (always false for sessions).
    pub read_only: bool,
    /// Whether a PAT carries `design:decide` (ignored for sessions).
    pub has_decide_scope: bool,
    /// Whether the project role grants `DesignDecide`.
    pub project_role_allows_decide: bool,
}

impl DesignDecisionActor {
    /// Human browser/desktop session actor.
    #[must_use]
    pub const fn session(account_id: Uuid, project_role_allows_decide: bool) -> Self {
        Self {
            kind: DesignActorKind::HumanSession,
            account_id: Some(account_id),
            read_only: false,
            has_decide_scope: false,
            project_role_allows_decide,
        }
    }

    /// Human-owned PAT actor.
    #[must_use]
    pub const fn pat(
        account_id: Uuid,
        read_only: bool,
        has_decide_scope: bool,
        project_role_allows_decide: bool,
    ) -> Self {
        Self {
            kind: DesignActorKind::HumanPat,
            account_id: Some(account_id),
            read_only,
            has_decide_scope,
            project_role_allows_decide,
        }
    }

    /// Non-human or automation principal (must always be rejected for decisions).
    #[must_use]
    pub const fn non_human(kind: DesignActorKind) -> Self {
        Self {
            kind,
            account_id: None,
            read_only: false,
            has_decide_scope: false,
            project_role_allows_decide: false,
        }
    }
}

/// Human-only study workflow state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignStudyState {
    /// Brief is editable and awaiting human approval.
    Draft,
    /// Brief approved; ready to request a render/generation.
    BriefApproved,
    /// Automatic AI generation is queued/running.
    Generating,
    /// Render job requested/running.
    Rendering,
    /// Variants are ready for a human decision.
    VariantsReady,
    /// Human requested a revision; next round may be rendered/edited.
    RevisionRequested,
    /// A human approved a variant.
    Approved,
    /// A human rejected the study/variants; revision may be requested.
    Rejected,
    /// Automatic AI generation failed; failure is visible for retry/editing.
    GenerationFailed,
    /// Study archived/closed; read-only.
    Archived,
}

impl DesignStudyState {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::BriefApproved => "brief_approved",
            Self::Generating => "generating",
            Self::Rendering => "rendering",
            Self::VariantsReady => "variants_ready",
            Self::RevisionRequested => "revision_requested",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::GenerationFailed => "generation_failed",
            Self::Archived => "archived",
        }
    }

    /// Parses a persisted/wire workflow state.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "draft" => Some(Self::Draft),
            "brief_approved" => Some(Self::BriefApproved),
            "generating" => Some(Self::Generating),
            "rendering" => Some(Self::Rendering),
            "variants_ready" => Some(Self::VariantsReady),
            "revision_requested" => Some(Self::RevisionRequested),
            "approved" => Some(Self::Approved),
            "rejected" => Some(Self::Rejected),
            "generation_failed" => Some(Self::GenerationFailed),
            "archived" => Some(Self::Archived),
            _ => None,
        }
    }

    /// Maps the richer state to the legacy wire status (`draft`, `brief_ready`, ...).
    #[must_use]
    pub const fn legacy_status(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::BriefApproved | Self::Generating | Self::RevisionRequested => "brief_ready",
            Self::Rendering => "rendering",
            Self::VariantsReady => "awaiting_decision",
            Self::Approved => "approved",
            Self::Rejected | Self::Archived => "rejected",
            Self::GenerationFailed => "failed",
        }
    }
}

/// Round lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignRoundState {
    /// Draft round.
    Draft,
    /// Brief snapshot ready for rendering.
    BriefReady,
    /// Human requested a render; command queued.
    RenderRequested,
    /// Worker claimed the render command.
    Rendering,
    /// Variants were persisted.
    Ready,
    /// Render failed; may be retried or superseded by a new round.
    Failed,
    /// Superseded by a revision round.
    Superseded,
}

impl DesignRoundState {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::BriefReady => "brief_ready",
            Self::RenderRequested => "render_requested",
            Self::Rendering => "rendering",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::Superseded => "superseded",
        }
    }

    /// Parses a persisted/wire round state.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "draft" => Some(Self::Draft),
            "brief_ready" => Some(Self::BriefReady),
            "render_requested" => Some(Self::RenderRequested),
            "rendering" => Some(Self::Rendering),
            "ready" => Some(Self::Ready),
            "failed" => Some(Self::Failed),
            "superseded" => Some(Self::Superseded),
            _ => None,
        }
    }
}

/// Variant lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignVariantState {
    /// Requested/pending variant.
    Pending,
    /// Rendered and ready for human review.
    Ready,
    /// Approved/selected by a human.
    Approved,
    /// Rejected by a human.
    Rejected,
    /// Superseded by approval of another variant or a revision round.
    Superseded,
}

impl DesignVariantState {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Superseded => "superseded",
        }
    }

    /// Parses a persisted/wire variant state.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(Self::Pending),
            "ready" => Some(Self::Ready),
            "approved" => Some(Self::Approved),
            "rejected" => Some(Self::Rejected),
            "superseded" => Some(Self::Superseded),
            _ => None,
        }
    }

    /// Maps onto the legacy wire variant status; superseded maps to `rejected` for old clients.
    #[must_use]
    pub const fn legacy_status(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Approved => "approved",
            Self::Rejected | Self::Superseded => "rejected",
        }
    }
}

/// Human decision action (matches the contract `DesignDecisionKind` wire names).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignDecisionAction {
    /// Approve the study brief.
    ApproveBrief,
    /// Approve/select a rendered variant.
    ApproveVariant,
    /// Reject a rendered variant.
    RejectVariant,
    /// Request a revision/next round with feedback.
    RequestRevision,
}

impl DesignDecisionAction {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ApproveBrief => "approve_brief",
            Self::ApproveVariant => "approve_variant",
            Self::RejectVariant => "reject_variant",
            Self::RequestRevision => "request_revision",
        }
    }

    /// Corresponding decision verdict label persisted in `design_decisions.verdict`.
    #[must_use]
    pub const fn verdict(self) -> &'static str {
        match self {
            Self::ApproveBrief | Self::ApproveVariant => "approve",
            Self::RejectVariant => "reject",
            Self::RequestRevision => "request_revision",
        }
    }
}

/// Render job state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignRenderJobState {
    /// Waiting for a worker.
    Queued,
    /// Claimed/running on a worker.
    Running,
    /// Render succeeded; variants persisted.
    Succeeded,
    /// Render failed; may be retried by a human if retryable.
    Failed,
    /// Render cancelled.
    Cancelled,
}

impl DesignRenderJobState {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Parses a persisted/wire job state.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    /// True for terminal states.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

/// Design generation job state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignGenerationJobState {
    /// Waiting for supervisor dispatch / worker claim.
    Queued,
    /// Claimed/running on a worker.
    Running,
    /// Generated variants persisted.
    Succeeded,
    /// Failed with typed failure classification.
    Failed,
    /// Cancelled/superseded before completion.
    Cancelled,
}

impl DesignGenerationJobState {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Parses a persisted/wire job state.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    /// True for terminal states.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

/// Pure validation issue for design inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignIssue {
    /// JSON pointer path.
    pub path: String,
    /// Stable validator code.
    pub code: String,
    /// Short English message.
    pub message: String,
}

impl DesignIssue {
    fn new(path: impl Into<String>, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Typed design rule error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesignRuleError {
    /// A non-human principal attempted a human-only action.
    NonHumanActor,
    /// A human principal had no account id attached.
    MissingHumanAccount,
    /// A read-only PAT attempted a mutation/decision.
    ReadOnlyCredential,
    /// A PAT lacked `design:decide`.
    MissingDecideScope,
    /// The project role does not grant decision capability.
    RoleDenied,
    /// Study transition is not allowed from the current state.
    InvalidStudyTransition,
    /// Round transition is not allowed from the current state.
    InvalidRoundTransition,
    /// Variant transition is not allowed from the current state.
    InvalidVariantTransition,
    /// Render job transition is not allowed from the current state.
    InvalidRenderJobTransition,
    /// Request validation failed.
    Validation(Vec<DesignIssue>),
    /// A brief is required before approval/render.
    BriefRequired,
    /// The brief has not been approved by a human yet.
    BriefNotApproved,
    /// Requested action requires a rendered ready variant.
    NoReadyVariant,
    /// The referenced variant does not belong to the study/round or is not ready.
    VariantNotReady,
    /// The selected variant is missing or does not match.
    SelectedVariantMismatch,
    /// Study is not approved for handoff.
    StudyNotApproved,
    /// Variant is not approved for handoff.
    VariantNotApproved,
    /// Revision request requires non-empty human feedback.
    RevisionFeedbackRequired,
    /// A render plan exceeded a cap.
    RenderLimitExceeded(&'static str),
    /// Render job cannot be retried (non-retryable failure, wrong state or attempts exhausted).
    RenderNotRetryable,
}

impl fmt::Display for DesignRuleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonHumanActor => formatter.write_str("Design Studio decisions are human-only."),
            Self::MissingHumanAccount => {
                formatter.write_str("A human account is required for design decisions.")
            }
            Self::ReadOnlyCredential => formatter.write_str("Credential is read-only."),
            Self::MissingDecideScope => formatter.write_str("Token lacks design:decide scope."),
            Self::RoleDenied => formatter.write_str("Project role cannot make design decisions."),
            Self::InvalidStudyTransition => formatter.write_str("Invalid study state transition."),
            Self::InvalidRoundTransition => formatter.write_str("Invalid round state transition."),
            Self::InvalidVariantTransition => {
                formatter.write_str("Invalid variant state transition.")
            }
            Self::InvalidRenderJobTransition => {
                formatter.write_str("Invalid render job state transition.")
            }
            Self::Validation(_) => formatter.write_str("Design request validation failed."),
            Self::BriefRequired => formatter.write_str("A non-empty brief is required."),
            Self::BriefNotApproved => formatter.write_str("The brief must be approved first."),
            Self::NoReadyVariant => formatter.write_str("No ready variants are available."),
            Self::VariantNotReady => formatter.write_str("Variant is not ready for a decision."),
            Self::SelectedVariantMismatch => {
                formatter.write_str("Variant does not match the selected variant.")
            }
            Self::StudyNotApproved => formatter.write_str("Study is not approved."),
            Self::VariantNotApproved => formatter.write_str("Variant is not approved."),
            Self::RevisionFeedbackRequired => {
                formatter.write_str("Revision requests require feedback.")
            }
            Self::RenderLimitExceeded(what) => write!(formatter, "Render limit exceeded: {what}."),
            Self::RenderNotRetryable => formatter.write_str("Render job cannot be retried."),
        }
    }
}

impl std::error::Error for DesignRuleError {}

/// Checks a principal against the human-only Design Studio decision guard.
///
/// # Errors
///
/// Returns [`DesignRuleError`] for agent/worker/MCP/system actors, missing human account,
/// read-only PATs, PATs without `design:decide` and roles lacking decision permission.
pub fn authorize_design_decision(actor: &DesignDecisionActor) -> Result<(), DesignRuleError> {
    if !actor.kind.is_human() {
        return Err(DesignRuleError::NonHumanActor);
    }
    if actor.account_id.is_none() {
        return Err(DesignRuleError::MissingHumanAccount);
    }
    if actor.read_only {
        return Err(DesignRuleError::ReadOnlyCredential);
    }
    if actor.kind == DesignActorKind::HumanPat && !actor.has_decide_scope {
        return Err(DesignRuleError::MissingDecideScope);
    }
    if !actor.project_role_allows_decide {
        return Err(DesignRuleError::RoleDenied);
    }
    Ok(())
}

/// Validates study title and brief text (raw input before redaction).
#[must_use]
pub fn validate_brief_input(
    title: &str,
    brief: Option<&str>,
    brief_required: bool,
) -> Vec<DesignIssue> {
    let mut issues = Vec::new();
    let title_chars = title.chars().count();
    if title.trim().is_empty() {
        issues.push(DesignIssue::new(
            "/title",
            "required",
            "Title must not be empty.",
        ));
    } else if title_chars > MAX_STUDY_TITLE_CHARS {
        issues.push(DesignIssue::new(
            "/title",
            "too_long",
            format!("Must be at most {MAX_STUDY_TITLE_CHARS} characters."),
        ));
    }
    match brief {
        Some(text) => {
            let chars = text.chars().count();
            if chars > MAX_BRIEF_CHARS {
                issues.push(DesignIssue::new(
                    "/brief",
                    "too_long",
                    format!("Must be at most {MAX_BRIEF_CHARS} characters."),
                ));
            } else if brief_required && text.trim().is_empty() {
                issues.push(DesignIssue::new(
                    "/brief",
                    "required",
                    "Brief must not be empty.",
                ));
            }
        }
        None => {
            if brief_required {
                issues.push(DesignIssue::new(
                    "/brief",
                    "required",
                    "Brief must not be empty.",
                ));
            }
        }
    }
    issues
}

/// Redacts and bounds user-authored brief/comment/feedback text for storage.
#[must_use]
pub fn sanitize_design_text(input: &str, max_chars: usize) -> String {
    let redacted = RedactionConfig::default()
        .with_max_chars(max_chars)
        .redact_text(input);
    bound_text(&redacted, max_chars)
}

/// Extracts the user text from a historical Capture brief. The generated
/// section can include multiline pins from a different round or a video.
/// Only the verified selection supplies annotations. These markers never
/// identify a source for lookup or grant permission to read one.
#[must_use]
pub fn designer_brief(text: &str, title: &str) -> String {
    use crate::knowledge::is_canonical_uuid_v7;

    let text = text.trim();
    if !text.contains("Visual intake capture ")
        && !text.contains("Approved capture documentation (turn ")
    {
        return text.to_owned();
    }
    let mut lines = text.lines();
    let mut kept = Vec::new();
    while let Some(line) = lines.next() {
        if let Some((capture, round)) = line
            .trim()
            .strip_prefix("Visual intake capture ")
            .and_then(|value| value.strip_suffix(")."))
            .and_then(|value| value.split_once(" (round "))
            && is_canonical_uuid_v7(capture)
            && is_canonical_uuid_v7(round)
        {
            // A partial automatic description may end in the middle of a pin.
            // Do not interpret that tail as a separately authored instruction.
            let end = format!("), round {round}.");
            let mut remaining = lines.clone();
            let mut after = None;
            while let Some(candidate) = remaining.next() {
                if candidate
                    .trim()
                    .strip_prefix("Evidence artifacts: media ")
                    .and_then(|value| value.strip_suffix(&end))
                    .and_then(|value| value.split_once(" (sha256 "))
                    .is_some_and(|(media, _)| is_canonical_uuid_v7(media))
                {
                    after = Some(remaining.clone());
                }
            }
            let Some(after) = after else { break };
            lines = after;
            continue;
        }
        if line
            .trim()
            .strip_prefix("Approved capture documentation (turn ")
            .and_then(|value| value.strip_suffix("):"))
            .is_some_and(is_canonical_uuid_v7)
        {
            kept.push("Approved capture documentation:");
        } else {
            kept.push(line);
        }
    }
    let cleaned = kept.join("\n");
    if cleaned.trim().is_empty() {
        title.trim().to_owned()
    } else {
        cleaned.trim().to_owned()
    }
}

/// Validates a comment body.
///
/// # Errors
///
/// Returns [`DesignRuleError::Validation`] when the body is empty or exceeds the cap.
pub fn validate_comment_body(body: &str) -> Result<(), DesignRuleError> {
    let chars = body.chars().count();
    if body.trim().is_empty() {
        return Err(DesignRuleError::Validation(vec![DesignIssue::new(
            "/body",
            "required",
            "Comment body must not be empty.",
        )]));
    }
    if chars > MAX_COMMENT_CHARS {
        return Err(DesignRuleError::Validation(vec![DesignIssue::new(
            "/body",
            "too_long",
            format!("Must be at most {MAX_COMMENT_CHARS} characters."),
        )]));
    }
    Ok(())
}

/// Validates optional/required decision feedback.
///
/// # Errors
///
/// Returns [`DesignRuleError`] when required feedback is missing or feedback exceeds the cap.
pub fn validate_decision_feedback(
    feedback: Option<&str>,
    required: bool,
) -> Result<(), DesignRuleError> {
    match feedback {
        Some(text) => {
            if text.chars().count() > MAX_FEEDBACK_CHARS {
                return Err(DesignRuleError::Validation(vec![DesignIssue::new(
                    "/feedback",
                    "too_long",
                    format!("Must be at most {MAX_FEEDBACK_CHARS} characters."),
                )]));
            }
            if required && text.trim().is_empty() {
                return Err(DesignRuleError::RevisionFeedbackRequired);
            }
        }
        None if required => return Err(DesignRuleError::RevisionFeedbackRequired),
        None => {}
    }
    Ok(())
}

/// True when the study brief may be edited in the given state.
#[must_use]
pub const fn can_edit_brief(state: DesignStudyState) -> bool {
    matches!(
        state,
        DesignStudyState::Draft
            | DesignStudyState::BriefApproved
            | DesignStudyState::Generating
            | DesignStudyState::RevisionRequested
            | DesignStudyState::GenerationFailed
    )
}

/// Applies a human brief edit; editing a previously approved/revision brief resets it to draft
/// so a human must re-approve.
///
/// # Errors
///
/// Returns [`DesignRuleError::InvalidStudyTransition`] when the study is not editable.
pub fn apply_brief_edit(state: DesignStudyState) -> Result<DesignStudyState, DesignRuleError> {
    if !can_edit_brief(state) {
        return Err(DesignRuleError::InvalidStudyTransition);
    }
    Ok(DesignStudyState::Draft)
}

/// Pure study transition table.
#[must_use]
#[allow(clippy::unnested_or_patterns)]
pub const fn study_transition_allowed(from: DesignStudyState, to: DesignStudyState) -> bool {
    matches!(
        (from, to),
        (DesignStudyState::Draft, DesignStudyState::BriefApproved)
            | (DesignStudyState::Draft, DesignStudyState::Generating)
            | (DesignStudyState::Draft, DesignStudyState::RevisionRequested)
            | (DesignStudyState::Draft, DesignStudyState::Rejected)
            | (DesignStudyState::Draft, DesignStudyState::Archived)
            | (
                DesignStudyState::BriefApproved,
                DesignStudyState::Generating
            )
            | (DesignStudyState::BriefApproved, DesignStudyState::Rendering)
            | (
                DesignStudyState::BriefApproved,
                DesignStudyState::RevisionRequested
            )
            | (DesignStudyState::BriefApproved, DesignStudyState::Rejected)
            | (DesignStudyState::BriefApproved, DesignStudyState::Archived)
            | (DesignStudyState::Generating, DesignStudyState::Draft)
            | (
                DesignStudyState::Generating,
                DesignStudyState::BriefApproved
            )
            | (DesignStudyState::Generating, DesignStudyState::Rendering)
            | (
                DesignStudyState::Generating,
                DesignStudyState::VariantsReady
            )
            | (
                DesignStudyState::Generating,
                DesignStudyState::RevisionRequested
            )
            | (
                DesignStudyState::Generating,
                DesignStudyState::GenerationFailed
            )
            | (DesignStudyState::Generating, DesignStudyState::Archived)
            | (DesignStudyState::GenerationFailed, DesignStudyState::Draft)
            | (
                DesignStudyState::GenerationFailed,
                DesignStudyState::BriefApproved
            )
            | (
                DesignStudyState::GenerationFailed,
                DesignStudyState::Generating
            )
            | (
                DesignStudyState::GenerationFailed,
                DesignStudyState::RevisionRequested
            )
            | (
                DesignStudyState::GenerationFailed,
                DesignStudyState::Archived
            )
            | (DesignStudyState::Rendering, DesignStudyState::BriefApproved)
            | (DesignStudyState::Rendering, DesignStudyState::VariantsReady)
            | (DesignStudyState::Rendering, DesignStudyState::Archived)
            | (
                DesignStudyState::VariantsReady,
                DesignStudyState::Generating
            )
            | (DesignStudyState::VariantsReady, DesignStudyState::Approved)
            | (DesignStudyState::VariantsReady, DesignStudyState::Rejected)
            | (
                DesignStudyState::VariantsReady,
                DesignStudyState::RevisionRequested
            )
            | (DesignStudyState::VariantsReady, DesignStudyState::Archived)
            | (
                DesignStudyState::RevisionRequested,
                DesignStudyState::Rendering
            )
            | (DesignStudyState::RevisionRequested, DesignStudyState::Draft)
            | (
                DesignStudyState::RevisionRequested,
                DesignStudyState::BriefApproved
            )
            | (
                DesignStudyState::RevisionRequested,
                DesignStudyState::Archived
            )
            | (
                DesignStudyState::Rejected,
                DesignStudyState::RevisionRequested
            )
            | (DesignStudyState::Rejected, DesignStudyState::Archived)
            | (DesignStudyState::Approved, DesignStudyState::Archived)
    )
}

/// Validates a study state transition against the pure table.
///
/// # Errors
///
/// Returns [`DesignRuleError::InvalidStudyTransition`] when the transition is not allowed.
pub fn transition_study(
    from: DesignStudyState,
    to: DesignStudyState,
) -> Result<DesignStudyState, DesignRuleError> {
    if study_transition_allowed(from, to) {
        Ok(to)
    } else {
        Err(DesignRuleError::InvalidStudyTransition)
    }
}

/// Pure round transition table.
#[must_use]
#[allow(clippy::unnested_or_patterns)]
pub const fn round_transition_allowed(from: DesignRoundState, to: DesignRoundState) -> bool {
    matches!(
        (from, to),
        (DesignRoundState::Draft, DesignRoundState::BriefReady)
            | (DesignRoundState::Draft, DesignRoundState::Superseded)
            | (
                DesignRoundState::BriefReady,
                DesignRoundState::RenderRequested
            )
            | (DesignRoundState::BriefReady, DesignRoundState::Superseded)
            | (
                DesignRoundState::RenderRequested,
                DesignRoundState::Rendering
            )
            | (DesignRoundState::RenderRequested, DesignRoundState::Failed)
            | (
                DesignRoundState::RenderRequested,
                DesignRoundState::Superseded
            )
            | (DesignRoundState::RenderRequested, DesignRoundState::Ready)
            | (DesignRoundState::Rendering, DesignRoundState::Ready)
            | (DesignRoundState::Rendering, DesignRoundState::Failed)
            | (DesignRoundState::Rendering, DesignRoundState::Superseded)
            | (DesignRoundState::Failed, DesignRoundState::RenderRequested)
            | (DesignRoundState::Failed, DesignRoundState::Superseded)
            | (DesignRoundState::Ready, DesignRoundState::Superseded)
    )
}

/// Applies a round state transition.
///
/// # Errors
///
/// Returns [`DesignRuleError::InvalidRoundTransition`] for an invalid transition.
pub fn transition_round(
    from: DesignRoundState,
    to: DesignRoundState,
) -> Result<DesignRoundState, DesignRuleError> {
    if round_transition_allowed(from, to) {
        Ok(to)
    } else {
        Err(DesignRuleError::InvalidRoundTransition)
    }
}

/// Pure variant transition table.
#[must_use]
#[allow(clippy::unnested_or_patterns)]
pub const fn variant_transition_allowed(from: DesignVariantState, to: DesignVariantState) -> bool {
    matches!(
        (from, to),
        (DesignVariantState::Pending, DesignVariantState::Ready)
            | (DesignVariantState::Pending, DesignVariantState::Superseded)
            | (DesignVariantState::Pending, DesignVariantState::Rejected)
            | (DesignVariantState::Ready, DesignVariantState::Approved)
            | (DesignVariantState::Ready, DesignVariantState::Rejected)
            | (DesignVariantState::Ready, DesignVariantState::Superseded)
    )
}

/// Applies a variant state transition.
///
/// # Errors
///
/// Returns [`DesignRuleError::InvalidVariantTransition`] for an invalid transition.
pub fn transition_variant(
    from: DesignVariantState,
    to: DesignVariantState,
) -> Result<DesignVariantState, DesignRuleError> {
    if variant_transition_allowed(from, to) {
        Ok(to)
    } else {
        Err(DesignRuleError::InvalidVariantTransition)
    }
}

/// Pure render-job transition table.
#[must_use]
#[allow(clippy::unnested_or_patterns)]
pub const fn render_job_transition_allowed(
    from: DesignRenderJobState,
    to: DesignRenderJobState,
) -> bool {
    matches!(
        (from, to),
        (DesignRenderJobState::Queued, DesignRenderJobState::Running)
            | (DesignRenderJobState::Queued, DesignRenderJobState::Failed)
            | (
                DesignRenderJobState::Queued,
                DesignRenderJobState::Cancelled
            )
            | (
                DesignRenderJobState::Running,
                DesignRenderJobState::Succeeded
            )
            | (DesignRenderJobState::Running, DesignRenderJobState::Failed)
            | (
                DesignRenderJobState::Running,
                DesignRenderJobState::Cancelled
            )
            | (DesignRenderJobState::Failed, DesignRenderJobState::Queued)
            | (
                DesignRenderJobState::Failed,
                DesignRenderJobState::Cancelled
            )
    )
}

/// Applies a render job state transition.
///
/// # Errors
///
/// Returns [`DesignRuleError::InvalidRenderJobTransition`] for an invalid transition.
pub fn transition_render_job(
    from: DesignRenderJobState,
    to: DesignRenderJobState,
) -> Result<DesignRenderJobState, DesignRuleError> {
    if render_job_transition_allowed(from, to) {
        Ok(to)
    } else {
        Err(DesignRuleError::InvalidRenderJobTransition)
    }
}

/// Validates that a study may request a render (brief approved, non-empty, caps, concurrency).
///
/// # Errors
///
/// Returns the matching [`DesignRuleError`].
pub fn can_request_render(
    state: DesignStudyState,
    brief: Option<&str>,
    brief_approved: bool,
    active_jobs: u32,
    variant_count: usize,
) -> Result<(), DesignRuleError> {
    if !matches!(
        state,
        DesignStudyState::BriefApproved
            | DesignStudyState::Generating
            | DesignStudyState::RevisionRequested
    ) {
        return Err(DesignRuleError::BriefNotApproved);
    }
    if !brief_approved {
        return Err(DesignRuleError::BriefNotApproved);
    }
    let Some(brief) = brief.map(str::trim).filter(|text| !text.is_empty()) else {
        return Err(DesignRuleError::BriefRequired);
    };
    if brief.chars().count() > MAX_BRIEF_CHARS {
        return Err(DesignRuleError::Validation(vec![DesignIssue::new(
            "/brief",
            "too_long",
            format!("Must be at most {MAX_BRIEF_CHARS} characters."),
        )]));
    }
    if variant_count == 0 {
        return Err(DesignRuleError::Validation(vec![DesignIssue::new(
            "/variants",
            "required",
            "At least one variant is required.",
        )]));
    }
    if variant_count > MAX_VARIANTS_PER_RENDER {
        return Err(DesignRuleError::RenderLimitExceeded("max_variants"));
    }
    if active_jobs >= MAX_ACTIVE_RENDER_JOBS_PER_STUDY {
        return Err(DesignRuleError::RenderLimitExceeded("active_render_jobs"));
    }
    Ok(())
}

/// Outcome of evaluating a human design decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecisionOutcome {
    /// Study state after the decision.
    pub study_state: DesignStudyState,
    /// Variant state after the decision when a variant was involved.
    pub variant_state: Option<DesignVariantState>,
    /// True when other ready variants must become superseded.
    pub supersede_other_ready: bool,
    /// True when a new revision round should be created.
    pub creates_next_round: bool,
}

/// Evaluates a human decision against study/variant states.
///
/// `other_ready_variants` is the number of *other* ready variants in the study/round excluding
/// the variant being decided (used by `RejectVariant`).
///
/// # Errors
///
/// Returns the matching [`DesignRuleError`] when the decision is invalid in the current state.
#[allow(clippy::too_many_lines)]
pub fn evaluate_decision(
    study_state: DesignStudyState,
    variant_state: Option<DesignVariantState>,
    action: DesignDecisionAction,
    other_ready_variants: usize,
    feedback: Option<&str>,
) -> Result<DecisionOutcome, DesignRuleError> {
    match action {
        DesignDecisionAction::ApproveBrief => {
            if !matches!(
                study_state,
                DesignStudyState::Draft | DesignStudyState::Generating
            ) {
                return Err(DesignRuleError::InvalidStudyTransition);
            }
            Ok(DecisionOutcome {
                study_state: DesignStudyState::BriefApproved,
                variant_state: None,
                supersede_other_ready: false,
                creates_next_round: false,
            })
        }
        DesignDecisionAction::ApproveVariant => {
            if study_state != DesignStudyState::VariantsReady {
                return Err(DesignRuleError::NoReadyVariant);
            }
            if variant_state != Some(DesignVariantState::Ready) {
                return Err(DesignRuleError::VariantNotReady);
            }
            Ok(DecisionOutcome {
                study_state: DesignStudyState::Approved,
                variant_state: Some(DesignVariantState::Approved),
                supersede_other_ready: true,
                creates_next_round: false,
            })
        }
        DesignDecisionAction::RejectVariant => {
            if study_state != DesignStudyState::VariantsReady {
                return Err(DesignRuleError::NoReadyVariant);
            }
            if variant_state != Some(DesignVariantState::Ready) {
                return Err(DesignRuleError::VariantNotReady);
            }
            let next_study = if other_ready_variants == 0 {
                DesignStudyState::Rejected
            } else {
                DesignStudyState::VariantsReady
            };
            Ok(DecisionOutcome {
                study_state: next_study,
                variant_state: Some(DesignVariantState::Rejected),
                supersede_other_ready: false,
                creates_next_round: false,
            })
        }
        DesignDecisionAction::RequestRevision => {
            validate_decision_feedback(feedback, true)?;
            match study_state {
                DesignStudyState::Draft => Ok(DecisionOutcome {
                    study_state: DesignStudyState::Draft,
                    variant_state: None,
                    supersede_other_ready: false,
                    creates_next_round: false,
                }),
                DesignStudyState::BriefApproved
                | DesignStudyState::Generating
                | DesignStudyState::VariantsReady
                | DesignStudyState::Rejected
                | DesignStudyState::GenerationFailed => {
                    if variant_state.is_some_and(|state| state != DesignVariantState::Ready) {
                        return Err(DesignRuleError::VariantNotReady);
                    }
                    Ok(DecisionOutcome {
                        study_state: DesignStudyState::RevisionRequested,
                        variant_state: None,
                        supersede_other_ready: study_state == DesignStudyState::VariantsReady,
                        creates_next_round: true,
                    })
                }
                DesignStudyState::Rendering
                | DesignStudyState::RevisionRequested
                | DesignStudyState::Approved
                | DesignStudyState::Archived => Err(DesignRuleError::InvalidStudyTransition),
            }
        }
    }
}

/// Outcome of applying a variant decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VariantDecisionOutcome {
    /// Study state after the decision.
    pub study_state: DesignStudyState,
    /// Decided variant state.
    pub variant_state: DesignVariantState,
    /// True when other ready variants become superseded.
    pub supersede_other_ready: bool,
}

/// Applies an approve/reject variant decision.
///
/// # Errors
///
/// Returns the matching [`DesignRuleError`].
pub fn decide_variant(
    study_state: DesignStudyState,
    variant_state: DesignVariantState,
    action: DesignDecisionAction,
    other_ready_variants: usize,
) -> Result<VariantDecisionOutcome, DesignRuleError> {
    let outcome = evaluate_decision(
        study_state,
        Some(variant_state),
        action,
        other_ready_variants,
        None,
    )?;
    Ok(VariantDecisionOutcome {
        study_state: outcome.study_state,
        variant_state: outcome.variant_state.unwrap_or(variant_state),
        supersede_other_ready: outcome.supersede_other_ready,
    })
}

/// Validates a render failure classification using the shared core failure rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderFailureReview {
    /// Normalized error code (unknown codes become `protocol_error`).
    pub error_code: String,
    /// Shared failure reason mapped for this code.
    pub reason: FailureReason,
    /// Shared failure class (`infrastructure`, `task_attributable`, `configuration`, ...).
    pub class: FailureClass,
    /// Advisory retryability reported by worker/adapter.
    pub retryable: bool,
    /// True when the job may be retried (queued) within its classification budget.
    pub retry_allowed: bool,
    /// True only for non-infrastructure failures (render jobs never consume task attempts).
    pub consumes_task_attempt: bool,
    /// Next job state after this failure.
    pub next_state: DesignRenderJobState,
}

/// Maps a renderer protocol error code onto the shared [`FailureReason`].
#[must_use]
pub fn map_render_error_reason(code: &str) -> FailureReason {
    match code.trim().to_ascii_lowercase().as_str() {
        "timeout" | "lease_expired" | "lease_lost" => FailureReason::Timeout,
        "sandbox_unavailable" | "sandbox_start_failed" | "sandbox_limit_exceeded" => {
            FailureReason::SandboxUnavailable
        }
        "artifact_io_failed" | "hash_mismatch" => FailureReason::ArtifactIoFailed,
        "build_failed" => FailureReason::VerifyFailed,
        "config_invalid" | "validation_failed" | "capture_unavailable" => {
            FailureReason::ConfigurationFailed
        }
        "worker_offline" => FailureReason::WorkerOffline,
        _ => FailureReason::RendererEnvironmentFailed,
    }
}

/// Returns the proposed classification label for a renderer error code (protocol mapping).
#[must_use]
pub fn render_error_expected_classification(code: &str) -> FailureClass {
    match RunFailureClassifier::classify(map_render_error_reason(code), None) {
        FailureClass::Infrastructure => FailureClass::Infrastructure,
        FailureClass::Configuration => FailureClass::Configuration,
        FailureClass::TaskAttributable | FailureClass::ReviewRejection => {
            FailureClass::TaskAttributable
        }
    }
}

/// Validates and classifies a render failure, then applies bounded retry policy.
///
/// Unknown error codes or an adapter-proposed classification that contradicts the contract
/// mapping are normalized to `protocol_error` (infrastructure) per CONTRACTS §7.2. Infrastructure
/// failures never consume task attempts. `infra_attempts_after` / `task_attempts_after` are the
/// counters after counting this failure.
#[must_use]
pub fn classify_render_failure(
    raw_code: &str,
    proposed_classification: Option<&str>,
    retryable: bool,
    infra_attempts_after: u32,
    max_infra_attempts: u32,
    task_attempts_after: u32,
    max_task_attempts: u32,
) -> RenderFailureReview {
    let normalized = raw_code.trim().to_ascii_lowercase();
    let known = matches!(
        normalized.as_str(),
        "toolchain_missing"
            | "toolchain_mismatch"
            | "sandbox_unavailable"
            | "sandbox_start_failed"
            | "sandbox_limit_exceeded"
            | "timeout"
            | "oom"
            | "output_limit"
            | "renderer_crash"
            | "protocol_error"
            | "manifest_invalid"
            | "artifact_io_failed"
            | "hash_mismatch"
            | "build_failed"
            | "config_invalid"
            | "validation_failed"
            | "capture_unavailable"
            | "renderer_stale_build"
            | "lease_expired"
            | "lease_lost"
            | "worker_offline"
    );
    let mut code = if known {
        normalized
    } else {
        "protocol_error".to_owned()
    };
    let expected = render_error_expected_classification(&code);
    if let Some(proposed) = proposed_classification {
        let proposed_lower = proposed.trim().to_ascii_lowercase();
        let proposed_infrastructure = match proposed_lower.as_str() {
            "infrastructure" => Some(true),
            "task" | "task_attributable" | "configuration" => Some(false),
            _ => None,
        };
        if proposed_infrastructure != Some(expected.is_infrastructure()) {
            "protocol_error".clone_into(&mut code);
        }
    }
    let reason = map_render_error_reason(&code);
    let class = RunFailureClassifier::classify(reason, None);
    let retry_allowed = match class {
        FailureClass::Infrastructure => infra_attempts_after < max_infra_attempts.max(1),
        FailureClass::TaskAttributable => task_attempts_after < max_task_attempts.max(1),
        FailureClass::Configuration | FailureClass::ReviewRejection => false,
    };
    let next_state = if retry_allowed {
        DesignRenderJobState::Queued
    } else {
        DesignRenderJobState::Failed
    };
    RenderFailureReview {
        error_code: code,
        reason,
        class,
        retryable,
        retry_allowed,
        consumes_task_attempt: class.consumes_agent_attempt(),
        next_state,
    }
}

/// Checks whether an existing failed render job may be retried by a human.
///
/// # Errors
///
/// Returns [`DesignRuleError::RenderNotRetryable`] for wrong state, non-retryable failure or
/// exhausted attempt budgets.
pub fn can_retry_render_job(
    state: DesignRenderJobState,
    failure_class: Option<FailureClass>,
    retryable: bool,
    infra_attempts: u32,
    max_infra_attempts: u32,
    task_attempts: u32,
    max_task_attempts: u32,
) -> Result<(), DesignRuleError> {
    if state != DesignRenderJobState::Failed || !retryable {
        return Err(DesignRuleError::RenderNotRetryable);
    }
    let allowed = match failure_class {
        Some(FailureClass::Infrastructure) => infra_attempts < max_infra_attempts.max(1),
        Some(FailureClass::TaskAttributable) => task_attempts < max_task_attempts.max(1),
        _ => false,
    };
    if allowed {
        Ok(())
    } else {
        Err(DesignRuleError::RenderNotRetryable)
    }
}

/// Pure design generation job transition table (mirrors render job lifecycle).
#[must_use]
#[allow(clippy::unnested_or_patterns)]
pub const fn generation_job_transition_allowed(
    from: DesignGenerationJobState,
    to: DesignGenerationJobState,
) -> bool {
    matches!(
        (from, to),
        (
            DesignGenerationJobState::Queued,
            DesignGenerationJobState::Running
        ) | (
            DesignGenerationJobState::Queued,
            DesignGenerationJobState::Failed
        ) | (
            DesignGenerationJobState::Queued,
            DesignGenerationJobState::Cancelled
        ) | (
            DesignGenerationJobState::Running,
            DesignGenerationJobState::Succeeded
        ) | (
            DesignGenerationJobState::Running,
            DesignGenerationJobState::Failed
        ) | (
            DesignGenerationJobState::Running,
            DesignGenerationJobState::Cancelled
        ) | (
            DesignGenerationJobState::Failed,
            DesignGenerationJobState::Queued
        ) | (
            DesignGenerationJobState::Failed,
            DesignGenerationJobState::Cancelled
        )
    )
}

/// Applies a design generation job state transition.
///
/// # Errors
///
/// Returns [`DesignRuleError::InvalidRenderJobTransition`] for an invalid transition.
pub fn transition_generation_job(
    from: DesignGenerationJobState,
    to: DesignGenerationJobState,
) -> Result<DesignGenerationJobState, DesignRuleError> {
    if generation_job_transition_allowed(from, to) {
        Ok(to)
    } else {
        Err(DesignRuleError::InvalidRenderJobTransition)
    }
}

/// Validates a generation failure using the shared core failure rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerationFailureReview {
    /// Normalized error code (unknown codes become `protocol_error`).
    pub error_code: String,
    /// Shared failure reason mapped for this code.
    pub reason: FailureReason,
    /// Shared failure class (`infrastructure`, `task_attributable`, `configuration`, ...).
    pub class: FailureClass,
    /// Advisory retryability reported by worker.
    pub retryable: bool,
    /// True when the job may be retried within its classification budget.
    pub retry_allowed: bool,
    /// True only for non-infrastructure failures (generation jobs never consume task attempts
    /// for infrastructure-shaped failures).
    pub consumes_task_attempt: bool,
    /// Next job state after this failure.
    pub next_state: DesignGenerationJobState,
}

/// Maps a generation/OpenCode error code onto the shared [`FailureReason`].
#[must_use]
pub fn map_generation_error_reason(code: &str) -> FailureReason {
    match code.trim().to_ascii_lowercase().as_str() {
        "worker_offline" => FailureReason::WorkerOffline,
        "timeout" | "opencode_timeout" | "lease_expired" | "lease_lost" => FailureReason::Timeout,
        "worktree_failed" | "worktree_locked" | "worktree_dirty" | "worktree_conflict" => {
            FailureReason::WorktreeFailed
        }
        "sandbox_unavailable"
        | "sandbox_start_failed"
        | "sandbox_limit_exceeded"
        | "oom"
        | "output_limit" => FailureReason::SandboxUnavailable,
        "artifact_io_failed" | "hash_mismatch" | "io_failed" => FailureReason::ArtifactIoFailed,
        "opencode_cancelled" | "opencode_interrupted" | "cancelled" => {
            FailureReason::Infrastructure
        }
        "opencode_config_invalid"
        | "designer_model_required"
        | "generation_plan_invalid"
        | "generation_plan_unreadable"
        | "generation_payload_too_large"
        | "config_invalid"
        | "validation_failed"
        | "model_unavailable"
        | "model_provider_substituted"
        | "model_identity_substituted"
        | "model_identity_missing"
        | "model_identity_invalid"
        | "capture_unavailable" => FailureReason::ConfigurationFailed,
        "opencode_failed" | "generation_invalid" | "generation_empty" | "generation_failed" => {
            FailureReason::OpencodeFailed
        }
        "renderer_crash" | "renderer_stale_build" | "protocol_error" | "manifest_invalid" => {
            FailureReason::RendererEnvironmentFailed
        }
        _ => FailureReason::OpencodeOffline,
    }
}

/// Returns the expected classification for a generation error code.
#[must_use]
pub fn generation_error_expected_classification(code: &str) -> FailureClass {
    RunFailureClassifier::classify(map_generation_error_reason(code), None)
}

/// Validates and classifies a design generation failure, then applies bounded retry policy.
///
/// Unknown codes or a worker-proposed classification that contradicts the contract mapping are
/// normalized to `protocol_error` (infrastructure). Infrastructure failures never consume task
/// attempts. `infra_attempts_after` / `task_attempts_after` are counters after counting this
/// failure.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn classify_generation_failure(
    raw_code: &str,
    proposed_classification: Option<&str>,
    retryable: bool,
    infra_attempts_after: u32,
    max_infra_attempts: u32,
    task_attempts_after: u32,
    max_task_attempts: u32,
) -> GenerationFailureReview {
    let normalized = raw_code.trim().to_ascii_lowercase();
    let known = matches!(
        normalized.as_str(),
        "worker_offline"
            | "opencode_offline"
            | "opencode_http_status"
            | "opencode_protocol_error"
            | "opencode_version_mismatch"
            | "opencode_timeout"
            | "opencode_cancelled"
            | "opencode_interrupted"
            | "opencode_config_invalid"
            | "designer_model_required"
            | "generation_plan_invalid"
            | "generation_plan_unreadable"
            | "generation_payload_too_large"
            | "model_unavailable"
            | "model_provider_substituted"
            | "model_identity_substituted"
            | "model_identity_missing"
            | "model_identity_invalid"
            | "capture_unavailable"
            | "opencode_failed"
            | "timeout"
            | "lease_expired"
            | "lease_lost"
            | "worktree_failed"
            | "worktree_locked"
            | "worktree_dirty"
            | "worktree_conflict"
            | "sandbox_unavailable"
            | "sandbox_start_failed"
            | "sandbox_limit_exceeded"
            | "oom"
            | "output_limit"
            | "artifact_io_failed"
            | "hash_mismatch"
            | "io_failed"
            | "cancelled"
            | "config_invalid"
            | "validation_failed"
            | "generation_invalid"
            | "generation_empty"
            | "generation_failed"
            | "renderer_crash"
            | "renderer_stale_build"
            | "protocol_error"
            | "manifest_invalid"
    );
    let mut code = if known {
        normalized
    } else {
        "protocol_error".to_owned()
    };
    let expected = generation_error_expected_classification(&code);
    if let Some(proposed) = proposed_classification {
        let proposed_lower = proposed.trim().to_ascii_lowercase();
        let proposed_infrastructure = match proposed_lower.as_str() {
            "infrastructure" => Some(true),
            "task" | "task_attributable" | "configuration" => Some(false),
            _ => None,
        };
        if proposed_infrastructure != Some(expected.is_infrastructure()) {
            "protocol_error".clone_into(&mut code);
        }
    }
    let reason = map_generation_error_reason(&code);
    let class = RunFailureClassifier::classify(reason, None);
    let retry_allowed = match class {
        FailureClass::Infrastructure => infra_attempts_after < max_infra_attempts.max(1),
        FailureClass::TaskAttributable => task_attempts_after < max_task_attempts.max(1),
        FailureClass::Configuration | FailureClass::ReviewRejection => false,
    };
    let next_state = if retry_allowed {
        DesignGenerationJobState::Queued
    } else {
        DesignGenerationJobState::Failed
    };
    GenerationFailureReview {
        error_code: code,
        reason,
        class,
        retryable,
        retry_allowed,
        consumes_task_attempt: class.consumes_agent_attempt(),
        next_state,
    }
}

/// Checks whether an existing failed generation job may be retried by a human.
///
/// # Errors
///
/// Returns [`DesignRuleError::RenderNotRetryable`] for wrong state, non-retryable failure or
/// exhausted attempt budgets.
#[allow(clippy::too_many_arguments)]
pub fn can_retry_generation_job(
    state: DesignGenerationJobState,
    failure_class: Option<FailureClass>,
    retryable: bool,
    infra_attempts: u32,
    max_infra_attempts: u32,
    task_attempts: u32,
    max_task_attempts: u32,
) -> Result<(), DesignRuleError> {
    if state != DesignGenerationJobState::Failed || !retryable {
        return Err(DesignRuleError::RenderNotRetryable);
    }
    let allowed = match failure_class {
        Some(FailureClass::Infrastructure) => infra_attempts < max_infra_attempts.max(1),
        Some(FailureClass::TaskAttributable) => task_attempts < max_task_attempts.max(1),
        _ => false,
    };
    if allowed {
        Ok(())
    } else {
        Err(DesignRuleError::RenderNotRetryable)
    }
}

/// One artifact reference selected for an implementation handoff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffReferenceInput {
    /// Role (`manifest`, `preview`, `screenshot`, `asset`).
    pub role: String,
    /// Artifact metadata UUID string.
    pub artifact_id: String,
    /// Content hash when known.
    pub sha256: Option<String>,
    /// Artifact kind/mime summary.
    pub kind: Option<String>,
    /// True when the referenced artifact metadata/blob is unavailable.
    pub missing: bool,
}

/// Machine-generated reference lines at the end of a handoff description.
/// On repair the server only replaces an intact, previously generated suffix.
#[must_use]
pub fn handoff_reference_lines(references: &[HandoffReferenceInput]) -> String {
    let mut lines = String::new();
    for reference in references {
        let _ = writeln!(
            lines,
            "Reference ({}): artifact {} {}",
            reference.role,
            reference.artifact_id,
            reference.sha256.as_deref().unwrap_or("(hash unavailable)")
        );
    }
    lines
}

/// Input to the pure implementation handoff planner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImplementationHandoffInput {
    /// Persistent study identifier, independent of the display title.
    pub study_id: String,
    /// Study title (untrusted, redacted/capped).
    pub study_title: String,
    /// Approved study brief.
    pub study_brief: Option<String>,
    /// Study workflow state.
    pub study_state: DesignStudyState,
    /// Whether a human approved the brief.
    pub study_brief_approved: bool,
    /// Selected variant id after approval.
    pub selected_variant_id: Option<String>,
    /// Variant being handed off.
    pub variant_id: String,
    /// Variant workflow state.
    pub variant_state: DesignVariantState,
    /// Variant display name.
    pub variant_name: String,
    /// Optional viewport summary (for example `1440x900@1`).
    pub viewport_summary: Option<String>,
    /// Optional route.
    pub route: Option<String>,
    /// Optional theme.
    pub theme: Option<String>,
    /// Available/missing artifact references.
    pub references: Vec<HandoffReferenceInput>,
}

/// Deterministic implementation-task handoff plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImplementationHandoffPlan {
    /// Task kind (always `Implementation`; design study tasks themselves never merge).
    pub task_kind: TaskKind,
    /// Initial status label (`backlog`).
    pub initial_status: &'static str,
    /// Implementation task title.
    pub title: String,
    /// Implementation task description with design references.
    pub description: String,
    /// Acceptance criteria for the implementation task.
    pub acceptance_criteria: String,
    /// Referenced artifacts.
    pub references: Vec<HandoffReferenceInput>,
    /// True when at least one reference is missing and requires P4-07 rebuild/recovery.
    pub pending_rebuild: bool,
    /// Always false: design handoff never enqueues a merge.
    pub enqueue_merge: bool,
    /// Always true: design branches/study tasks are never auto-merged.
    pub design_never_automerge: bool,
}

/// Builds the deterministic Implementation Backlog task handoff plan.
///
/// # Errors
///
/// Returns [`DesignRuleError`] when the study/variant is not approved, the selected variant does
/// not match, or the brief is missing.
pub fn plan_implementation_handoff(
    input: &ImplementationHandoffInput,
) -> Result<ImplementationHandoffPlan, DesignRuleError> {
    if input.study_state != DesignStudyState::Approved {
        return Err(DesignRuleError::StudyNotApproved);
    }
    if !input.study_brief_approved {
        return Err(DesignRuleError::BriefNotApproved);
    }
    if input.variant_state != DesignVariantState::Approved {
        return Err(DesignRuleError::VariantNotApproved);
    }
    if input.selected_variant_id.as_deref() != Some(input.variant_id.as_str()) {
        return Err(DesignRuleError::SelectedVariantMismatch);
    }
    let brief = input
        .study_brief
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or(DesignRuleError::BriefRequired)?;

    let study_title = sanitize_design_text(input.study_title.trim(), MAX_STUDY_TITLE_CHARS);
    let variant_name = sanitize_design_text(input.variant_name.trim(), MAX_VARIANT_NAME_CHARS);
    let brief_text = sanitize_design_text(brief, MAX_BRIEF_CHARS);
    let title_suffix = format!(" — {variant_name}");
    let max_prefix = MAX_STUDY_TITLE_CHARS.saturating_sub(title_suffix.chars().count());
    let title_prefix = bound_text(&study_title, max_prefix.max(24));
    let title = format!("Implement design variant: {title_prefix}{title_suffix}");
    let title = bound_text(&title, MAX_STUDY_TITLE_CHARS);

    let mut description = format!(
        "Implement the human-approved Design Studio variant.\n\nStudy: {study_title}\nVariant: {variant_name} ({})\nStudy id: {}\nVariant id: {}\n\nApproved brief:\n{brief_text}\n",
        input.variant_id, input.study_id, input.variant_id
    );
    if let Some(viewport) = input.viewport_summary.as_deref() {
        let _ = writeln!(description, "Viewport: {viewport}");
    }
    if let Some(route) = input.route.as_deref() {
        let _ = writeln!(description, "Route: {route}");
    }
    if let Some(theme) = input.theme.as_deref() {
        let _ = writeln!(description, "Theme: {theme}");
    }
    description.push_str(&handoff_reference_lines(&input.references));
    let description = bound_text(&description, 16_000);

    let pending_rebuild = !input
        .references
        .iter()
        .any(|reference| reference.role == "preview")
        || input.references.iter().any(|reference| reference.missing);
    let mut acceptance = String::from(
        "Implement the approved design variant in the project codebase. Normal verify and review gates apply; visual/design evidence never bypasses verify/review and no design branch is auto-merged. Keep references to the approved variant artifacts available as design references.\n",
    );
    if pending_rebuild {
        acceptance.push_str(
            "If any design reference is missing (pending_rebuild), restore all required artifacts before starting work.\n",
        );
    }
    let acceptance_criteria = bound_text(&acceptance, 16_000);

    Ok(ImplementationHandoffPlan {
        task_kind: TaskKind::Implementation,
        initial_status: "backlog",
        title,
        description,
        acceptance_criteria,
        references: input.references.clone(),
        pending_rebuild,
        enqueue_merge: false,
        design_never_automerge: true,
    })
}

/// True when a design study task kind is guaranteed never to auto-merge (even under full
/// autonomy).
#[must_use]
pub const fn design_task_never_automerge(kind: TaskKind) -> bool {
    !kind.automerge_permitted()
}

/// Maximum characters of the persisted origin screen identifier on a Brief-originated study.
pub const MAX_BRIEF_LINK_SCREEN_CHARS: usize = 64;
/// Maximum serialized bytes of the persisted Brief selection state.
pub const MAX_BRIEF_LINK_STATE_BYTES: usize = 8_192;
/// Default origin screen name used by Brief authoring clients.
pub const DEFAULT_BRIEF_LINK_SCREEN: &str = "brief_editor";

/// Resolution state of a Design study's link to a Brief document/revision/node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BriefLinkTargetState {
    /// Brief is available at the pinned revision and the linked node still exists.
    Available,
    /// Brief advanced to a newer revision; the linked node still exists in the head revision.
    RevisionChanged,
    /// The linked node was removed from the current Brief head revision.
    NodeRemoved,
    /// The Brief target is archived, deleted or not visible in the study project.
    TargetMissing,
}

impl BriefLinkTargetState {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::RevisionChanged => "revision_changed",
            Self::NodeRemoved => "node_removed",
            Self::TargetMissing => "target_missing",
        }
    }

    /// Parses a persisted/wire label.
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

    /// True when the target cannot be opened and the UI must offer a safe project fallback.
    #[must_use]
    pub const fn is_broken(self) -> bool {
        matches!(self, Self::NodeRemoved | Self::TargetMissing)
    }
}

/// Facts used to resolve a persisted Design study -> Brief link.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BriefLinkResolutionInput {
    /// True when the Brief head row exists in the study project.
    pub head_exists: bool,
    /// True when the Brief head row is soft-archived.
    pub head_archived: bool,
    /// Current Brief head revision when the head exists.
    pub head_revision: Option<u64>,
    /// Revision pinned when the study was created.
    pub pinned_revision: u64,
    /// True when the linked node exists in the pinned immutable revision snapshot.
    pub pinned_node_exists: bool,
    /// True when the linked node exists in the current Brief head revision.
    pub current_node_exists: bool,
}

/// Deterministic link resolution result (pure; no I/O).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BriefLinkResolution {
    /// Target state used by clients to choose navigation vs safe fallback.
    pub target_state: BriefLinkTargetState,
    /// True when the Brief head revision differs from the pinned revision.
    pub revision_changed: bool,
    /// True when the linked node exists in the pinned revision snapshot.
    pub node_present_at_revision: bool,
    /// True when the linked node exists in the current Brief head revision.
    pub node_present_current: bool,
    /// True when navigation should fall back to project content.
    pub broken: bool,
    /// True when the target can be opened (available or revision changed with node present).
    pub target_available: bool,
}

/// Resolves a Brief link deterministically, including revision change and removed target cases.
#[must_use]
pub fn resolve_brief_link(input: BriefLinkResolutionInput) -> BriefLinkResolution {
    let revision_changed = input.head_exists
        && !input.head_archived
        && input
            .head_revision
            .is_some_and(|revision| revision != input.pinned_revision);
    let head_available = input.head_exists && !input.head_archived;
    let node_present_at_revision = input.pinned_node_exists;
    let node_present_current = head_available && input.current_node_exists;
    let target_state = if !head_available || !input.pinned_node_exists {
        BriefLinkTargetState::TargetMissing
    } else if !node_present_current {
        BriefLinkTargetState::NodeRemoved
    } else if revision_changed {
        BriefLinkTargetState::RevisionChanged
    } else {
        BriefLinkTargetState::Available
    };
    let broken = target_state.is_broken();
    BriefLinkResolution {
        target_state,
        revision_changed,
        node_present_at_revision,
        node_present_current,
        broken,
        target_available: !broken,
    }
}

/// Returns true when a persisted origin screen identifier is safe and bounded.
#[must_use]
pub fn is_valid_brief_link_screen(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed == value
        && trimmed.chars().count() <= MAX_BRIEF_LINK_SCREEN_CHARS
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn designer_brief_discards_the_automatic_block_and_preserves_surrounding_edits() {
        let id = "0197425f-d520-7111-b222-123456789abc";
        let header = format!("Visual intake capture {id} (round {id}).");
        let end = format!(
            "Evidence artifacts: media {id} (sha256 sha256:{}), round {id}.",
            "e".repeat(64)
        );
        let block = format!("{header}\nAnnotation 1 (pin): private\n{end}\nstill private\n{end}");
        assert_eq!(designer_brief(&block, "Home page"), "Home page");
        let edited = format!(
            "Original request\n{block}\nApproved capture documentation (turn {id}):\nHuman revision"
        );
        assert_eq!(
            designer_brief(&edited, "Home page"),
            "Original request\nApproved capture documentation:\nHuman revision"
        );
        assert_eq!(
            designer_brief(&format!("{header}\nSource URL: private\ncut…"), "Home page"),
            "Home page"
        );
        let plain =
            "Visual intake capture example\nSummary: edited\nAnnotation 1 (pin): human text";
        assert_eq!(designer_brief(plain, "Home page"), plain);
        assert_eq!(designer_brief("", "Home page"), "");
    }

    fn actor_session() -> DesignDecisionActor {
        DesignDecisionActor::session(Uuid::nil(), true)
    }

    #[test]
    fn human_only_guard_rejects_all_non_human_actors() {
        assert!(authorize_design_decision(&actor_session()).is_ok());
        assert!(
            authorize_design_decision(&DesignDecisionActor::pat(Uuid::nil(), false, true, true))
                .is_ok()
        );
        for kind in [
            DesignActorKind::Agent,
            DesignActorKind::Worker,
            DesignActorKind::System,
            DesignActorKind::Mcp,
        ] {
            assert_eq!(
                authorize_design_decision(&DesignDecisionActor::non_human(kind)),
                Err(DesignRuleError::NonHumanActor)
            );
        }
        assert_eq!(
            authorize_design_decision(&DesignDecisionActor::pat(Uuid::nil(), true, true, true)),
            Err(DesignRuleError::ReadOnlyCredential)
        );
        assert_eq!(
            authorize_design_decision(&DesignDecisionActor::pat(Uuid::nil(), false, false, true)),
            Err(DesignRuleError::MissingDecideScope)
        );
        assert_eq!(
            authorize_design_decision(&DesignDecisionActor::session(Uuid::nil(), false)),
            Err(DesignRuleError::RoleDenied)
        );
        assert_eq!(
            authorize_design_decision(&DesignDecisionActor {
                kind: DesignActorKind::HumanSession,
                account_id: None,
                read_only: false,
                has_decide_scope: false,
                project_role_allows_decide: true,
            }),
            Err(DesignRuleError::MissingHumanAccount)
        );
    }

    #[test]
    fn brief_validation_caps_and_edit_rules() {
        assert_eq!(validate_brief_input("Study", Some("Brief"), false).len(), 0);
        assert_ne!(validate_brief_input("", None, false).len(), 0);
        assert_ne!(validate_brief_input("Study", None, true).len(), 0);
        assert_ne!(validate_brief_input("Study", Some("   "), true).len(), 0);
        assert_ne!(
            validate_brief_input(&"x".repeat(MAX_BRIEF_CHARS + 1), None, false).len(),
            0
        );
        assert!(can_edit_brief(DesignStudyState::Draft));
        assert!(can_edit_brief(DesignStudyState::BriefApproved));
        assert!(can_edit_brief(DesignStudyState::Generating));
        assert!(can_edit_brief(DesignStudyState::GenerationFailed));
        assert!(can_edit_brief(DesignStudyState::RevisionRequested));
        assert!(can_edit_brief(DesignStudyState::Generating));
        assert!(!can_edit_brief(DesignStudyState::Rendering));
        assert!(!can_edit_brief(DesignStudyState::Approved));
        assert_eq!(
            apply_brief_edit(DesignStudyState::BriefApproved),
            Ok(DesignStudyState::Draft)
        );
        assert_eq!(
            apply_brief_edit(DesignStudyState::Rendering),
            Err(DesignRuleError::InvalidStudyTransition)
        );
        assert!(!sanitize_design_text("token atr_pat_TEST_secret", 1000).contains("atr_pat_"));
    }

    #[test]
    #[allow(clippy::unnested_or_patterns, clippy::too_many_lines)]
    fn study_transition_matrix_enforces_human_flow() {
        let states = [
            DesignStudyState::Draft,
            DesignStudyState::BriefApproved,
            DesignStudyState::Generating,
            DesignStudyState::Rendering,
            DesignStudyState::VariantsReady,
            DesignStudyState::RevisionRequested,
            DesignStudyState::Approved,
            DesignStudyState::Rejected,
            DesignStudyState::GenerationFailed,
            DesignStudyState::Archived,
        ];
        for state in states {
            for target in states {
                let expected = matches!(
                    (state, target),
                    (DesignStudyState::Draft, DesignStudyState::BriefApproved)
                        | (DesignStudyState::Draft, DesignStudyState::Generating)
                        | (DesignStudyState::Draft, DesignStudyState::RevisionRequested)
                        | (DesignStudyState::Draft, DesignStudyState::Rejected)
                        | (DesignStudyState::Draft, DesignStudyState::Archived)
                        | (
                            DesignStudyState::BriefApproved,
                            DesignStudyState::Generating
                        )
                        | (DesignStudyState::BriefApproved, DesignStudyState::Rendering)
                        | (
                            DesignStudyState::BriefApproved,
                            DesignStudyState::RevisionRequested
                        )
                        | (DesignStudyState::BriefApproved, DesignStudyState::Rejected)
                        | (DesignStudyState::BriefApproved, DesignStudyState::Archived)
                        | (DesignStudyState::Generating, DesignStudyState::Draft)
                        | (
                            DesignStudyState::Generating,
                            DesignStudyState::BriefApproved
                        )
                        | (DesignStudyState::Generating, DesignStudyState::Rendering)
                        | (
                            DesignStudyState::Generating,
                            DesignStudyState::VariantsReady
                        )
                        | (
                            DesignStudyState::Generating,
                            DesignStudyState::RevisionRequested
                        )
                        | (
                            DesignStudyState::Generating,
                            DesignStudyState::GenerationFailed
                        )
                        | (DesignStudyState::Generating, DesignStudyState::Archived)
                        | (DesignStudyState::GenerationFailed, DesignStudyState::Draft)
                        | (
                            DesignStudyState::GenerationFailed,
                            DesignStudyState::BriefApproved
                        )
                        | (
                            DesignStudyState::GenerationFailed,
                            DesignStudyState::Generating
                        )
                        | (
                            DesignStudyState::GenerationFailed,
                            DesignStudyState::RevisionRequested
                        )
                        | (
                            DesignStudyState::GenerationFailed,
                            DesignStudyState::Archived
                        )
                        | (DesignStudyState::Rendering, DesignStudyState::BriefApproved)
                        | (DesignStudyState::Rendering, DesignStudyState::VariantsReady)
                        | (DesignStudyState::Rendering, DesignStudyState::Archived)
                        | (
                            DesignStudyState::VariantsReady,
                            DesignStudyState::Generating
                        )
                        | (DesignStudyState::VariantsReady, DesignStudyState::Approved)
                        | (DesignStudyState::VariantsReady, DesignStudyState::Rejected)
                        | (
                            DesignStudyState::VariantsReady,
                            DesignStudyState::RevisionRequested
                        )
                        | (DesignStudyState::VariantsReady, DesignStudyState::Archived)
                        | (
                            DesignStudyState::RevisionRequested,
                            DesignStudyState::Rendering
                        )
                        | (DesignStudyState::RevisionRequested, DesignStudyState::Draft)
                        | (
                            DesignStudyState::RevisionRequested,
                            DesignStudyState::BriefApproved
                        )
                        | (
                            DesignStudyState::RevisionRequested,
                            DesignStudyState::Archived
                        )
                        | (
                            DesignStudyState::Rejected,
                            DesignStudyState::RevisionRequested
                        )
                        | (DesignStudyState::Rejected, DesignStudyState::Archived)
                        | (DesignStudyState::Approved, DesignStudyState::Archived)
                );
                assert_eq!(
                    transition_study(state, target).is_ok(),
                    expected,
                    "{state:?} -> {target:?}"
                );
            }
        }
        assert_eq!(DesignStudyState::Draft.legacy_status(), "draft");
        assert_eq!(
            DesignStudyState::RevisionRequested.legacy_status(),
            "brief_ready"
        );
        assert_eq!(
            DesignStudyState::VariantsReady.legacy_status(),
            "awaiting_decision"
        );
    }

    #[test]
    fn round_variant_and_job_transitions() {
        assert!(
            transition_round(
                DesignRoundState::BriefReady,
                DesignRoundState::RenderRequested
            )
            .is_ok()
        );
        assert!(transition_round(DesignRoundState::Ready, DesignRoundState::Rendering).is_err());
        assert!(transition_round(DesignRoundState::Ready, DesignRoundState::Superseded).is_ok());
        assert!(
            transition_variant(DesignVariantState::Ready, DesignVariantState::Approved).is_ok()
        );
        assert!(
            transition_variant(DesignVariantState::Approved, DesignVariantState::Rejected).is_err()
        );
        assert!(
            transition_variant(DesignVariantState::Ready, DesignVariantState::Superseded).is_ok()
        );
        assert!(
            transition_render_job(DesignRenderJobState::Queued, DesignRenderJobState::Running)
                .is_ok()
        );
        assert!(
            transition_render_job(
                DesignRenderJobState::Succeeded,
                DesignRenderJobState::Running
            )
            .is_err()
        );
        assert!(
            transition_render_job(DesignRenderJobState::Failed, DesignRenderJobState::Queued)
                .is_ok()
        );
    }

    #[test]
    fn brief_approval_required_before_render_and_caps() {
        assert_eq!(
            can_request_render(DesignStudyState::Draft, Some("brief"), false, 0, 1),
            Err(DesignRuleError::BriefNotApproved)
        );
        assert_eq!(
            can_request_render(DesignStudyState::BriefApproved, Some(" "), true, 0, 1),
            Err(DesignRuleError::BriefRequired)
        );
        assert_eq!(
            can_request_render(DesignStudyState::BriefApproved, Some("brief"), true, 0, 0),
            Err(DesignRuleError::Validation(vec![DesignIssue::new(
                "/variants",
                "required",
                "At least one variant is required."
            )]))
        );
        assert_eq!(
            can_request_render(
                DesignStudyState::BriefApproved,
                Some("brief"),
                true,
                0,
                MAX_VARIANTS_PER_RENDER + 1
            ),
            Err(DesignRuleError::RenderLimitExceeded("max_variants"))
        );
        assert_eq!(
            can_request_render(DesignStudyState::BriefApproved, Some("brief"), true, 1, 1),
            Err(DesignRuleError::RenderLimitExceeded("active_render_jobs"))
        );
        assert!(
            can_request_render(DesignStudyState::BriefApproved, Some("brief"), true, 0, 2).is_ok()
        );
    }

    #[test]
    fn decisions_require_ready_variant_and_feedback_for_revision() {
        assert_eq!(
            evaluate_decision(
                DesignStudyState::Draft,
                None,
                DesignDecisionAction::ApproveBrief,
                0,
                None
            ),
            Ok(DecisionOutcome {
                study_state: DesignStudyState::BriefApproved,
                variant_state: None,
                supersede_other_ready: false,
                creates_next_round: false,
            })
        );
        assert_eq!(
            evaluate_decision(
                DesignStudyState::BriefApproved,
                None,
                DesignDecisionAction::ApproveVariant,
                0,
                None
            ),
            Err(DesignRuleError::NoReadyVariant)
        );
        assert_eq!(
            evaluate_decision(
                DesignStudyState::VariantsReady,
                Some(DesignVariantState::Pending),
                DesignDecisionAction::ApproveVariant,
                0,
                None
            ),
            Err(DesignRuleError::VariantNotReady)
        );
        let approved = decide_variant(
            DesignStudyState::VariantsReady,
            DesignVariantState::Ready,
            DesignDecisionAction::ApproveVariant,
            2,
        )
        .expect("approve");
        assert_eq!(approved.study_state, DesignStudyState::Approved);
        assert_eq!(approved.variant_state, DesignVariantState::Approved);
        assert!(approved.supersede_other_ready);

        let rejected = decide_variant(
            DesignStudyState::VariantsReady,
            DesignVariantState::Ready,
            DesignDecisionAction::RejectVariant,
            1,
        )
        .expect("reject");
        assert_eq!(rejected.study_state, DesignStudyState::VariantsReady);
        assert_eq!(rejected.variant_state, DesignVariantState::Rejected);
        let rejected_last = decide_variant(
            DesignStudyState::VariantsReady,
            DesignVariantState::Ready,
            DesignDecisionAction::RejectVariant,
            0,
        )
        .expect("reject last");
        assert_eq!(rejected_last.study_state, DesignStudyState::Rejected);

        assert_eq!(
            evaluate_decision(
                DesignStudyState::VariantsReady,
                None,
                DesignDecisionAction::RequestRevision,
                1,
                None
            ),
            Err(DesignRuleError::RevisionFeedbackRequired)
        );
        let revision = evaluate_decision(
            DesignStudyState::VariantsReady,
            None,
            DesignDecisionAction::RequestRevision,
            1,
            Some("tighten spacing"),
        )
        .expect("revision");
        assert_eq!(revision.study_state, DesignStudyState::RevisionRequested);
        assert!(revision.creates_next_round);
        assert!(revision.supersede_other_ready);
        assert_eq!(
            evaluate_decision(
                DesignStudyState::Approved,
                Some(DesignVariantState::Approved),
                DesignDecisionAction::ApproveVariant,
                0,
                None
            ),
            Err(DesignRuleError::NoReadyVariant)
        );
    }

    #[test]
    fn render_failure_classification_uses_shared_rules() {
        let infra = classify_render_failure(
            "sandbox_unavailable",
            Some("infrastructure"),
            true,
            1,
            MAX_RENDER_INFRA_ATTEMPTS,
            0,
            MAX_RENDER_TASK_ATTEMPTS,
        );
        assert_eq!(infra.class, FailureClass::Infrastructure);
        assert!(infra.retry_allowed);
        assert_eq!(infra.next_state, DesignRenderJobState::Queued);
        assert!(!infra.consumes_task_attempt);

        let mismatch = classify_render_failure(
            "timeout",
            Some("task"),
            true,
            1,
            MAX_RENDER_INFRA_ATTEMPTS,
            0,
            MAX_RENDER_TASK_ATTEMPTS,
        );
        assert_eq!(mismatch.error_code, "protocol_error");
        assert_eq!(mismatch.class, FailureClass::Infrastructure);

        let unknown = classify_render_failure(
            "made_up_code",
            None,
            true,
            1,
            MAX_RENDER_INFRA_ATTEMPTS,
            0,
            MAX_RENDER_TASK_ATTEMPTS,
        );
        assert_eq!(unknown.error_code, "protocol_error");
        assert_eq!(unknown.class, FailureClass::Infrastructure);

        let build = classify_render_failure(
            "build_failed",
            Some("task"),
            false,
            0,
            MAX_RENDER_INFRA_ATTEMPTS,
            1,
            MAX_RENDER_TASK_ATTEMPTS,
        );
        assert_eq!(build.class, FailureClass::TaskAttributable);
        assert!(build.retry_allowed);
        let config = classify_render_failure(
            "config_invalid",
            Some("task"),
            false,
            0,
            MAX_RENDER_INFRA_ATTEMPTS,
            0,
            MAX_RENDER_TASK_ATTEMPTS,
        );
        assert_eq!(config.class, FailureClass::Configuration);
        assert!(!config.retry_allowed);
        assert_eq!(config.next_state, DesignRenderJobState::Failed);
        let exhausted = classify_render_failure(
            "timeout",
            Some("infrastructure"),
            true,
            MAX_RENDER_INFRA_ATTEMPTS,
            MAX_RENDER_INFRA_ATTEMPTS,
            0,
            MAX_RENDER_TASK_ATTEMPTS,
        );
        assert!(!exhausted.retry_allowed);
        assert_eq!(exhausted.next_state, DesignRenderJobState::Failed);
        assert!(
            can_retry_render_job(
                DesignRenderJobState::Failed,
                Some(FailureClass::Infrastructure),
                true,
                1,
                MAX_RENDER_INFRA_ATTEMPTS,
                0,
                MAX_RENDER_TASK_ATTEMPTS
            )
            .is_ok()
        );
        assert!(
            can_retry_render_job(
                DesignRenderJobState::Running,
                Some(FailureClass::Infrastructure),
                true,
                1,
                MAX_RENDER_INFRA_ATTEMPTS,
                0,
                MAX_RENDER_TASK_ATTEMPTS
            )
            .is_err()
        );
    }

    #[test]
    fn designer_model_rejections_stop_without_retry_or_task_charge() {
        for code in [
            "model_unavailable",
            "model_provider_substituted",
            "model_identity_substituted",
            "model_identity_missing",
            "model_identity_invalid",
            "capture_unavailable",
        ] {
            let failure = classify_generation_failure(code, Some("task"), false, 0, 3, 0, 3);
            assert_eq!(failure.error_code, code);
            assert_eq!(failure.class, FailureClass::Configuration);
            assert!(!failure.retry_allowed);
            assert!(!failure.consumes_task_attempt);
        }
    }

    #[test]
    fn generation_failure_classification_matches_shared_rules() {
        let offline = classify_generation_failure(
            "opencode_offline",
            Some("infrastructure"),
            true,
            1,
            MAX_GENERATION_INFRA_ATTEMPTS,
            0,
            MAX_GENERATION_TASK_ATTEMPTS,
        );
        assert_eq!(offline.class, FailureClass::Infrastructure);
        assert!(offline.retry_allowed);
        assert_eq!(offline.next_state, DesignGenerationJobState::Queued);
        assert!(!offline.consumes_task_attempt);

        let timeout = classify_generation_failure(
            "opencode_timeout",
            Some("task"),
            true,
            1,
            MAX_GENERATION_INFRA_ATTEMPTS,
            0,
            MAX_GENERATION_TASK_ATTEMPTS,
        );
        assert_eq!(timeout.error_code, "protocol_error");
        assert_eq!(timeout.class, FailureClass::Infrastructure);

        let worktree = classify_generation_failure(
            "worktree_failed",
            None,
            true,
            1,
            MAX_GENERATION_INFRA_ATTEMPTS,
            0,
            MAX_GENERATION_TASK_ATTEMPTS,
        );
        assert_eq!(worktree.class, FailureClass::Infrastructure);
        assert!(worktree.retry_allowed);

        let agent = classify_generation_failure(
            "opencode_failed",
            Some("task"),
            true,
            0,
            MAX_GENERATION_INFRA_ATTEMPTS,
            1,
            MAX_GENERATION_TASK_ATTEMPTS,
        );
        assert_eq!(agent.class, FailureClass::TaskAttributable);
        assert!(agent.retry_allowed);
        assert!(agent.consumes_task_attempt);

        let config = classify_generation_failure(
            "opencode_config_invalid",
            Some("task"),
            false,
            0,
            MAX_GENERATION_INFRA_ATTEMPTS,
            1,
            MAX_GENERATION_TASK_ATTEMPTS,
        );
        assert_eq!(config.class, FailureClass::Configuration);
        assert!(!config.retry_allowed);
        assert_eq!(config.next_state, DesignGenerationJobState::Failed);

        let exhausted = classify_generation_failure(
            "opencode_offline",
            Some("infrastructure"),
            true,
            MAX_GENERATION_INFRA_ATTEMPTS,
            MAX_GENERATION_INFRA_ATTEMPTS,
            0,
            MAX_GENERATION_TASK_ATTEMPTS,
        );
        assert!(!exhausted.retry_allowed);
        assert_eq!(exhausted.next_state, DesignGenerationJobState::Failed);

        assert!(generation_job_transition_allowed(
            DesignGenerationJobState::Queued,
            DesignGenerationJobState::Running
        ));
        assert!(!generation_job_transition_allowed(
            DesignGenerationJobState::Succeeded,
            DesignGenerationJobState::Running
        ));
        assert!(
            can_retry_generation_job(
                DesignGenerationJobState::Failed,
                Some(FailureClass::Infrastructure),
                true,
                1,
                MAX_GENERATION_INFRA_ATTEMPTS,
                0,
                MAX_GENERATION_TASK_ATTEMPTS
            )
            .is_ok()
        );
    }

    #[test]
    fn handoff_plan_requires_approval_and_never_enqueues_merge() {
        let input = ImplementationHandoffInput {
            study_id: "study-1".to_owned(),
            study_title: "Checkout".to_owned(),
            study_brief: Some("Cleaner checkout".to_owned()),
            study_state: DesignStudyState::Approved,
            study_brief_approved: true,
            selected_variant_id: Some("variant-1".to_owned()),
            variant_id: "variant-1".to_owned(),
            variant_state: DesignVariantState::Approved,
            variant_name: "Desktop".to_owned(),
            viewport_summary: Some("1440x900@1".to_owned()),
            route: Some("/checkout".to_owned()),
            theme: Some("light".to_owned()),
            references: vec![HandoffReferenceInput {
                role: "preview".to_owned(),
                artifact_id: "artifact-1".to_owned(),
                sha256: Some(format!("sha256:{}", "a".repeat(64))),
                kind: Some("preview_html".to_owned()),
                missing: false,
            }],
        };
        let plan = plan_implementation_handoff(&input).expect("plan");
        assert_eq!(plan.task_kind, TaskKind::Implementation);
        assert_eq!(plan.initial_status, "backlog");
        assert!(!plan.enqueue_merge);
        assert!(plan.design_never_automerge);
        assert!(!plan.pending_rebuild);
        assert!(plan.description.contains("Study id: study-1\n"));
        let mut no_preview = input.clone();
        no_preview.references[0].role = "screenshot".to_owned();
        assert!(
            plan_implementation_handoff(&no_preview)
                .unwrap()
                .pending_rebuild
        );
        assert!(plan.title.contains("Implement design variant"));

        let mut bad = input.clone();
        bad.study_state = DesignStudyState::VariantsReady;
        assert_eq!(
            plan_implementation_handoff(&bad),
            Err(DesignRuleError::StudyNotApproved)
        );
        let mut mismatch = input.clone();
        mismatch.selected_variant_id = Some("other".to_owned());
        assert_eq!(
            plan_implementation_handoff(&mismatch),
            Err(DesignRuleError::SelectedVariantMismatch)
        );
        let mut missing = input.clone();
        missing.references[0].missing = true;
        assert!(
            plan_implementation_handoff(&missing)
                .expect("plan")
                .pending_rebuild
        );

        assert!(!TaskKind::DesignStudy.automerge_permitted());
        assert!(design_task_never_automerge(TaskKind::DesignStudy));
        assert!(design_task_never_automerge(TaskKind::Audit));
    }

    #[test]
    fn brief_link_resolution_handles_revision_removal_and_missing_target() {
        let available = resolve_brief_link(BriefLinkResolutionInput {
            head_exists: true,
            head_archived: false,
            head_revision: Some(2),
            pinned_revision: 2,
            pinned_node_exists: true,
            current_node_exists: true,
        });
        assert_eq!(available.target_state, BriefLinkTargetState::Available);
        assert!(!available.revision_changed);
        assert!(available.target_available);
        assert!(!available.broken);

        let changed = resolve_brief_link(BriefLinkResolutionInput {
            head_exists: true,
            head_archived: false,
            head_revision: Some(3),
            pinned_revision: 2,
            pinned_node_exists: true,
            current_node_exists: true,
        });
        assert_eq!(changed.target_state, BriefLinkTargetState::RevisionChanged);
        assert!(changed.revision_changed);
        assert!(changed.node_present_at_revision);
        assert!(changed.node_present_current);
        assert!(changed.target_available);
        assert!(!changed.broken);

        let removed = resolve_brief_link(BriefLinkResolutionInput {
            head_exists: true,
            head_archived: false,
            head_revision: Some(3),
            pinned_revision: 2,
            pinned_node_exists: true,
            current_node_exists: false,
        });
        assert_eq!(removed.target_state, BriefLinkTargetState::NodeRemoved);
        assert!(removed.revision_changed);
        assert!(removed.node_present_at_revision);
        assert!(!removed.node_present_current);
        assert!(removed.broken);
        assert!(!removed.target_available);

        let archived = resolve_brief_link(BriefLinkResolutionInput {
            head_exists: true,
            head_archived: true,
            head_revision: Some(2),
            pinned_revision: 2,
            pinned_node_exists: true,
            current_node_exists: true,
        });
        assert_eq!(archived.target_state, BriefLinkTargetState::TargetMissing);
        assert!(archived.broken);
        assert!(!archived.target_available);

        let missing = resolve_brief_link(BriefLinkResolutionInput {
            head_exists: false,
            head_archived: false,
            head_revision: None,
            pinned_revision: 2,
            pinned_node_exists: false,
            current_node_exists: false,
        });
        assert_eq!(missing.target_state, BriefLinkTargetState::TargetMissing);
        assert!(!missing.revision_changed);
        assert!(missing.broken);

        assert!(is_valid_brief_link_screen("brief_editor"));
        assert!(is_valid_brief_link_screen("brief:canvas"));
        assert!(!is_valid_brief_link_screen(""));
        assert!(!is_valid_brief_link_screen("brief editor"));
        assert!(!is_valid_brief_link_screen(&"x".repeat(65)));
    }
}
