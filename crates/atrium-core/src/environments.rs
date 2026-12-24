//! Pure Environment Management domain rules (AT-S16).
//!
//! Atrium distinguishes three release lanes:
//!
//! - **alpha** — may deploy automatically after a reviewed merge commit on the default branch is
//!   confirmed pushed by checkout sync and a provider/CI trigger was dispatched. Never duplicate
//!   the same commit, never trigger for unreviewed commits or unconfirmed syncs.
//! - **beta** — selective/manual promotion of an immutable release candidate manifest selecting
//!   completed tasks/commits. Candidates require done tasks with exact merge commits, no
//!   conflicts and passing tests before they can be frozen.
//! - **production** — never automatic under any policy. Requires an explicit human
//!   owner/manager authorization for the latest stable beta snapshot/tag with a reason and a
//!   rollback path to the previous succeeded deployment.
//!
//! This module is deliberately I/O-free and deterministic so server, worker and UI-facing
//! contract tests share a single definition of transitions, idempotency and approval rules.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Maximum environment display-name characters.
pub const MAX_ENVIRONMENT_NAME_CHARS: usize = 120;
/// Maximum environment slug characters.
pub const MAX_ENVIRONMENT_SLUG_CHARS: usize = 64;
/// Maximum environment URL characters.
pub const MAX_ENVIRONMENT_URL_CHARS: usize = 2048;
/// Maximum deployment reason characters.
pub const MAX_DEPLOYMENT_REASON_CHARS: usize = 1000;
/// Maximum candidate manifest name characters.
pub const MAX_CANDIDATE_NAME_CHARS: usize = 160;
/// Retained only for source compatibility with callers that referenced the former candidate-task
/// ceiling. Candidate manifests no longer have a lifetime history cap: every selected task must
/// still be a contiguous prefix of the project's merged history, regardless of its length.
pub const MAX_CANDIDATE_TASKS: usize = usize::MAX;

/// Environment lane/kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentKind {
    /// Automatic staging lane after reviewed merge + confirmed checkout sync.
    Alpha,
    /// Selective/manual beta lane fed by immutable candidate manifests.
    Beta,
    /// Production lane: explicit human approval only, never automatic.
    Production,
    /// Project-defined custom environment.
    Custom,
}

impl EnvironmentKind {
    /// Stable `snake_case` wire/persisted label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Alpha => "alpha",
            Self::Beta => "beta",
            Self::Production => "production",
            Self::Custom => "custom",
        }
    }

    /// Parses a persisted/wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "alpha" => Some(Self::Alpha),
            "beta" => Some(Self::Beta),
            "production" => Some(Self::Production),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }

    /// True only for the production lane.
    #[must_use]
    pub const fn is_production(self) -> bool {
        matches!(self, Self::Production)
    }

    /// True only for the alpha lane.
    #[must_use]
    pub const fn is_alpha(self) -> bool {
        matches!(self, Self::Alpha)
    }

    /// True only for the beta lane.
    #[must_use]
    pub const fn is_beta(self) -> bool {
        matches!(self, Self::Beta)
    }
}

/// Deployment policy configured on an environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeployPolicy {
    /// Automatic trigger (alpha only; never valid for production).
    Auto,
    /// Explicit manual trigger without approval.
    Manual,
    /// Explicit approval required (always required for production).
    Approval,
}

impl DeployPolicy {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
            Self::Approval => "approval",
        }
    }

    /// Parses a persisted/wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "manual" => Some(Self::Manual),
            "approval" => Some(Self::Approval),
            _ => None,
        }
    }
}

/// Environment lifecycle status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentStatus {
    /// Active and deployable.
    Active,
    /// Disabled; reads remain available but no deployments may be triggered.
    Disabled,
}

impl EnvironmentStatus {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
        }
    }

    /// Parses a persisted/wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }
}

/// Deployment source descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentSourceType {
    /// Branch head (never `main`/`master` direct pushes).
    Branch,
    /// Explicit release tag.
    Tag,
    /// Exact commit sha.
    Commit,
    /// Task-originated merge commit.
    Task,
    /// Immutable release candidate manifest.
    Candidate,
}

impl DeploymentSourceType {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Branch => "branch",
            Self::Tag => "tag",
            Self::Commit => "commit",
            Self::Task => "task",
            Self::Candidate => "candidate",
        }
    }

    /// Parses a persisted/wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "branch" => Some(Self::Branch),
            "tag" => Some(Self::Tag),
            "commit" => Some(Self::Commit),
            "task" => Some(Self::Task),
            "candidate" => Some(Self::Candidate),
            _ => None,
        }
    }
}

/// Deployment lifecycle status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentStatus {
    /// Durable request accepted; provider not yet dispatched.
    Queued,
    /// Provider build/CI is running.
    Building,
    /// Provider is rolling out the verified artifact.
    Deploying,
    /// Provider/CI confirmed the exact commit/tag and success.
    Succeeded,
    /// Terminal failure (redacted error persisted).
    Failed,
    /// Cancelled before completion.
    Cancelled,
    /// A succeeded deployment superseded by a rollback.
    RolledBack,
}

impl DeploymentStatus {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Building => "building",
            Self::Deploying => "deploying",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::RolledBack => "rolled_back",
        }
    }

    /// Parses a persisted/wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "building" => Some(Self::Building),
            "deploying" => Some(Self::Deploying),
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            "rolled_back" => Some(Self::RolledBack),
            _ => None,
        }
    }

    /// True while the deployment is in flight (blocks a second concurrent deployment).
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Building | Self::Deploying)
    }

    /// True for terminal statuses that cannot transition further.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::Cancelled | Self::RolledBack
        )
    }

    /// True only when provider/CI confirmed success.
    #[must_use]
    pub const fn is_succeeded(self) -> bool {
        matches!(self, Self::Succeeded)
    }
}

impl std::fmt::Display for DeploymentStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Candidate manifest lifecycle status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateStatus {
    /// Mutable draft (not yet validated/frozen).
    Draft,
    /// Validated immutable snapshot eligible for beta promotion.
    Frozen,
    /// Promoted to a beta deployment.
    Promoted,
    /// Superseded by a newer candidate.
    Superseded,
}

impl CandidateStatus {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Frozen => "frozen",
            Self::Promoted => "promoted",
            Self::Superseded => "superseded",
        }
    }

    /// Parses a persisted/wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "draft" => Some(Self::Draft),
            "frozen" => Some(Self::Frozen),
            "promoted" => Some(Self::Promoted),
            "superseded" => Some(Self::Superseded),
            _ => None,
        }
    }

    /// Frozen/promoted candidates are immutable snapshots.
    #[must_use]
    pub const fn is_immutable(self) -> bool {
        matches!(self, Self::Frozen | Self::Promoted | Self::Superseded)
    }
}

/// Auto-deploy decision for the alpha lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoDeployDecision {
    /// Provider trigger should be dispatched once for this commit.
    Trigger,
    /// The exact commit is already the environment's deployed commit; no duplicate trigger.
    Duplicate,
}

/// Typed environment rule violations (safe for API/logs; never contains secrets).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EnvironmentRuleError {
    /// Production environments may not use the automatic deploy policy.
    #[error("production environments cannot use automatic deployment")]
    ProductionAutoForbidden,
    /// Production environments require the approval policy.
    #[error("production environments require the approval deploy policy")]
    ProductionRequiresApproval,
    /// Production environments must be marked protected.
    #[error("production environments must be protected")]
    ProductionRequiresProtected,
    /// Environment is disabled.
    #[error("environment is disabled")]
    EnvironmentDisabled,
    /// Auto deployment is only available on alpha environments.
    #[error("automatic deployment is only available for alpha environments")]
    AutoOnlyForAlpha,
    /// Approval deployments are only implemented for production environments.
    #[error("approval-required deployment is only available for production environments")]
    ApprovalOnlyForProduction,
    /// Production environments are dedicated and cannot be reclassified from/to another lane.
    #[error(
        "production environments cannot be reclassified; create a dedicated production environment"
    )]
    ProductionKindImmutable,
    /// Alpha auto deploy requires the auto policy.
    #[error("alpha environment does not allow automatic deployment")]
    AutoPolicyDisabled,
    /// Alpha auto deploy accepts only exact reviewed merge commits.
    #[error("alpha automatic deployment requires a reviewed commit from the default branch")]
    AlphaRequiresReviewedDefaultCommit,
    /// Checkout sync must be confirmed before triggering alpha.
    #[error("alpha automatic deployment requires a confirmed checkout sync")]
    AlphaRequiresConfirmedSync,
    /// Invalid commit sha (must be full 40/64 hex).
    #[error("commit sha must be a full 40 or 64 character hex id")]
    InvalidCommitSha,
    /// Invalid deployment state transition.
    #[error("invalid deployment transition from {from} to {to}")]
    InvalidTransition {
        /// Previous persisted status.
        from: DeploymentStatus,
        /// Requested next status.
        to: DeploymentStatus,
    },
    /// Another deployment is already in flight for the environment.
    #[error("environment already has an active deployment")]
    ConcurrentDeploymentActive,
    /// Optimistic concurrency revision mismatch.
    #[error("environment revision does not match expected revision")]
    RevisionConflict,
    /// Rollback target must be a succeeded deployment.
    #[error("rollback target deployment must have succeeded")]
    RollbackTargetNotSucceeded,
    /// Rollback target cannot be the current deployment.
    #[error("rollback target must differ from the current deployment")]
    RollbackTargetSameDeployment,
    /// Rollback target belongs to another environment.
    #[error("rollback target belongs to a different environment")]
    RollbackTargetMismatch,
    /// Production deployments require explicit human approval.
    #[error("production deployment requires explicit human approval")]
    ProductionApprovalRequired,
    /// Approver is not an authorized human owner/manager.
    #[error("approver is not authorized to approve a production deployment")]
    ProductionApproverNotAuthorized,
    /// The same approver cannot satisfy multiple required production approvals.
    #[error("approver has already approved this production deployment")]
    ProductionApprovalAlreadyRecorded,
    /// Production approval threshold must be between 1 and 10.
    #[error("production required approvals must be between 1 and 10")]
    ProductionApprovalThresholdInvalid,
    /// Production deployment requires a non-empty reason.
    #[error("production deployment requires a reason")]
    ProductionReasonRequired,
    /// Production target must be the latest stable beta snapshot/tag.
    #[error("production deployment target must be the latest stable beta snapshot")]
    ProductionTargetNotStableBeta,
    /// Beta candidate manifest selects no tasks.
    #[error("beta candidate must select at least one task")]
    CandidateEmpty,
    /// Selected task is not done.
    #[error("beta candidate tasks must be done")]
    CandidateTaskNotDone,
    /// Selected task is missing an exact merge commit.
    #[error("beta candidate tasks must have a merged commit sha")]
    CandidateMissingMergeCommit,
    /// Duplicate task in a candidate manifest.
    #[error("beta candidate contains a duplicate task")]
    CandidateDuplicateTask,
    /// Two distinct tasks claim the same merge commit in a candidate manifest.
    #[error("beta candidate contains a duplicate merge commit")]
    CandidateDuplicateMergeCommit,
    /// Selected tasks are not contiguous in persisted merge history or omit merged predecessors.
    #[error(
        "beta candidate selection is not contiguous or conflicts with merge history: include all required merged predecessors"
    )]
    CandidateSelectionGap,
    /// Selected task has no server-verified passing verification result.
    #[error("beta candidate tasks must have server-verified passing verification")]
    CandidateTaskUnverified,
    /// Selected task has no server-approved review decision.
    #[error("beta candidate tasks must have an approved review")]
    CandidateReviewNotApproved,
    /// Candidate manifest has unresolved conflicts.
    #[error("beta candidate has unresolved conflicts")]
    CandidateConflict,
    /// Candidate tests have not passed.
    #[error("beta candidate requires passing tests before deployment")]
    CandidateTestsRequired,
    /// Candidate tasks lack recorded base/head commit evidence needed to compose the tree.
    #[error("beta candidate tasks require recorded base and head commits for composition")]
    CandidateCompositionMissingEvidence,
    /// Candidate composition report is missing the exact composed commit or artifact identity.
    #[error(
        "beta candidate composition report is missing exact commit or immutable artifact identity"
    )]
    CandidateCompositionInvalid,
    /// Candidate composition sources do not match the selected task commits.
    #[error("beta candidate composition sources do not match the selected task commits")]
    CandidateCompositionMismatch,
    /// Candidate composition/build failed before dispatch.
    #[error("beta candidate composition failed before deployment")]
    CandidateCompositionFailed,
    /// Candidate composition baseline is not a proven persisted commit ancestor.
    #[error("beta candidate composition baseline is not a proven persisted commit")]
    CandidateBaselineUnverified,
    /// Provider composition does not prove the selected commits are ancestors of the result.
    #[error("beta candidate composition does not prove selected commit ancestry")]
    CandidateAncestryUnverified,
    /// Candidate manifest is immutable once frozen.
    #[error("frozen candidate manifest is immutable")]
    CandidateImmutable,
    /// Provider configuration or payload contains secret-like material.
    #[error("provider configuration must reference secrets, not contain secret material")]
    SecretMaterialForbidden,
    /// Direct pushes/deploys to protected branches are forbidden.
    #[error("protected branches cannot be deployed or pushed directly")]
    ProtectedBranch,
    /// Invalid branch/ref name.
    #[error("invalid branch or tag reference")]
    InvalidRef,
    /// Invalid environment URL (only http/https, no embedded credentials).
    #[error("environment URL must be http(s) without embedded credentials")]
    InvalidUrl,
}

/// Validates an environment's kind/policy/protected combination.
///
/// Production is always protected, approval-only, and can never be configured auto.
///
/// # Errors
///
/// Returns a typed [`EnvironmentRuleError`] when the configuration is unsafe.
pub fn validate_environment_config(
    kind: EnvironmentKind,
    policy: DeployPolicy,
    protected: bool,
) -> Result<(), EnvironmentRuleError> {
    if kind.is_production() {
        if policy == DeployPolicy::Auto {
            return Err(EnvironmentRuleError::ProductionAutoForbidden);
        }
        if policy != DeployPolicy::Approval {
            return Err(EnvironmentRuleError::ProductionRequiresApproval);
        }
        if !protected {
            return Err(EnvironmentRuleError::ProductionRequiresProtected);
        }
    }
    if policy == DeployPolicy::Auto && !kind.is_alpha() {
        return Err(EnvironmentRuleError::AutoOnlyForAlpha);
    }
    // The production approval flow is the only implemented approval gate; accepting `approval`
    // on alpha/beta/custom would silently behave like a manual deploy without approval.
    if policy == DeployPolicy::Approval && !kind.is_production() {
        return Err(EnvironmentRuleError::ApprovalOnlyForProduction);
    }
    Ok(())
}

/// Validates that an environment kind change never enters or leaves the production lane.
///
/// Production environments are dedicated: a non-production environment can never be reclassified
/// as production (which would bypass the explicit production approval flow and launder existing
/// deployment history), and a production environment can never be downgraded to bypass approval
/// or rollback protections. Changes between non-production lanes remain allowed and are guarded
/// separately by snapshot provenance.
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::ProductionKindImmutable`] when the change touches production.
pub fn validate_environment_reclassification(
    current: EnvironmentKind,
    next: EnvironmentKind,
) -> Result<(), EnvironmentRuleError> {
    if current != next && (current.is_production() || next.is_production()) {
        return Err(EnvironmentRuleError::ProductionKindImmutable);
    }
    Ok(())
}

/// True only when automatic deployment is permitted for the lane/policy pair.
///
/// Production always returns `false`, independent of policy, providing a single pure guard
/// against any automatic production path.
#[must_use]
pub const fn auto_deploy_allowed(kind: EnvironmentKind, policy: DeployPolicy) -> bool {
    kind.is_alpha() && matches!(policy, DeployPolicy::Auto)
}

/// Returns true when `value` is a full 40- or 64-character hex commit id.
#[must_use]
pub fn is_full_commit_sha(value: &str) -> bool {
    let trimmed = value.trim();
    (trimmed.len() == 40 || trimmed.len() == 64)
        && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Returns true for protected default branches (`main`, `master` and their `refs/heads/` forms).
#[must_use]
pub fn is_protected_branch(branch: &str) -> bool {
    let trimmed = branch.trim();
    let normalized = trimmed.strip_prefix("refs/heads/").unwrap_or(trimmed);
    normalized.eq_ignore_ascii_case("main") || normalized.eq_ignore_ascii_case("master")
}

/// Validates a git branch or tag reference name (safe, non-option-like, bounded).
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::ProtectedBranch`] for `main`/`master` branch deployments and
/// [`EnvironmentRuleError::InvalidRef`] for malformed refs.
pub fn validate_deploy_ref(
    source_type: DeploymentSourceType,
    source_ref: &str,
) -> Result<(), EnvironmentRuleError> {
    let trimmed = source_ref.trim();
    if trimmed.is_empty()
        || trimmed.len() > 256
        || trimmed.starts_with('-')
        || trimmed.contains("..")
        || trimmed.contains("//")
        || trimmed.contains('@')
        || trimmed.contains('\\')
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(EnvironmentRuleError::InvalidRef);
    }
    if matches!(source_type, DeploymentSourceType::Branch) && is_protected_branch(trimmed) {
        return Err(EnvironmentRuleError::ProtectedBranch);
    }
    Ok(())
}

/// Validates an environment URL (http/https only, bounded, no embedded credentials).
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::InvalidUrl`] when the URL is malformed or credential-bearing.
pub fn validate_environment_url(url: &str) -> Result<(), EnvironmentRuleError> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_ENVIRONMENT_URL_CHARS
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(EnvironmentRuleError::InvalidUrl);
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return Err(EnvironmentRuleError::InvalidUrl);
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return Err(EnvironmentRuleError::InvalidUrl);
    }
    if rest.is_empty() || rest.contains('@') || rest.contains('?') || rest.contains('#') {
        return Err(EnvironmentRuleError::InvalidUrl);
    }
    let authority = rest.split('/').next().unwrap_or(rest);
    if authority.is_empty() || authority.starts_with('-') || authority.ends_with('-') {
        return Err(EnvironmentRuleError::InvalidUrl);
    }
    Ok(())
}

/// Validates a deployment status transition.
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::InvalidTransition`] when the transition is not permitted.
pub fn validate_deployment_transition(
    from: DeploymentStatus,
    to: DeploymentStatus,
) -> Result<(), EnvironmentRuleError> {
    let allowed = matches!(
        (from, to),
        (
            DeploymentStatus::Queued,
            DeploymentStatus::Building
                | DeploymentStatus::Deploying
                | DeploymentStatus::Failed
                | DeploymentStatus::Cancelled
        ) | (
            DeploymentStatus::Building,
            DeploymentStatus::Deploying | DeploymentStatus::Failed | DeploymentStatus::Cancelled
        ) | (
            DeploymentStatus::Deploying,
            DeploymentStatus::Succeeded | DeploymentStatus::Failed | DeploymentStatus::Cancelled
        ) | (DeploymentStatus::Succeeded, DeploymentStatus::RolledBack)
    );
    if allowed {
        Ok(())
    } else {
        Err(EnvironmentRuleError::InvalidTransition { from, to })
    }
}

/// Validates an optimistic-concurrency revision precondition.
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::RevisionConflict`] when `expected` is present and differs.
pub fn check_environment_revision(
    current: u64,
    expected: Option<u64>,
) -> Result<(), EnvironmentRuleError> {
    if expected.is_some_and(|value| value != current) {
        Err(EnvironmentRuleError::RevisionConflict)
    } else {
        Ok(())
    }
}

/// Deterministic idempotency key for an environment deployment request.
///
/// The key is stable for `(environment, source type, exact commit, version/tag)` so replaying the
/// same deployment request (including duplicate alpha auto hooks and `Idempotency-Key` retries)
/// returns the existing deployment instead of dispatching a second provider trigger.
#[must_use]
pub fn deployment_idempotency_key(
    environment_id: &str,
    source_type: DeploymentSourceType,
    commit_sha: &str,
    version_tag: Option<&str>,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"atrium.environment.deployment.v1\0");
    hasher.update(environment_id.trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(source_type.as_str().as_bytes());
    hasher.update(b"\0");
    hasher.update(commit_sha.trim().to_ascii_lowercase().as_bytes());
    hasher.update(b"\0");
    hasher.update(version_tag.unwrap_or("").trim().as_bytes());
    let digest = hasher.finalize();
    let mut encoded = String::with_capacity(16 + digest.len() * 2);
    encoded.push_str("dep:v1:");
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut encoded, "{byte:02x}");
    }
    encoded
}

/// Deterministic fixed-length idempotency key for an implicit beta candidate promotion.
///
/// The key is stable for `(environment, candidate, version/tag)` and hashed to a fixed length so
/// every accepted tag length (including the maximum accepted ref length) stays within the
/// persisted `environment_deployments.idempotency_key` bound and remains usable for
/// `:fresh:<uuid>` retry suffixes. Explicit `Idempotency-Key` headers keep their caller key.
#[must_use]
pub fn candidate_promotion_idempotency_key(
    environment_id: &str,
    candidate_id: &str,
    version_tag: Option<&str>,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"atrium.environment.candidate_promotion.v1\0");
    hasher.update(environment_id.trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(candidate_id.trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(version_tag.unwrap_or("").trim().as_bytes());
    let digest = hasher.finalize();
    let mut encoded = String::with_capacity(16 + digest.len() * 2);
    encoded.push_str("cand:v1:");
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut encoded, "{byte:02x}");
    }
    encoded
}

/// Facts evaluated by the alpha automatic-deployment guard.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlphaAutoDeployInput<'a> {
    /// Environment kind.
    pub kind: EnvironmentKind,
    /// Environment policy.
    pub policy: DeployPolicy,
    /// Environment status.
    pub status: EnvironmentStatus,
    /// Requested source type.
    pub source_type: DeploymentSourceType,
    /// Whether the commit passed independent review.
    pub reviewed: bool,
    /// Whether the commit is on the project's default branch.
    pub on_default_branch: bool,
    /// Whether checkout sync confirmed the reviewed commit was pushed and CI triggered.
    pub checkout_sync_confirmed: bool,
    /// Exact reviewed merge commit.
    pub commit_sha: &'a str,
    /// Currently deployed commit on the environment, when any.
    pub current_commit: Option<&'a str>,
    /// Whether another deployment is already active.
    pub active_deployment: bool,
}

/// Evaluates whether an alpha environment should auto-deploy a reviewed merge commit.
///
/// # Errors
///
/// Returns a typed [`EnvironmentRuleError`] when any guard rejects the deployment.
pub fn evaluate_alpha_auto_deploy(
    input: &AlphaAutoDeployInput<'_>,
) -> Result<AutoDeployDecision, EnvironmentRuleError> {
    if !input.kind.is_alpha() {
        return Err(EnvironmentRuleError::AutoOnlyForAlpha);
    }
    if input.status != EnvironmentStatus::Active {
        return Err(EnvironmentRuleError::EnvironmentDisabled);
    }
    if input.policy != DeployPolicy::Auto {
        return Err(EnvironmentRuleError::AutoPolicyDisabled);
    }
    if !auto_deploy_allowed(input.kind, input.policy) {
        return Err(EnvironmentRuleError::AutoOnlyForAlpha);
    }
    if input.source_type != DeploymentSourceType::Commit {
        return Err(EnvironmentRuleError::AlphaRequiresReviewedDefaultCommit);
    }
    if !input.reviewed || !input.on_default_branch {
        return Err(EnvironmentRuleError::AlphaRequiresReviewedDefaultCommit);
    }
    if !input.checkout_sync_confirmed {
        return Err(EnvironmentRuleError::AlphaRequiresConfirmedSync);
    }
    let commit = input.commit_sha.trim().to_ascii_lowercase();
    if !is_full_commit_sha(&commit) {
        return Err(EnvironmentRuleError::InvalidCommitSha);
    }
    if input
        .current_commit
        .is_some_and(|current| current.eq_ignore_ascii_case(&commit))
    {
        return Ok(AutoDeployDecision::Duplicate);
    }
    if input.active_deployment {
        return Err(EnvironmentRuleError::ConcurrentDeploymentActive);
    }
    Ok(AutoDeployDecision::Trigger)
}

/// One selected task in a beta candidate manifest.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateTaskInput {
    /// Task identifier (UUID string).
    pub task_id: String,
    /// Whether the task is `done`.
    pub status_is_done: bool,
    /// Exact merge commit on the integration branch.
    pub merge_commit: Option<String>,
    /// Server-observed evidence that the task's verification passed.
    #[serde(default)]
    pub verified: bool,
    /// Server-observed evidence that the task's latest review decision approved the change.
    #[serde(default)]
    pub review_approved: bool,
    /// Whether this task has an unresolved merge conflict.
    #[serde(default)]
    pub has_conflict: bool,
}

/// Input to validate/freeze a beta release candidate manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetaCandidateInput {
    /// Candidate display name.
    pub name: String,
    /// Selected done tasks/merge commits.
    pub tasks: Vec<CandidateTaskInput>,
    /// Whether the pre-deploy test suite passed on the composed candidate.
    pub tests_passed: bool,
    /// Short test summary/evidence reference (never secrets).
    pub test_summary: String,
    /// Explicit conflict markers reported by the merge/conflict check.
    #[serde(default)]
    pub conflicts: Vec<String>,
}

/// Validated, canonical immutable candidate manifest derived from [`BetaCandidateInput`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateManifest {
    /// Candidate display name.
    pub name: String,
    /// Canonical sorted task selection.
    pub tasks: Vec<CandidateTaskEntry>,
    /// Passing test summary.
    pub test_summary: String,
    /// Canonical SHA-256 digest of the frozen manifest.
    pub digest: String,
}

/// Canonical frozen task entry in a candidate manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateTaskEntry {
    /// Task identifier.
    pub task_id: String,
    /// Exact lowercase merge commit.
    pub merge_commit: String,
}

/// Validates, canonicalizes and freezes a beta candidate manifest.
///
/// Rejects empty selections, non-done tasks, tasks without exact merge commits, duplicate tasks
/// (even if listed twice with different casing), unresolved conflicts and candidates whose tests
/// have not passed. Returns the deterministic immutable manifest snapshot with a SHA-256 digest.
///
/// # Errors
///
/// Returns a typed [`EnvironmentRuleError`] for the first violated candidate rule.
pub fn validate_beta_candidate(
    input: &BetaCandidateInput,
) -> Result<CandidateManifest, EnvironmentRuleError> {
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > MAX_CANDIDATE_NAME_CHARS {
        return Err(EnvironmentRuleError::CandidateEmpty);
    }
    if input.tasks.is_empty() {
        return Err(EnvironmentRuleError::CandidateEmpty);
    }
    if !input.conflicts.is_empty() || input.tasks.iter().any(|task| task.has_conflict) {
        return Err(EnvironmentRuleError::CandidateConflict);
    }
    if !input.tests_passed || input.test_summary.trim().is_empty() {
        return Err(EnvironmentRuleError::CandidateTestsRequired);
    }
    let mut entries: Vec<CandidateTaskEntry> = Vec::with_capacity(input.tasks.len());
    for task in &input.tasks {
        if !task.status_is_done {
            return Err(EnvironmentRuleError::CandidateTaskNotDone);
        }
        let merge_commit = task
            .merge_commit
            .as_deref()
            .map(str::trim)
            .filter(|value| is_full_commit_sha(value))
            .map(str::to_ascii_lowercase)
            .ok_or(EnvironmentRuleError::CandidateMissingMergeCommit)?;
        if !task.verified {
            return Err(EnvironmentRuleError::CandidateTaskUnverified);
        }
        if !task.review_approved {
            return Err(EnvironmentRuleError::CandidateReviewNotApproved);
        }
        if entries
            .iter()
            .any(|entry| entry.task_id == task.task_id.trim())
        {
            return Err(EnvironmentRuleError::CandidateDuplicateTask);
        }
        if entries
            .iter()
            .any(|entry| entry.merge_commit == merge_commit)
        {
            return Err(EnvironmentRuleError::CandidateDuplicateMergeCommit);
        }
        entries.push(CandidateTaskEntry {
            task_id: task.task_id.trim().to_owned(),
            merge_commit,
        });
    }
    entries.sort_by(|left, right| {
        left.task_id
            .cmp(&right.task_id)
            .then_with(|| left.merge_commit.cmp(&right.merge_commit))
    });
    let mut hasher = Sha256::new();
    hasher.update(b"atrium.environment.candidate.v1\0");
    hasher.update(name.as_bytes());
    hasher.update(b"\0");
    for entry in &entries {
        hasher.update(entry.task_id.as_bytes());
        hasher.update(b":");
        hasher.update(entry.merge_commit.as_bytes());
        hasher.update(b"\n");
    }
    hasher.update(input.test_summary.trim().as_bytes());
    let digest = hasher
        .finalize()
        .iter()
        .fold(String::with_capacity(64), |mut acc, byte| {
            use std::fmt::Write as _;
            let _ = write!(&mut acc, "{byte:02x}");
            acc
        });
    Ok(CandidateManifest {
        name: name.to_owned(),
        tasks: entries,
        test_summary: input.test_summary.trim().to_owned(),
        digest,
    })
}

/// Validates that selected tasks form a contiguous prefix of persisted merge history.
///
/// Deploying a candidate's head commit includes every merge up to that commit, so selecting tasks
/// `A` and `C` while skipping an intervening merged task `B` would silently include `B`, and
/// selecting `B` alone while an earlier merged task `A` exists would silently include `A`. The
/// server passes the project's ordered merged task ids (oldest to newest) and the selected task
/// ids; any unselected merged predecessor or gap before the head commit is rejected.
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::CandidateSelectionGap`] when selected tasks are missing from
/// history, omit an earlier merged task, or have unselected merged tasks between them.
pub fn validate_candidate_selection_contiguous(
    selected_task_ids: &[String],
    ordered_merged_task_ids: &[String],
) -> Result<(), EnvironmentRuleError> {
    let selected: std::collections::BTreeSet<&str> = selected_task_ids
        .iter()
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
        .collect();
    if selected.is_empty() {
        return Err(EnvironmentRuleError::CandidateEmpty);
    }
    let mut positions = Vec::new();
    for (position, id) in ordered_merged_task_ids.iter().enumerate() {
        if selected.contains(id.trim()) {
            positions.push(position);
        }
    }
    if positions.len() != selected.len() {
        return Err(EnvironmentRuleError::CandidateSelectionGap);
    }
    positions.sort_unstable();
    if let (Some(first), Some(last)) = (positions.first(), positions.last()) {
        // The deployed head commit contains every earlier merged task, so a candidate may not
        // start after an unselected predecessor and may not leave gaps before its head.
        if *first != 0 || last - first + 1 != positions.len() {
            return Err(EnvironmentRuleError::CandidateSelectionGap);
        }
    }
    Ok(())
}

/// One persisted merged task fact used to resolve selection prerequisites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateHistoryEntry {
    /// Task identifier (UUID string).
    pub task_id: String,
    /// Exact merged commit on the integration branch.
    pub merge_commit: String,
    /// Task branch base recorded by the run, when known.
    #[serde(default)]
    pub base_commit: Option<String>,
    /// Task branch head recorded by the run, when known.
    #[serde(default)]
    pub head_commit: Option<String>,
}

/// Validates selective beta candidate prerequisites against persisted merge history.
///
/// A selected task requires every merged predecessor its branch was based on (its run
/// `base_commit` equals a predecessor's merge or head commit, transitively). Independent later
/// tasks, whose base does not build on an unselected predecessor, may therefore be deployed
/// without selecting unrelated earlier tasks. Legacy/unknown-base tasks fail closed by requiring
/// all earlier merged tasks so an unselected predecessor can never be included silently.
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::CandidateSelectionGap`] when a selected task is missing from
/// history or omits a required merged prerequisite/conflicting predecessor.
pub fn validate_candidate_selection_dependencies(
    selected_task_ids: &[String],
    ordered_history: &[CandidateHistoryEntry],
) -> Result<(), EnvironmentRuleError> {
    let selected: std::collections::BTreeSet<String> = selected_task_ids
        .iter()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .collect();
    if selected.is_empty() {
        return Err(EnvironmentRuleError::CandidateEmpty);
    }
    let mut selected_indices = Vec::new();
    for (index, entry) in ordered_history.iter().enumerate() {
        if selected.contains(entry.task_id.trim()) {
            selected_indices.push(index);
        }
    }
    if selected_indices.len() != selected.len() {
        return Err(EnvironmentRuleError::CandidateSelectionGap);
    }
    // The project's proven baseline is the persisted branch base of the earliest merged task.
    // Later independent tasks may share that baseline; any other unlinked base is unproven and
    // must fail closed instead of composing on an arbitrary commit.
    let root_baseline = ordered_history
        .first()
        .and_then(|entry| entry.base_commit.as_deref())
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| is_full_commit_sha(value));
    // Resolve direct prerequisites by index. Legacy entries without a recorded base fail closed
    // by requiring every earlier merged task; explicit bases link only to the exact earlier
    // merged/head commit they build on or the proven project baseline.
    let mut requires_all_earlier = vec![false; ordered_history.len()];
    let mut unproven_base = vec![false; ordered_history.len()];
    let mut direct: Vec<Vec<usize>> = vec![Vec::new(); ordered_history.len()];
    for (index, entry) in ordered_history.iter().enumerate() {
        let base = entry
            .base_commit
            .as_deref()
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| !value.is_empty());
        match base {
            None => requires_all_earlier[index] = true,
            Some(base) => {
                if !is_full_commit_sha(&base) {
                    unproven_base[index] = true;
                    continue;
                }
                for (earlier_index, earlier) in ordered_history[..index].iter().enumerate() {
                    let merge = earlier.merge_commit.trim().to_ascii_lowercase();
                    let head = earlier
                        .head_commit
                        .as_deref()
                        .map(|value| value.trim().to_ascii_lowercase());
                    if merge == base || head.as_deref() == Some(base.as_str()) {
                        direct[index].push(earlier_index);
                    }
                }
                if direct[index].is_empty() && root_baseline.as_deref() != Some(base.as_str()) {
                    unproven_base[index] = true;
                }
            }
        }
    }
    let selected_flags: Vec<bool> = ordered_history
        .iter()
        .map(|entry| selected.contains(entry.task_id.trim()))
        .collect();
    // Every prerequisite (transitively) of a selected task must also be selected. A selected
    // task with an unknown/legacy base requires the whole earlier merged prefix, while a selected
    // task whose explicit base is unlinked from persisted ancestry fails closed.
    let mut visited = vec![false; ordered_history.len()];
    for root in selected_indices {
        if unproven_base[root] {
            return Err(EnvironmentRuleError::CandidateBaselineUnverified);
        }
        if requires_all_earlier[root] && (0..root).any(|earlier| !selected_flags[earlier]) {
            return Err(EnvironmentRuleError::CandidateSelectionGap);
        }
        if visited[root] {
            continue;
        }
        let mut stack = direct[root].clone();
        visited[root] = true;
        while let Some(index) = stack.pop() {
            if unproven_base[index] {
                return Err(EnvironmentRuleError::CandidateBaselineUnverified);
            }
            if !selected_flags[index] {
                return Err(EnvironmentRuleError::CandidateSelectionGap);
            }
            if visited[index] {
                continue;
            }
            visited[index] = true;
            if requires_all_earlier[index] && (0..index).any(|earlier| !selected_flags[earlier]) {
                return Err(EnvironmentRuleError::CandidateSelectionGap);
            }
            stack.extend(direct[index].iter().copied());
        }
    }
    Ok(())
}

/// Resolves and validates the proven composition baseline for selected candidate tasks.
///
/// The baseline is the persisted branch base of the earliest merged task in the project. Every
/// selected task must have full base/head/merge commit evidence and its base must be either that
/// proven baseline or a selected predecessor's commit (already enforced by
/// [`validate_candidate_selection_dependencies`]).
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::CandidateCompositionMissingEvidence`] when any selected task
/// lacks full base/head/merge evidence or the project has no persisted baseline, and
/// [`EnvironmentRuleError::CandidateBaselineUnverified`] when a task base is unlinked.
pub fn resolve_candidate_composition_baseline(
    selected_task_ids: &[String],
    ordered_history: &[CandidateHistoryEntry],
) -> Result<String, EnvironmentRuleError> {
    validate_candidate_selection_dependencies(selected_task_ids, ordered_history)?;
    let baseline = ordered_history
        .first()
        .and_then(|entry| entry.base_commit.as_deref())
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| is_full_commit_sha(value))
        .ok_or(EnvironmentRuleError::CandidateCompositionMissingEvidence)?;
    let selected: BTreeSet<String> = selected_task_ids
        .iter()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .collect();
    for entry in ordered_history {
        if !selected.contains(entry.task_id.trim()) {
            continue;
        }
        let base = entry
            .base_commit
            .as_deref()
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| is_full_commit_sha(value))
            .ok_or(EnvironmentRuleError::CandidateCompositionMissingEvidence)?;
        if base != baseline {
            let linked = ordered_history
                .iter()
                .take_while(|candidate| candidate.task_id != entry.task_id)
                .any(|earlier| {
                    earlier.merge_commit.trim().eq_ignore_ascii_case(&base)
                        || earlier
                            .head_commit
                            .as_deref()
                            .is_some_and(|head| head.trim().eq_ignore_ascii_case(&base))
                });
            if !linked {
                return Err(EnvironmentRuleError::CandidateBaselineUnverified);
            }
        }
        for value in [
            Some(entry.merge_commit.as_str()),
            entry.head_commit.as_deref(),
        ] {
            if !value.is_some_and(is_full_commit_sha) {
                return Err(EnvironmentRuleError::CandidateCompositionMissingEvidence);
            }
        }
    }
    Ok(baseline)
}

/// Returns the verified commit ancestry reachable from `commit` using persisted merge evidence.
///
/// Every persisted merged task run establishes that its `base_commit` and `head_commit` are
/// ancestors of its `merge_commit`, and that `base_commit` is an ancestor of `head_commit`.
/// Traversing those edges yields the exact commits the server can attribute to a deployment
/// without trusting arbitrary manifest claims. The returned set always includes `commit` itself
/// (normalized lowercase) when it is a full commit sha.
#[must_use]
pub fn verified_commit_ancestors(
    commit: &str,
    history: &[CandidateHistoryEntry],
) -> BTreeSet<String> {
    let start = commit.trim().to_ascii_lowercase();
    let mut result = BTreeSet::new();
    if !is_full_commit_sha(&start) {
        return result;
    }
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for entry in history {
        let normalize = |raw: Option<&str>| -> Option<String> {
            raw.map(|value| value.trim().to_ascii_lowercase())
                .filter(|value| is_full_commit_sha(value))
        };
        let merge = normalize(Some(entry.merge_commit.as_str()));
        let base = normalize(entry.base_commit.as_deref());
        let head = normalize(entry.head_commit.as_deref());
        if let Some(merge) = merge {
            if let Some(parent) = base.clone() {
                edges.entry(merge.clone()).or_default().insert(parent);
            }
            if let Some(parent) = head.clone() {
                edges.entry(merge).or_default().insert(parent);
            }
        }
        if let (Some(parent), Some(head)) = (base, head) {
            edges.entry(head).or_default().insert(parent);
        }
    }
    let mut queue = VecDeque::from([start.clone()]);
    result.insert(start);
    while let Some(current) = queue.pop_front() {
        if let Some(parents) = edges.get(&current) {
            for parent in parents {
                if result.insert(parent.clone()) {
                    queue.push_back(parent.clone());
                }
            }
        }
    }
    result
}

/// True when `ancestor` equals `descendant` or is reachable through persisted merge evidence.
#[must_use]
pub fn commit_is_verified_ancestor(
    ancestor: &str,
    descendant: &str,
    history: &[CandidateHistoryEntry],
) -> bool {
    let ancestor = ancestor.trim().to_ascii_lowercase();
    if !is_full_commit_sha(&ancestor) {
        return false;
    }
    verified_commit_ancestors(descendant, history).contains(&ancestor)
}

/// One task source commit selected for actual candidate-tree composition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateCompositionTask {
    /// Task identifier (UUID string).
    pub task_id: String,
    /// Task branch base commit recorded by the run.
    pub base_commit: String,
    /// Exact task branch head commit containing the task's change.
    pub head_commit: String,
    /// Exact merge commit recorded when the task landed on the integration branch.
    pub merge_commit: String,
}

/// Canonical request sent to a provider/CI candidate composer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateCompositionRequest {
    /// Owning project id (UUID string).
    pub project_id: String,
    /// Target beta environment id (UUID string).
    pub environment_id: String,
    /// Candidate display name.
    pub name: String,
    /// Base commit selected changes are composed onto.
    pub base_commit: String,
    /// Selected task source commits in persisted merge-history order.
    pub tasks: Vec<CandidateCompositionTask>,
}

/// Outcome reported by a provider/CI candidate composer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateCompositionReport {
    /// Provider/CI composition status.
    pub status: CandidateCompositionStatus,
    /// Exact commit SHA of the composed candidate tree.
    pub composed_commit_sha: Option<String>,
    /// Exact git tree SHA of the composed candidate tree, when reported.
    pub tree_sha: Option<String>,
    /// Immutable artifact/bundle digest (`sha256:<64 hex>` or 64 hex), when reported.
    pub artifact_digest: Option<String>,
    /// Exact source commits included in the composed tree.
    #[serde(default)]
    pub source_commits: Vec<String>,
    /// Exact baseline commit the provider/CI composed the selected task changes onto.
    #[serde(default)]
    pub base_commit: Option<String>,
    /// Commits the provider/CI verified as ancestors of the composed result (baseline + sources).
    #[serde(default)]
    pub verified_ancestors: Vec<String>,
    /// Test summary produced by the composed candidate test run.
    pub test_summary: Option<String>,
    /// Conflicts reported by composition/merge.
    #[serde(default)]
    pub conflicts: Vec<String>,
    /// Safe redacted error summary on failure.
    pub error: Option<String>,
}

/// Provider/CI candidate composition status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateCompositionStatus {
    /// Composition succeeded, tests passed and no conflicts were reported.
    Succeeded,
    /// Composition reported unresolved merge conflicts.
    Conflict,
    /// Composed candidate tests failed.
    TestsFailed,
    /// Composition/build failed for another reason.
    Failed,
}

/// Server-validated immutable candidate composition identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedCandidateComposition {
    /// Exact composed commit SHA.
    pub composed_commit_sha: String,
    /// Exact composed tree SHA.
    pub tree_sha: String,
    /// Immutable artifact/bundle digest.
    pub artifact_digest: String,
    /// Exact source commits included in the composed tree.
    pub source_commits: Vec<String>,
    /// Proven baseline commit the composed tree is based on.
    pub base_commit: String,
    /// Commits verified as ancestors of the composed tree (baseline + selected sources).
    pub verified_ancestors: Vec<String>,
    /// Provider-reported test summary for the composed tree.
    pub test_summary: String,
}

/// Returns true when `value` is a full 64-character lowercase/uppercase hex SHA-256 digest.
#[must_use]
pub fn is_full_sha256_hex(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.len() == 64 && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Validates an immutable artifact digest (`sha256:<64 hex>` or bare 64 hex).
#[must_use]
pub fn is_immutable_artifact_digest(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.len() == 64 {
        return is_full_sha256_hex(trimmed);
    }
    trimmed
        .strip_prefix("sha256:")
        .is_some_and(is_full_sha256_hex)
}

/// Deterministic digest identifying a candidate composition request for idempotency.
///
/// The digest binds project, beta environment, candidate name, composition base commit and every
/// selected task's base/head/merge commits in canonical order. Replaying the same selection
/// resolves to the same candidate even if a provider produces a fresh commit timestamp.
#[must_use]
pub fn candidate_composition_request_digest(request: &CandidateCompositionRequest) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"atrium.environment.candidate.compose.v1\0");
    hasher.update(request.project_id.trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(request.environment_id.trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(request.name.trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(request.base_commit.trim().to_ascii_lowercase().as_bytes());
    hasher.update(b"\n");
    for task in &request.tasks {
        hasher.update(task.task_id.trim().as_bytes());
        hasher.update(b":");
        hasher.update(task.base_commit.trim().to_ascii_lowercase().as_bytes());
        hasher.update(b":");
        hasher.update(task.head_commit.trim().to_ascii_lowercase().as_bytes());
        hasher.update(b":");
        hasher.update(task.merge_commit.trim().to_ascii_lowercase().as_bytes());
        hasher.update(b"\n");
    }
    hasher
        .finalize()
        .iter()
        .fold(String::with_capacity(64), |mut acc, byte| {
            use std::fmt::Write as _;
            let _ = write!(&mut acc, "{byte:02x}");
            acc
        })
}

/// Validates a provider/CI composition report against the exact selected task commits.
///
/// Rejects conflicts, failed tests/builds, missing composed commit/tree/artifact identity, and
/// reports whose included source commits differ from the selected task branch heads. This is the
/// server-side gate that guarantees a frozen beta candidate represents (and was tested as) the
/// actual composed tree selected by the user, never a single task's merge commit that may contain
/// unselected predecessor changes.
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::CandidateConflict`],
/// [`EnvironmentRuleError::CandidateTestsRequired`],
/// [`EnvironmentRuleError::CandidateCompositionFailed`],
/// [`EnvironmentRuleError::CandidateCompositionInvalid`] or
/// [`EnvironmentRuleError::CandidateCompositionMismatch`].
#[allow(clippy::too_many_lines)]
pub fn validate_candidate_composition_report(
    request: &CandidateCompositionRequest,
    report: &CandidateCompositionReport,
) -> Result<ValidatedCandidateComposition, EnvironmentRuleError> {
    if !report.conflicts.is_empty() || report.status == CandidateCompositionStatus::Conflict {
        return Err(EnvironmentRuleError::CandidateConflict);
    }
    match report.status {
        CandidateCompositionStatus::Succeeded => {}
        CandidateCompositionStatus::TestsFailed => {
            return Err(EnvironmentRuleError::CandidateTestsRequired);
        }
        CandidateCompositionStatus::Failed => {
            return Err(EnvironmentRuleError::CandidateCompositionFailed);
        }
        CandidateCompositionStatus::Conflict => unreachable!(),
    }
    let test_summary = report
        .test_summary
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(EnvironmentRuleError::CandidateTestsRequired)?;
    let composed_commit_sha = report
        .composed_commit_sha
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .filter(|value| is_full_commit_sha(value))
        .ok_or(EnvironmentRuleError::CandidateCompositionInvalid)?;
    let tree_sha = report
        .tree_sha
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .filter(|value| is_full_commit_sha(value))
        .ok_or(EnvironmentRuleError::CandidateCompositionInvalid)?;
    let artifact_digest = report
        .artifact_digest
        .as_deref()
        .map(str::trim)
        .filter(|value| is_immutable_artifact_digest(value))
        .map(|value| {
            if value.len() == 64 {
                format!("sha256:{}", value.to_ascii_lowercase())
            } else {
                format!(
                    "sha256:{}",
                    value
                        .strip_prefix("sha256:")
                        .unwrap_or(value)
                        .to_ascii_lowercase()
                )
            }
        })
        .ok_or(EnvironmentRuleError::CandidateCompositionInvalid)?;
    let request_base = request.base_commit.trim().to_ascii_lowercase();
    if !is_full_commit_sha(&request_base) {
        return Err(EnvironmentRuleError::CandidateBaselineUnverified);
    }
    let reported_base = report
        .base_commit
        .as_deref()
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| is_full_commit_sha(value))
        .ok_or(EnvironmentRuleError::CandidateBaselineUnverified)?;
    if reported_base != request_base {
        return Err(EnvironmentRuleError::CandidateBaselineUnverified);
    }
    let selected_heads: std::collections::BTreeSet<String> = request
        .tasks
        .iter()
        .map(|task| task.head_commit.trim().to_ascii_lowercase())
        .filter(|value| is_full_commit_sha(value))
        .collect();
    if selected_heads.is_empty() || selected_heads.len() != request.tasks.len() {
        return Err(EnvironmentRuleError::CandidateCompositionMissingEvidence);
    }
    let reported: std::collections::BTreeSet<String> = report
        .source_commits
        .iter()
        .map(|value| value.trim().to_ascii_lowercase())
        .collect();
    if reported.len() != report.source_commits.len() || reported != selected_heads {
        return Err(EnvironmentRuleError::CandidateCompositionMismatch);
    }
    let mut verified_ancestors = BTreeSet::new();
    for raw in &report.verified_ancestors {
        let commit = raw.trim().to_ascii_lowercase();
        if !is_full_commit_sha(&commit) {
            return Err(EnvironmentRuleError::CandidateAncestryUnverified);
        }
        verified_ancestors.insert(commit);
    }
    if verified_ancestors.len() != report.verified_ancestors.len()
        || !verified_ancestors.contains(&request_base)
        || !selected_heads
            .iter()
            .all(|head| verified_ancestors.contains(head))
    {
        return Err(EnvironmentRuleError::CandidateAncestryUnverified);
    }
    let source_commits = request
        .tasks
        .iter()
        .map(|task| task.head_commit.trim().to_ascii_lowercase())
        .collect();
    Ok(ValidatedCandidateComposition {
        composed_commit_sha,
        tree_sha,
        artifact_digest,
        source_commits,
        base_commit: request_base,
        verified_ancestors: verified_ancestors.into_iter().collect(),
        test_summary: test_summary.to_owned(),
    })
}

/// Rejects mutation of a candidate manifest once frozen/promoted/superseded.
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::CandidateImmutable`] for immutable statuses.
pub fn ensure_candidate_mutable(status: CandidateStatus) -> Result<(), EnvironmentRuleError> {
    if status.is_immutable() {
        Err(EnvironmentRuleError::CandidateImmutable)
    } else {
        Ok(())
    }
}

/// Facts evaluated by the production deployment approval guard.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProductionDeployInput<'a> {
    /// Environment kind.
    pub kind: EnvironmentKind,
    /// Environment policy.
    pub policy: DeployPolicy,
    /// Environment protected flag.
    pub protected: bool,
    /// Environment status.
    pub status: EnvironmentStatus,
    /// True only when the approver authenticated as a human browser session (never PAT,
    /// worker/agent token or any automated actor).
    pub approver_is_human: bool,
    /// True when the human holds owner/manager rights.
    pub approver_authorized: bool,
    /// Explicit approval reason (non-empty).
    pub reason: &'a str,
    /// Status of the referenced beta snapshot deployment.
    pub target_beta_status: DeploymentStatus,
    /// True when the target is the latest succeeded stable beta snapshot.
    pub target_is_latest_stable_beta: bool,
    /// Exact commit sha of the beta snapshot.
    pub target_commit_sha: &'a str,
    /// Whether another deployment is already active on production.
    pub active_deployment: bool,
}

/// Evaluates whether a production deployment may be approved and queued.
///
/// Production is never automatic: callers must satisfy every guard including an explicit human
/// owner/manager approver, a reason, a succeeded latest beta snapshot and an exact commit sha.
///
/// # Errors
///
/// Returns a typed [`EnvironmentRuleError`] for the first violated guard.
pub fn evaluate_production_deploy(
    input: &ProductionDeployInput<'_>,
) -> Result<(), EnvironmentRuleError> {
    if !input.kind.is_production() {
        return Err(EnvironmentRuleError::ProductionTargetNotStableBeta);
    }
    validate_environment_config(input.kind, input.policy, input.protected)?;
    if input.status != EnvironmentStatus::Active {
        return Err(EnvironmentRuleError::EnvironmentDisabled);
    }
    if !input.approver_is_human || !input.approver_authorized {
        return Err(EnvironmentRuleError::ProductionApproverNotAuthorized);
    }
    if input.reason.trim().is_empty() || input.reason.chars().count() > MAX_DEPLOYMENT_REASON_CHARS
    {
        return Err(EnvironmentRuleError::ProductionReasonRequired);
    }
    if input.target_beta_status != DeploymentStatus::Succeeded
        || !input.target_is_latest_stable_beta
    {
        return Err(EnvironmentRuleError::ProductionTargetNotStableBeta);
    }
    if !is_full_commit_sha(input.target_commit_sha) {
        return Err(EnvironmentRuleError::InvalidCommitSha);
    }
    if input.active_deployment {
        return Err(EnvironmentRuleError::ConcurrentDeploymentActive);
    }
    Ok(())
}

/// Maximum supported production approval threshold.
pub const MAX_REQUIRED_APPROVALS: u32 = 10;

/// Outcome of evaluating distinct human production approvals against an environment threshold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductionApprovalProgress {
    /// More distinct approvers are required before the deployment may be dispatched.
    AwaitingApproval {
        /// Distinct authorized approvals recorded so far.
        collected: u32,
        /// Required distinct authorized approvals.
        required: u32,
    },
    /// Threshold reached; the provider dispatch may proceed.
    ThresholdReached,
}

/// Evaluates distinct production approval counts and rejects duplicate approvers.
///
/// Production requires at least one human owner/manager approval and can require up to
/// [`MAX_REQUIRED_APPROVALS`] distinct human approvals. A single approver can never satisfy a
/// threshold above one by repeating the approval.
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::ProductionApprovalThresholdInvalid`] for out-of-range
/// thresholds and [`EnvironmentRuleError::ProductionApprovalAlreadyRecorded`] when the same
/// approver already approved the deployment.
pub fn evaluate_production_approval_threshold(
    required_approvals: u32,
    distinct_approvals: u32,
    approver_already_approved: bool,
) -> Result<ProductionApprovalProgress, EnvironmentRuleError> {
    if !(1..=MAX_REQUIRED_APPROVALS).contains(&required_approvals) {
        return Err(EnvironmentRuleError::ProductionApprovalThresholdInvalid);
    }
    if approver_already_approved {
        return Err(EnvironmentRuleError::ProductionApprovalAlreadyRecorded);
    }
    if distinct_approvals >= required_approvals {
        Ok(ProductionApprovalProgress::ThresholdReached)
    } else {
        Ok(ProductionApprovalProgress::AwaitingApproval {
            collected: distinct_approvals,
            required: required_approvals,
        })
    }
}

/// Evaluates a rollback request to a previous succeeded deployment in the same environment.
///
/// # Errors
///
/// Returns a typed [`EnvironmentRuleError`] when the target is not a different succeeded
/// deployment of the same environment or another deployment is currently in flight.
pub fn validate_rollback(
    environment_id: &str,
    current_deployment_id: Option<&str>,
    target_deployment_id: &str,
    target_environment_id: &str,
    target_status: DeploymentStatus,
    active_deployment: bool,
) -> Result<(), EnvironmentRuleError> {
    if environment_id.trim() != target_environment_id.trim() {
        return Err(EnvironmentRuleError::RollbackTargetMismatch);
    }
    if !target_status.is_succeeded() {
        return Err(EnvironmentRuleError::RollbackTargetNotSucceeded);
    }
    if current_deployment_id.is_some_and(|current| current.trim() == target_deployment_id.trim()) {
        return Err(EnvironmentRuleError::RollbackTargetSameDeployment);
    }
    if active_deployment {
        return Err(EnvironmentRuleError::ConcurrentDeploymentActive);
    }
    Ok(())
}

/// Computes the status applied to the superseded current deployment when a rollback starts.
///
/// A succeeded current deployment becomes `rolled_back`; a failed/cancelled current deployment
/// stays unchanged. In-flight/queued deployments cannot be rolled back concurrently.
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::ConcurrentDeploymentActive`] when the current deployment is
/// still active.
pub fn rollback_marks_current(
    current_status: Option<DeploymentStatus>,
) -> Result<Option<DeploymentStatus>, EnvironmentRuleError> {
    if current_status.is_some_and(DeploymentStatus::is_active) {
        return Err(EnvironmentRuleError::ConcurrentDeploymentActive);
    }
    match current_status {
        Some(DeploymentStatus::Succeeded) => Ok(Some(DeploymentStatus::RolledBack)),
        _ => Ok(None),
    }
}

/// Returns true when a provider config JSON key looks like a raw secret field.
#[must_use]
pub fn is_secret_like_key(key: &str) -> bool {
    let normalized = key.to_ascii_lowercase().replace(['-', ' '], "_");
    if matches!(normalized.as_str(), "secret_ref" | "secret_reference") {
        return false;
    }
    normalized.contains("token")
        || normalized.contains("secret")
        || normalized.contains("password")
        || normalized.contains("passwd")
        || normalized.contains("credential")
        || normalized.contains("private")
        || normalized.contains("passphrase")
        || normalized.contains("authorization")
        || normalized.contains("cookie")
        || normalized.contains("session")
        || normalized.contains("bearer")
        || normalized.contains("api_key")
        || normalized.contains("apikey")
        || normalized.contains("access_key")
        || normalized.contains("signature")
        || matches!(
            normalized.as_str(),
            "auth" | "headers" | "header" | "key" | "keys"
        )
        || normalized.ends_with("_auth")
        || normalized.ends_with("_key")
}

/// Validates provider configuration contains only non-secret fields and secret references.
///
/// Secret-like keys are rejected unless they are an explicit `secret_ref` pointer (for example
/// `secret://atrium/gitea-actions-token` or `vault://...`). String values that look like raw
/// bearer tokens or common provider token prefixes are rejected as well.
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::SecretMaterialForbidden`] on any secret-like content.
pub fn validate_provider_config(config: &serde_json::Value) -> Result<(), EnvironmentRuleError> {
    match config {
        serde_json::Value::Object(map) => {
            for (key, value) in map {
                if is_secret_like_key(key) {
                    return Err(EnvironmentRuleError::SecretMaterialForbidden);
                }
                if key.eq_ignore_ascii_case("secret_ref") {
                    let Some(reference) = value.as_str() else {
                        return Err(EnvironmentRuleError::SecretMaterialForbidden);
                    };
                    if !is_allowed_secret_reference(reference) {
                        return Err(EnvironmentRuleError::SecretMaterialForbidden);
                    }
                    continue;
                }
                validate_provider_config(value)?;
            }
            Ok(())
        }
        serde_json::Value::Array(items) => {
            for item in items {
                validate_provider_config(item)?;
            }
            Ok(())
        }
        serde_json::Value::String(value) => {
            if looks_like_raw_secret(value) {
                Err(EnvironmentRuleError::SecretMaterialForbidden)
            } else {
                Ok(())
            }
        }
        _ => Ok(()),
    }
}

fn is_sensitive_query_key(key: &str) -> bool {
    let normalized = key.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    let compact: String = normalized
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    [
        "token",
        "secret",
        "password",
        "passwd",
        "credential",
        "signature",
        "authorization",
        "apikey",
        "accesskey",
        "secretkey",
        "privatekey",
        "session",
        "jwt",
        "bearer",
        "cookie",
        "auth",
    ]
    .iter()
    .any(|needle| compact.contains(needle))
        || matches!(compact.as_str(), "key" | "sig")
}

fn contains_sensitive_assignment(lower: &str) -> bool {
    lower
        .split(|ch: char| ch.is_whitespace() || matches!(ch, '?' | '&' | ';' | ','))
        .filter_map(|part| part.split_once('='))
        .any(|(key, value)| !value.trim().is_empty() && is_sensitive_query_key(key))
}

fn url_like_value_contains_secret(value: &str) -> bool {
    let Some((scheme, rest)) = value.split_once("://") else {
        return false;
    };
    if scheme.is_empty() || rest.is_empty() {
        return true;
    }
    if value
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return true;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    if authority.is_empty() || authority.contains('@') {
        return true;
    }
    if value
        .split_once('#')
        .is_some_and(|(_, fragment)| !fragment.is_empty())
    {
        return true;
    }
    false
}

/// Returns true when a string looks like a raw credential/token rather than a reference.
///
/// URL-like strings with embedded userinfo, fragments or sensitive query parameters
/// (`token=`, `api_key=`, `password=`, ...) are treated as secret material so provider
/// configuration can never store credentials in URLs.
#[must_use]
pub fn looks_like_raw_secret(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("bearer ")
        || lower.starts_with("basic ")
        || trimmed.starts_with("ghp_")
        || trimmed.starts_with("gho_")
        || trimmed.starts_with("github_pat_")
        || trimmed.starts_with("glpat-")
        || trimmed.starts_with("atr_pat_")
        || trimmed.starts_with("atr_agt_")
        || trimmed.starts_with("sk-")
        || lower.starts_with("akia")
        || lower.starts_with("asia")
        || lower.starts_with("xoxb-")
        || lower.starts_with("xoxp-")
        || lower.starts_with("aiza")
        || lower.starts_with("eyj")
        || url_like_value_contains_secret(trimmed)
        || contains_sensitive_assignment(&lower)
}

/// Returns true when a secret reference is an allowed pointer form (never a raw secret).
#[must_use]
pub fn is_allowed_secret_reference(reference: &str) -> bool {
    let trimmed = reference.trim();
    if trimmed.is_empty() || trimmed.len() > 512 || looks_like_raw_secret(trimmed) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    ["secret://", "env://", "vault://", "ref://"]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
        && !trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
}

/// Validates a slug (`[a-z0-9][a-z0-9-]{0,63}`).
///
/// # Errors
///
/// Returns [`EnvironmentRuleError::InvalidRef`] when malformed.
pub fn validate_environment_slug(slug: &str) -> Result<(), EnvironmentRuleError> {
    let trimmed = slug.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_ENVIRONMENT_SLUG_CHARS
        || trimmed.starts_with('-')
        || trimmed.ends_with('-')
        || !trimmed
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        || trimmed.contains("--")
    {
        return Err(EnvironmentRuleError::InvalidRef);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SHA_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const SHA_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const SHA_C: &str = "cccccccccccccccccccccccccccccccccccccccc";

    #[test]
    fn environment_config_forbids_automatic_production() {
        assert_eq!(
            validate_environment_config(EnvironmentKind::Production, DeployPolicy::Auto, true),
            Err(EnvironmentRuleError::ProductionAutoForbidden)
        );
        assert_eq!(
            validate_environment_config(EnvironmentKind::Production, DeployPolicy::Manual, true),
            Err(EnvironmentRuleError::ProductionRequiresApproval)
        );
        assert_eq!(
            validate_environment_config(EnvironmentKind::Production, DeployPolicy::Approval, false),
            Err(EnvironmentRuleError::ProductionRequiresProtected)
        );
        assert!(
            validate_environment_config(EnvironmentKind::Production, DeployPolicy::Approval, true)
                .is_ok()
        );
        assert!(
            validate_environment_config(EnvironmentKind::Alpha, DeployPolicy::Auto, false).is_ok()
        );
        assert_eq!(
            validate_environment_config(EnvironmentKind::Beta, DeployPolicy::Auto, false),
            Err(EnvironmentRuleError::AutoOnlyForAlpha)
        );
        for kind in [
            EnvironmentKind::Alpha,
            EnvironmentKind::Beta,
            EnvironmentKind::Custom,
        ] {
            assert_eq!(
                validate_environment_config(kind, DeployPolicy::Approval, false),
                Err(EnvironmentRuleError::ApprovalOnlyForProduction),
                "{kind:?}"
            );
            assert!(
                validate_environment_config(kind, DeployPolicy::Manual, false).is_ok(),
                "{kind:?}"
            );
        }
        assert!(!auto_deploy_allowed(
            EnvironmentKind::Production,
            DeployPolicy::Auto
        ));
        assert!(!auto_deploy_allowed(
            EnvironmentKind::Production,
            DeployPolicy::Approval
        ));
        assert!(auto_deploy_allowed(
            EnvironmentKind::Alpha,
            DeployPolicy::Auto
        ));
    }

    #[test]
    fn production_kind_cannot_be_entered_or_left_by_reclassification() {
        use EnvironmentKind::{Alpha, Beta, Custom, Production};
        for kind in [Alpha, Beta, Custom] {
            assert_eq!(
                validate_environment_reclassification(kind, Production),
                Err(EnvironmentRuleError::ProductionKindImmutable),
                "{kind:?} -> production"
            );
            assert_eq!(
                validate_environment_reclassification(Production, kind),
                Err(EnvironmentRuleError::ProductionKindImmutable),
                "production -> {kind:?}"
            );
            assert_eq!(validate_environment_reclassification(kind, kind), Ok(()));
        }
        assert_eq!(
            validate_environment_reclassification(Production, Production),
            Ok(())
        );
        assert_eq!(validate_environment_reclassification(Alpha, Beta), Ok(()));
        assert_eq!(validate_environment_reclassification(Custom, Beta), Ok(()));
        assert_eq!(validate_environment_reclassification(Beta, Alpha), Ok(()));
    }

    #[test]
    fn deployment_state_machine_rejects_invalid_transitions_and_concurrency() {
        use DeploymentStatus::{
            Building, Cancelled, Deploying, Failed, Queued, RolledBack, Succeeded,
        };
        for (from, to) in [
            (Queued, Building),
            (Queued, Deploying),
            (Queued, Failed),
            (Queued, Cancelled),
            (Building, Deploying),
            (Building, Failed),
            (Building, Cancelled),
            (Deploying, Succeeded),
            (Deploying, Failed),
            (Deploying, Cancelled),
            (Succeeded, RolledBack),
        ] {
            assert_eq!(
                validate_deployment_transition(from, to),
                Ok(()),
                "{from:?}->{to:?}"
            );
        }
        for (from, to) in [
            (Queued, Succeeded),
            (Building, Succeeded),
            (Deploying, RolledBack),
            (Succeeded, Deploying),
            (Failed, Succeeded),
            (Cancelled, Succeeded),
            (RolledBack, Succeeded),
            (Succeeded, Succeeded),
        ] {
            assert_eq!(
                validate_deployment_transition(from, to),
                Err(EnvironmentRuleError::InvalidTransition { from, to }),
                "{from:?}->{to:?}"
            );
        }
        assert!(Queued.is_active());
        assert!(Building.is_active());
        assert!(Deploying.is_active());
        assert!(!Succeeded.is_active());
        assert!(Failed.is_terminal());
    }

    #[test]
    fn alpha_auto_deploy_requires_reviewed_default_commit_and_confirmed_sync() {
        let base = AlphaAutoDeployInput {
            kind: EnvironmentKind::Alpha,
            policy: DeployPolicy::Auto,
            status: EnvironmentStatus::Active,
            source_type: DeploymentSourceType::Commit,
            reviewed: true,
            on_default_branch: true,
            checkout_sync_confirmed: true,
            commit_sha: SHA_A,
            current_commit: None,
            active_deployment: false,
        };
        assert_eq!(
            evaluate_alpha_auto_deploy(&base),
            Ok(AutoDeployDecision::Trigger)
        );
        assert_eq!(
            evaluate_alpha_auto_deploy(&AlphaAutoDeployInput {
                reviewed: false,
                ..base
            }),
            Err(EnvironmentRuleError::AlphaRequiresReviewedDefaultCommit)
        );
        assert_eq!(
            evaluate_alpha_auto_deploy(&AlphaAutoDeployInput {
                on_default_branch: false,
                ..base
            }),
            Err(EnvironmentRuleError::AlphaRequiresReviewedDefaultCommit)
        );
        assert_eq!(
            evaluate_alpha_auto_deploy(&AlphaAutoDeployInput {
                checkout_sync_confirmed: false,
                ..base
            }),
            Err(EnvironmentRuleError::AlphaRequiresConfirmedSync)
        );
        assert_eq!(
            evaluate_alpha_auto_deploy(&AlphaAutoDeployInput {
                source_type: DeploymentSourceType::Branch,
                ..base
            }),
            Err(EnvironmentRuleError::AlphaRequiresReviewedDefaultCommit)
        );
        assert_eq!(
            evaluate_alpha_auto_deploy(&AlphaAutoDeployInput {
                current_commit: Some(SHA_A),
                ..base
            }),
            Ok(AutoDeployDecision::Duplicate)
        );
        assert_eq!(
            evaluate_alpha_auto_deploy(&AlphaAutoDeployInput {
                current_commit: Some(SHA_B),
                ..base
            }),
            Ok(AutoDeployDecision::Trigger)
        );
        assert_eq!(
            evaluate_alpha_auto_deploy(&AlphaAutoDeployInput {
                active_deployment: true,
                ..base
            }),
            Err(EnvironmentRuleError::ConcurrentDeploymentActive)
        );
        assert_eq!(
            evaluate_alpha_auto_deploy(&AlphaAutoDeployInput {
                policy: DeployPolicy::Manual,
                ..base
            }),
            Err(EnvironmentRuleError::AutoPolicyDisabled)
        );
        assert_eq!(
            evaluate_alpha_auto_deploy(&AlphaAutoDeployInput {
                status: EnvironmentStatus::Disabled,
                ..base
            }),
            Err(EnvironmentRuleError::EnvironmentDisabled)
        );
        assert_eq!(
            evaluate_alpha_auto_deploy(&AlphaAutoDeployInput {
                kind: EnvironmentKind::Production,
                ..base
            }),
            Err(EnvironmentRuleError::AutoOnlyForAlpha)
        );
        // Production can never be auto-deployed even if every alpha flag is true.
        let production = AlphaAutoDeployInput {
            kind: EnvironmentKind::Production,
            policy: DeployPolicy::Auto,
            ..base
        };
        assert!(evaluate_alpha_auto_deploy(&production).is_err());
    }

    #[test]
    fn deployment_idempotency_is_stable_and_scoped_to_environment_and_exact_commit() {
        let first = deployment_idempotency_key("env-1", DeploymentSourceType::Commit, SHA_A, None);
        let second = deployment_idempotency_key(
            "env-1",
            DeploymentSourceType::Commit,
            &SHA_A.to_ascii_uppercase(),
            None,
        );
        assert_eq!(first, second);
        assert!(first.starts_with("dep:v1:"));
        assert_ne!(
            first,
            deployment_idempotency_key("env-2", DeploymentSourceType::Commit, SHA_A, None)
        );
        assert_ne!(
            first,
            deployment_idempotency_key("env-1", DeploymentSourceType::Tag, SHA_A, Some("v1"))
        );
        assert_ne!(
            first,
            deployment_idempotency_key("env-1", DeploymentSourceType::Commit, SHA_B, None)
        );
    }

    #[test]
    fn candidate_promotion_idempotency_key_is_fixed_length_for_every_accepted_tag() {
        let env = "env-1";
        let candidate = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e88";
        let short = candidate_promotion_idempotency_key(env, candidate, Some("v1"));
        let max_tag = "t".repeat(256);
        let longest = candidate_promotion_idempotency_key(env, candidate, Some(&max_tag));
        assert!(short.starts_with("cand:v1:"));
        assert_eq!(short.len(), longest.len());
        // Base key plus `:fresh:<uuid>` must stay within the 300-char persisted key bound.
        assert!(longest.len() + ":fresh:".len() + 36 <= 300);
        assert_ne!(
            short,
            candidate_promotion_idempotency_key(env, candidate, Some("v2"))
        );
        assert_ne!(
            short,
            candidate_promotion_idempotency_key(
                env,
                "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e89",
                Some("v1")
            )
        );
        assert_ne!(
            short,
            candidate_promotion_idempotency_key("env-2", candidate, Some("v1"))
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn beta_candidate_manifest_requires_done_tasks_commits_tests_and_no_conflicts() {
        let valid = BetaCandidateInput {
            name: "Beta 2026-12".to_owned(),
            tasks: vec![
                CandidateTaskInput {
                    task_id: "task-b".to_owned(),
                    status_is_done: true,
                    merge_commit: Some(SHA_B.to_owned()),
                    verified: true,
                    review_approved: true,
                    has_conflict: false,
                },
                CandidateTaskInput {
                    task_id: "task-a".to_owned(),
                    status_is_done: true,
                    merge_commit: Some(SHA_A.to_owned()),
                    verified: true,
                    review_approved: true,
                    has_conflict: false,
                },
            ],
            tests_passed: true,
            test_summary: "cargo test: 120 passed".to_owned(),
            conflicts: vec![],
        };
        let manifest = validate_beta_candidate(&valid).expect("valid manifest");
        assert_eq!(manifest.tasks.len(), 2);
        assert_eq!(manifest.tasks[0].task_id, "task-a");
        assert_eq!(manifest.tasks[1].task_id, "task-b");
        assert_eq!(manifest.digest.len(), 64);
        // Deterministic regardless of input order.
        let mut reordered = valid.clone();
        reordered.tasks.reverse();
        assert_eq!(
            validate_beta_candidate(&reordered).expect("valid").digest,
            manifest.digest
        );

        let mut not_done = valid.clone();
        not_done.tasks[0].status_is_done = false;
        assert_eq!(
            validate_beta_candidate(&not_done),
            Err(EnvironmentRuleError::CandidateTaskNotDone)
        );
        let mut missing_commit = valid.clone();
        missing_commit.tasks[0].merge_commit = None;
        assert_eq!(
            validate_beta_candidate(&missing_commit),
            Err(EnvironmentRuleError::CandidateMissingMergeCommit)
        );
        let mut short_commit = valid.clone();
        short_commit.tasks[0].merge_commit = Some("abc123".to_owned());
        assert_eq!(
            validate_beta_candidate(&short_commit),
            Err(EnvironmentRuleError::CandidateMissingMergeCommit)
        );
        let mut duplicate = valid.clone();
        duplicate.tasks.push(CandidateTaskInput {
            task_id: "task-a".to_owned(),
            status_is_done: true,
            merge_commit: Some(SHA_B.to_owned()),
            verified: true,
            review_approved: true,
            has_conflict: false,
        });
        assert_eq!(
            validate_beta_candidate(&duplicate),
            Err(EnvironmentRuleError::CandidateDuplicateTask)
        );
        let mut duplicate_commit = valid.clone();
        duplicate_commit.tasks[0].merge_commit = Some(SHA_C.to_owned());
        duplicate_commit.tasks[1].merge_commit = Some(SHA_C.to_owned());
        assert_eq!(
            validate_beta_candidate(&duplicate_commit),
            Err(EnvironmentRuleError::CandidateDuplicateMergeCommit)
        );
        let mut unverified = valid.clone();
        unverified.tasks[0].verified = false;
        assert_eq!(
            validate_beta_candidate(&unverified),
            Err(EnvironmentRuleError::CandidateTaskUnverified)
        );
        let mut unreviewed = valid.clone();
        unreviewed.tasks[0].review_approved = false;
        assert_eq!(
            validate_beta_candidate(&unreviewed),
            Err(EnvironmentRuleError::CandidateReviewNotApproved)
        );
        let mut failed_tests = valid.clone();
        failed_tests.tests_passed = false;
        assert_eq!(
            validate_beta_candidate(&failed_tests),
            Err(EnvironmentRuleError::CandidateTestsRequired)
        );
        let mut no_summary = valid.clone();
        no_summary.test_summary = "  ".to_owned();
        assert_eq!(
            validate_beta_candidate(&no_summary),
            Err(EnvironmentRuleError::CandidateTestsRequired)
        );
        let mut conflict = valid.clone();
        conflict.conflicts.push("task-a vs task-b".to_owned());
        assert_eq!(
            validate_beta_candidate(&conflict),
            Err(EnvironmentRuleError::CandidateConflict)
        );
        let mut task_conflict = valid.clone();
        task_conflict.tasks[0].has_conflict = true;
        assert_eq!(
            validate_beta_candidate(&task_conflict),
            Err(EnvironmentRuleError::CandidateConflict)
        );
        let empty = BetaCandidateInput {
            tasks: vec![],
            ..valid
        };
        assert_eq!(
            validate_beta_candidate(&empty),
            Err(EnvironmentRuleError::CandidateEmpty)
        );
        assert_eq!(ensure_candidate_mutable(CandidateStatus::Draft), Ok(()));
        assert_eq!(
            ensure_candidate_mutable(CandidateStatus::Frozen),
            Err(EnvironmentRuleError::CandidateImmutable)
        );
        assert_eq!(
            ensure_candidate_mutable(CandidateStatus::Promoted),
            Err(EnvironmentRuleError::CandidateImmutable)
        );
    }

    #[test]
    fn beta_candidate_selection_must_be_contiguous_in_merge_history() {
        let history = vec![
            "task-a".to_owned(),
            "task-b".to_owned(),
            "task-c".to_owned(),
        ];
        assert_eq!(
            validate_candidate_selection_contiguous(&["task-a".to_owned()], &history),
            Ok(())
        );
        assert_eq!(
            validate_candidate_selection_contiguous(
                &["task-a".to_owned(), "task-b".to_owned()],
                &history,
            ),
            Ok(())
        );
        assert_eq!(
            validate_candidate_selection_contiguous(
                &[
                    "task-c".to_owned(),
                    "task-a".to_owned(),
                    "task-b".to_owned(),
                ],
                &history,
            ),
            Ok(())
        );
        // Selecting only a later task would silently include unselected merged predecessors.
        assert_eq!(
            validate_candidate_selection_contiguous(&["task-b".to_owned()], &history),
            Err(EnvironmentRuleError::CandidateSelectionGap)
        );
        assert_eq!(
            validate_candidate_selection_contiguous(
                &["task-b".to_owned(), "task-c".to_owned()],
                &history,
            ),
            Err(EnvironmentRuleError::CandidateSelectionGap)
        );
        assert_eq!(
            validate_candidate_selection_contiguous(&["task-c".to_owned()], &history),
            Err(EnvironmentRuleError::CandidateSelectionGap)
        );
        assert_eq!(
            validate_candidate_selection_contiguous(
                &["task-a".to_owned(), "task-c".to_owned()],
                &history,
            ),
            Err(EnvironmentRuleError::CandidateSelectionGap)
        );
        assert_eq!(
            validate_candidate_selection_contiguous(
                &["task-a".to_owned(), "task-missing".to_owned()],
                &history,
            ),
            Err(EnvironmentRuleError::CandidateSelectionGap)
        );
    }

    #[test]
    fn beta_candidate_supports_more_than_one_thousand_merged_tasks() {
        let tasks = (0..1001)
            .map(|index| CandidateTaskInput {
                task_id: format!("task-{index:04}"),
                status_is_done: true,
                merge_commit: Some(format!("{index:040x}")),
                verified: true,
                review_approved: true,
                has_conflict: false,
            })
            .collect::<Vec<_>>();
        let manifest = validate_beta_candidate(&BetaCandidateInput {
            name: "Large beta".to_owned(),
            tasks,
            tests_passed: true,
            test_summary: "cargo test: large candidate".to_owned(),
            conflicts: Vec::new(),
        })
        .expect("more than 1000 merged tasks must remain promotable");
        assert_eq!(manifest.tasks.len(), 1001);
    }

    #[test]
    fn beta_candidate_has_no_lifetime_history_cap() {
        let tasks = (0..5001)
            .map(|index| CandidateTaskInput {
                task_id: format!("task-{index:05}"),
                status_is_done: true,
                merge_commit: Some(format!("{index:040x}")),
                verified: true,
                review_approved: true,
                has_conflict: false,
            })
            .collect::<Vec<_>>();
        let manifest = validate_beta_candidate(&BetaCandidateInput {
            name: "Unbounded history beta".to_owned(),
            tasks,
            tests_passed: true,
            test_summary: "cargo test: unbounded candidate".to_owned(),
            conflicts: Vec::new(),
        })
        .expect("candidate validation must not impose a lifetime merge-history ceiling");
        assert_eq!(manifest.tasks.len(), 5001);
    }

    #[test]
    fn beta_candidate_selection_rejects_unselected_predecessor_after_candidate_head_shifts() {
        let history = vec![
            "task-a".to_owned(),
            "task-b".to_owned(),
            "task-c".to_owned(),
        ];
        // Prefix selections remain valid while newer merged tasks appear after the head.
        assert_eq!(
            validate_candidate_selection_contiguous(
                &["task-a".to_owned(), "task-b".to_owned()],
                &history,
            ),
            Ok(())
        );
        // A selection that starts at the predecessor-less head stays valid.
        assert_eq!(
            validate_candidate_selection_contiguous(&["task-a".to_owned()], &history),
            Ok(())
        );
        assert_eq!(
            validate_candidate_selection_contiguous(&["task-b".to_owned()], &history),
            Err(EnvironmentRuleError::CandidateSelectionGap)
        );
    }

    #[test]
    fn production_requires_human_authorized_approval_reason_and_latest_stable_beta() {
        let base = ProductionDeployInput {
            kind: EnvironmentKind::Production,
            policy: DeployPolicy::Approval,
            protected: true,
            status: EnvironmentStatus::Active,
            approver_is_human: true,
            approver_authorized: true,
            reason: "Release 1.4.0 verified on beta",
            target_beta_status: DeploymentStatus::Succeeded,
            target_is_latest_stable_beta: true,
            target_commit_sha: SHA_A,
            active_deployment: false,
        };
        assert_eq!(evaluate_production_deploy(&base), Ok(()));
        assert_eq!(
            evaluate_production_deploy(&ProductionDeployInput {
                approver_is_human: false,
                ..base
            }),
            Err(EnvironmentRuleError::ProductionApproverNotAuthorized)
        );
        assert_eq!(
            evaluate_production_deploy(&ProductionDeployInput {
                approver_authorized: false,
                ..base
            }),
            Err(EnvironmentRuleError::ProductionApproverNotAuthorized)
        );
        assert_eq!(
            evaluate_production_deploy(&ProductionDeployInput {
                reason: "  ",
                ..base
            }),
            Err(EnvironmentRuleError::ProductionReasonRequired)
        );
        assert_eq!(
            evaluate_production_deploy(&ProductionDeployInput {
                target_beta_status: DeploymentStatus::Deploying,
                ..base
            }),
            Err(EnvironmentRuleError::ProductionTargetNotStableBeta)
        );
        assert_eq!(
            evaluate_production_deploy(&ProductionDeployInput {
                target_is_latest_stable_beta: false,
                ..base
            }),
            Err(EnvironmentRuleError::ProductionTargetNotStableBeta)
        );
        assert_eq!(
            evaluate_production_deploy(&ProductionDeployInput {
                target_commit_sha: "not-a-sha",
                ..base
            }),
            Err(EnvironmentRuleError::InvalidCommitSha)
        );
        assert_eq!(
            evaluate_production_deploy(&ProductionDeployInput {
                active_deployment: true,
                ..base
            }),
            Err(EnvironmentRuleError::ConcurrentDeploymentActive)
        );
        assert_eq!(
            evaluate_production_deploy(&ProductionDeployInput {
                policy: DeployPolicy::Manual,
                ..base
            }),
            Err(EnvironmentRuleError::ProductionRequiresApproval)
        );
        assert_eq!(
            evaluate_production_deploy(&ProductionDeployInput {
                policy: DeployPolicy::Auto,
                ..base
            }),
            Err(EnvironmentRuleError::ProductionAutoForbidden)
        );
        assert_eq!(
            evaluate_production_deploy(&ProductionDeployInput {
                protected: false,
                ..base
            }),
            Err(EnvironmentRuleError::ProductionRequiresProtected)
        );
        assert_eq!(
            evaluate_production_deploy(&ProductionDeployInput {
                kind: EnvironmentKind::Beta,
                ..base
            }),
            Err(EnvironmentRuleError::ProductionTargetNotStableBeta)
        );
    }

    #[test]
    fn production_approval_threshold_requires_distinct_approvals() {
        assert_eq!(
            evaluate_production_approval_threshold(1, 0, false),
            Ok(ProductionApprovalProgress::AwaitingApproval {
                collected: 0,
                required: 1,
            })
        );
        assert_eq!(
            evaluate_production_approval_threshold(1, 1, false),
            Ok(ProductionApprovalProgress::ThresholdReached)
        );
        assert_eq!(
            evaluate_production_approval_threshold(2, 1, false),
            Ok(ProductionApprovalProgress::AwaitingApproval {
                collected: 1,
                required: 2,
            })
        );
        assert_eq!(
            evaluate_production_approval_threshold(2, 2, false),
            Ok(ProductionApprovalProgress::ThresholdReached)
        );
        assert_eq!(
            evaluate_production_approval_threshold(2, 2, true),
            Err(EnvironmentRuleError::ProductionApprovalAlreadyRecorded)
        );
        assert_eq!(
            evaluate_production_approval_threshold(0, 0, false),
            Err(EnvironmentRuleError::ProductionApprovalThresholdInvalid)
        );
        assert_eq!(
            evaluate_production_approval_threshold(MAX_REQUIRED_APPROVALS + 1, 1, false),
            Err(EnvironmentRuleError::ProductionApprovalThresholdInvalid)
        );
    }

    #[test]
    fn rollback_validates_previous_succeeded_deployment_and_marks_current() {
        assert_eq!(
            validate_rollback(
                "env-1",
                Some("dep-current"),
                "dep-previous",
                "env-1",
                DeploymentStatus::Succeeded,
                false
            ),
            Ok(())
        );
        assert_eq!(
            validate_rollback(
                "env-1",
                Some("dep-current"),
                "dep-previous",
                "env-2",
                DeploymentStatus::Succeeded,
                false
            ),
            Err(EnvironmentRuleError::RollbackTargetMismatch)
        );
        assert_eq!(
            validate_rollback(
                "env-1",
                Some("dep-current"),
                "dep-previous",
                "env-1",
                DeploymentStatus::Failed,
                false
            ),
            Err(EnvironmentRuleError::RollbackTargetNotSucceeded)
        );
        assert_eq!(
            validate_rollback(
                "env-1",
                Some("dep-previous"),
                "dep-previous",
                "env-1",
                DeploymentStatus::Succeeded,
                false
            ),
            Err(EnvironmentRuleError::RollbackTargetSameDeployment)
        );
        assert_eq!(
            validate_rollback(
                "env-1",
                Some("dep-current"),
                "dep-previous",
                "env-1",
                DeploymentStatus::Succeeded,
                true
            ),
            Err(EnvironmentRuleError::ConcurrentDeploymentActive)
        );
        assert_eq!(
            rollback_marks_current(Some(DeploymentStatus::Succeeded)),
            Ok(Some(DeploymentStatus::RolledBack))
        );
        assert_eq!(
            rollback_marks_current(Some(DeploymentStatus::Failed)),
            Ok(None)
        );
        assert_eq!(
            rollback_marks_current(Some(DeploymentStatus::Deploying)),
            Err(EnvironmentRuleError::ConcurrentDeploymentActive)
        );
        assert_eq!(
            validate_deployment_transition(
                DeploymentStatus::Succeeded,
                DeploymentStatus::RolledBack
            ),
            Ok(())
        );
    }

    #[test]
    fn optimistic_revision_and_ref_url_validation() {
        assert_eq!(check_environment_revision(3, Some(3)), Ok(()));
        assert_eq!(check_environment_revision(3, None), Ok(()));
        assert_eq!(
            check_environment_revision(3, Some(2)),
            Err(EnvironmentRuleError::RevisionConflict)
        );
        assert!(validate_environment_slug("alpha").is_ok());
        assert!(validate_environment_slug("beta-2").is_ok());
        assert!(validate_environment_slug("").is_err());
        assert!(validate_environment_slug("-bad").is_err());
        assert!(validate_environment_slug("Bad").is_err());
        assert!(validate_environment_slug("a--b").is_err());
        assert!(validate_environment_url("https://alpha.example.invalid").is_ok());
        assert!(validate_environment_url("http://localhost:8080/app").is_ok());
        assert!(validate_environment_url("https://user:pass@alpha.invalid").is_err());
        assert!(validate_environment_url("ftp://alpha.invalid").is_err());
        assert!(validate_environment_url("not-a-url").is_err());
        assert!(validate_deploy_ref(DeploymentSourceType::Branch, "dev").is_ok());
        assert_eq!(
            validate_deploy_ref(DeploymentSourceType::Branch, "main"),
            Err(EnvironmentRuleError::ProtectedBranch)
        );
        assert_eq!(
            validate_deploy_ref(DeploymentSourceType::Branch, "refs/heads/master"),
            Err(EnvironmentRuleError::ProtectedBranch)
        );
        assert!(validate_deploy_ref(DeploymentSourceType::Tag, "main").is_ok());
        assert!(validate_deploy_ref(DeploymentSourceType::Tag, "v1.2.3").is_ok());
        assert!(validate_deploy_ref(DeploymentSourceType::Branch, "-bad").is_err());
        assert!(validate_deploy_ref(DeploymentSourceType::Branch, "a..b").is_err());
    }

    #[test]
    fn provider_config_rejects_secret_material_but_allows_secret_references() {
        assert!(
            validate_provider_config(&json!({
                "provider": "gitea_actions",
                "workflow": ".gitea/workflows/deploy.yml",
                "ref": "dev",
                "image_repository": "registry.invalid/atrium/app",
                "secret_ref": "secret://atrium/gitea-token",
            }))
            .is_ok()
        );
        for bad in [
            json!({"provider": "gitea_actions", "token": "anything"}),
            json!({"provider": "gitea_actions", "api_key": "anything"}),
            json!({"provider": "webhook", "secret": "raw"}),
            json!({"provider": "webhook", "password": "raw"}),
            json!({"provider": "webhook", "Authorization": "Bearer abc"}),
            json!({"provider": "webhook", "Authorization": "opaque"}),
            json!({"provider": "webhook", "headers": {"X-Custom": "abc"}}),
            json!({"provider": "gitea_actions", "secret_ref": "ghp_rawtoken123"}),
            json!({"provider": "gitea_actions", "secret_ref": "secret://bad value"}),
            json!({"provider": "webhook", "url": "https://x.invalid/?token=abc"}),
            json!({"provider": "webhook", "url": "https://user:pass@x.invalid/hook"}),
            json!({"provider": "webhook", "url": "https://x.invalid/hook#fragment"}),
            json!({"provider": "webhook", "note": "Bearer xyz"}),
            json!({"provider": "webhook", "note": "ghp_abcdef123456"}),
            json!({"provider": "webhook", "note": "https://x.invalid/?api_key=abc"}),
        ] {
            assert_eq!(
                validate_provider_config(&bad),
                Err(EnvironmentRuleError::SecretMaterialForbidden),
                "{bad}"
            );
        }
        assert!(
            validate_provider_config(&json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "secret_ref": "env://ATRIUM_SECRET_WEBHOOK_HMAC"
            }))
            .is_ok()
        );
        assert!(!looks_like_raw_secret("secret://atrium/gitea-token"));
        assert!(!looks_like_raw_secret(
            "https://ci.example.invalid/status?run=1"
        ));
        assert!(looks_like_raw_secret(
            "https://ci.example.invalid/status?token=abc"
        ));
        assert!(looks_like_raw_secret(
            "https://ci.example.invalid/status?AWSAccessKeyId=abc"
        ));
        assert!(looks_like_raw_secret(
            "https://user:pass@ci.example.invalid/hooks"
        ));
        assert!(looks_like_raw_secret("AKIAIOSFODNN7EXAMPLE"));
        assert!(looks_like_raw_secret("eyJhbGciOiJIUzI1NiJ9.payload"));
        assert!(!is_secret_like_key("secret_ref"));
        assert!(is_secret_like_key("db_password"));
        assert!(is_allowed_secret_reference("env://GITEA_ACTIONS_TOKEN"));
        assert!(!is_allowed_secret_reference("raw-token"));
        assert!(looks_like_raw_secret("Bearer abc"));
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn selective_beta_candidate_allows_independent_later_task_but_rejects_missing_prerequisites() {
        let root = "0".repeat(40);
        let history = vec![
            CandidateHistoryEntry {
                task_id: "task-a".to_owned(),
                merge_commit: SHA_A.to_owned(),
                base_commit: Some(root.clone()),
                head_commit: Some("1".repeat(40)),
            },
            CandidateHistoryEntry {
                task_id: "task-b".to_owned(),
                merge_commit: SHA_B.to_owned(),
                // Independent branch based on the same proven project baseline as A.
                base_commit: Some(root.clone()),
                head_commit: Some("3".repeat(40)),
            },
            CandidateHistoryEntry {
                task_id: "task-c".to_owned(),
                merge_commit: SHA_C.to_owned(),
                // Depends on B's merged commit.
                base_commit: Some(SHA_B.to_owned()),
                head_commit: Some("4".repeat(40)),
            },
        ];
        // Independent later task B can be selected without selecting earlier merged task A, and
        // composes on the proven persisted baseline rather than its own unvalidated base.
        assert_eq!(
            validate_candidate_selection_dependencies(&["task-b".to_owned()], &history),
            Ok(())
        );
        assert_eq!(
            resolve_candidate_composition_baseline(&["task-b".to_owned()], &history),
            Ok(root.clone())
        );
        assert_eq!(
            resolve_candidate_composition_baseline(
                &["task-a".to_owned(), "task-b".to_owned()],
                &history,
            ),
            Ok(root.clone())
        );
        // B + C is valid because C's prerequisite B is included.
        assert_eq!(
            validate_candidate_selection_dependencies(
                &["task-b".to_owned(), "task-c".to_owned()],
                &history,
            ),
            Ok(())
        );
        // Selecting C alone omits its required predecessor B.
        assert_eq!(
            validate_candidate_selection_dependencies(&["task-c".to_owned()], &history),
            Err(EnvironmentRuleError::CandidateSelectionGap)
        );
        // Selecting A + C still omits C's direct prerequisite B.
        assert_eq!(
            validate_candidate_selection_dependencies(
                &["task-a".to_owned(), "task-c".to_owned()],
                &history,
            ),
            Err(EnvironmentRuleError::CandidateSelectionGap)
        );
        // A task branch based on an unlinked commit is not a proven baseline and fails closed.
        let unproven_base = vec![
            CandidateHistoryEntry {
                task_id: "task-a".to_owned(),
                merge_commit: SHA_A.to_owned(),
                base_commit: Some(root),
                head_commit: Some("1".repeat(40)),
            },
            CandidateHistoryEntry {
                task_id: "task-b".to_owned(),
                merge_commit: SHA_B.to_owned(),
                base_commit: Some("2".repeat(40)),
                head_commit: Some("3".repeat(40)),
            },
        ];
        assert_eq!(
            validate_candidate_selection_dependencies(&["task-b".to_owned()], &unproven_base),
            Err(EnvironmentRuleError::CandidateBaselineUnverified)
        );
        assert_eq!(
            validate_candidate_selection_dependencies(
                &["task-a".to_owned(), "task-b".to_owned()],
                &unproven_base,
            ),
            Err(EnvironmentRuleError::CandidateBaselineUnverified)
        );
        // Unknown/legacy base fails closed: selecting B alone with no base requires A.
        let legacy = vec![
            CandidateHistoryEntry {
                task_id: "task-a".to_owned(),
                merge_commit: SHA_A.to_owned(),
                base_commit: None,
                head_commit: None,
            },
            CandidateHistoryEntry {
                task_id: "task-b".to_owned(),
                merge_commit: SHA_B.to_owned(),
                base_commit: None,
                head_commit: None,
            },
        ];
        assert_eq!(
            validate_candidate_selection_dependencies(&["task-b".to_owned()], &legacy),
            Err(EnvironmentRuleError::CandidateSelectionGap)
        );
        assert_eq!(
            validate_candidate_selection_dependencies(
                &["task-a".to_owned(), "task-b".to_owned()],
                &legacy,
            ),
            Ok(())
        );
        // Unknown selected task is rejected as a gap/conflict.
        assert_eq!(
            validate_candidate_selection_dependencies(&["task-missing".to_owned()], &history),
            Err(EnvironmentRuleError::CandidateSelectionGap)
        );
    }

    #[test]
    fn verified_commit_ancestry_tracks_persisted_merge_edges() {
        let root = "0".repeat(40);
        let head_a = "1".repeat(40);
        let head_b = "2".repeat(40);
        let head_c = "3".repeat(40);
        let history = vec![
            CandidateHistoryEntry {
                task_id: "task-a".to_owned(),
                merge_commit: SHA_A.to_owned(),
                base_commit: Some(root.clone()),
                head_commit: Some(head_a.clone()),
            },
            CandidateHistoryEntry {
                task_id: "task-b".to_owned(),
                merge_commit: SHA_B.to_owned(),
                base_commit: Some(SHA_A.to_owned()),
                head_commit: Some(head_b),
            },
            CandidateHistoryEntry {
                task_id: "task-c".to_owned(),
                merge_commit: SHA_C.to_owned(),
                base_commit: Some(root.clone()),
                head_commit: Some(head_c),
            },
        ];
        // B's persisted base is A's merge commit, so A's task change is verified as included in B.
        assert!(commit_is_verified_ancestor(SHA_A, SHA_B, &history));
        assert!(commit_is_verified_ancestor(&head_a, SHA_B, &history));
        assert!(commit_is_verified_ancestor(&root, SHA_B, &history));
        // C is independent of A despite being merged later.
        assert!(!commit_is_verified_ancestor(SHA_A, SHA_C, &history));
        assert!(!commit_is_verified_ancestor(SHA_B, SHA_C, &history));
        let ancestors_b = verified_commit_ancestors(SHA_B, &history);
        assert!(ancestors_b.contains(SHA_B));
        assert!(ancestors_b.contains(SHA_A));
        assert!(ancestors_b.contains(&head_a));
        assert!(ancestors_b.contains(&root));
        assert!(!ancestors_b.contains(SHA_C));
        // Unknown commits carry no fabricated ancestry facts.
        assert_eq!(
            verified_commit_ancestors(&"f".repeat(40), &history).len(),
            1
        );
        assert!(!commit_is_verified_ancestor(
            SHA_A,
            &"f".repeat(40),
            &history
        ));
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn candidate_composition_report_requires_exact_identity_tests_and_sources() {
        let digest = "d".repeat(64);
        let request = CandidateCompositionRequest {
            project_id: "project-1".to_owned(),
            environment_id: "env-1".to_owned(),
            name: "Beta candidate".to_owned(),
            base_commit: "0".repeat(40),
            tasks: vec![
                CandidateCompositionTask {
                    task_id: "task-a".to_owned(),
                    base_commit: "0".repeat(40),
                    head_commit: "1".repeat(40),
                    merge_commit: SHA_A.to_owned(),
                },
                CandidateCompositionTask {
                    task_id: "task-b".to_owned(),
                    base_commit: "0".repeat(40),
                    head_commit: "2".repeat(40),
                    merge_commit: SHA_B.to_owned(),
                },
            ],
        };
        let request_digest = candidate_composition_request_digest(&request);
        assert_eq!(request_digest.len(), 64);
        assert_ne!(
            request_digest,
            candidate_composition_request_digest(&CandidateCompositionRequest {
                name: "Other".to_owned(),
                ..request.clone()
            })
        );
        let ok_report = CandidateCompositionReport {
            status: CandidateCompositionStatus::Succeeded,
            composed_commit_sha: Some("c".repeat(40)),
            tree_sha: Some("e".repeat(40)),
            artifact_digest: Some(format!("sha256:{digest}")),
            source_commits: vec!["2".repeat(40), "1".repeat(40)],
            base_commit: Some("0".repeat(40)),
            verified_ancestors: vec!["0".repeat(40), "1".repeat(40), "2".repeat(40)],
            test_summary: Some("cargo test: composed tree passed".to_owned()),
            conflicts: Vec::new(),
            error: None,
        };
        let validated =
            validate_candidate_composition_report(&request, &ok_report).expect("valid report");
        assert_eq!(validated.composed_commit_sha, "c".repeat(40));
        assert_eq!(validated.tree_sha, "e".repeat(40));
        assert_eq!(validated.artifact_digest, format!("sha256:{digest}"));
        assert_eq!(validated.base_commit, "0".repeat(40));
        assert_eq!(
            validated.source_commits,
            vec!["1".repeat(40), "2".repeat(40)]
        );
        let mut wrong_base = ok_report.clone();
        wrong_base.base_commit = Some("9".repeat(40));
        assert_eq!(
            validate_candidate_composition_report(&request, &wrong_base),
            Err(EnvironmentRuleError::CandidateBaselineUnverified)
        );
        let mut missing_base = ok_report.clone();
        missing_base.base_commit = None;
        assert_eq!(
            validate_candidate_composition_report(&request, &missing_base),
            Err(EnvironmentRuleError::CandidateBaselineUnverified)
        );
        let mut missing_ancestor = ok_report.clone();
        missing_ancestor.verified_ancestors = vec!["0".repeat(40), "1".repeat(40)];
        assert_eq!(
            validate_candidate_composition_report(&request, &missing_ancestor),
            Err(EnvironmentRuleError::CandidateAncestryUnverified)
        );

        let mut conflict = ok_report.clone();
        conflict.status = CandidateCompositionStatus::Conflict;
        conflict.conflicts = vec!["src/lib.rs".to_owned()];
        assert_eq!(
            validate_candidate_composition_report(&request, &conflict),
            Err(EnvironmentRuleError::CandidateConflict)
        );
        let mut tests_failed = ok_report.clone();
        tests_failed.status = CandidateCompositionStatus::TestsFailed;
        assert_eq!(
            validate_candidate_composition_report(&request, &tests_failed),
            Err(EnvironmentRuleError::CandidateTestsRequired)
        );
        let mut missing_identity = ok_report.clone();
        missing_identity.artifact_digest = None;
        assert_eq!(
            validate_candidate_composition_report(&request, &missing_identity),
            Err(EnvironmentRuleError::CandidateCompositionInvalid)
        );
        let mut wrong_sources = ok_report.clone();
        wrong_sources.source_commits = vec!["1".repeat(40), SHA_A.to_owned()];
        assert_eq!(
            validate_candidate_composition_report(&request, &wrong_sources),
            Err(EnvironmentRuleError::CandidateCompositionMismatch)
        );
        let mut extra_source = ok_report.clone();
        extra_source.source_commits.push("9".repeat(40));
        assert_eq!(
            validate_candidate_composition_report(&request, &extra_source),
            Err(EnvironmentRuleError::CandidateCompositionMismatch)
        );
        let mut blank_summary = ok_report.clone();
        blank_summary.test_summary = Some("  ".to_owned());
        assert_eq!(
            validate_candidate_composition_report(&request, &blank_summary),
            Err(EnvironmentRuleError::CandidateTestsRequired)
        );
        let duplicate_head_request = CandidateCompositionRequest {
            tasks: vec![
                request.tasks[0].clone(),
                CandidateCompositionTask {
                    task_id: "task-b".to_owned(),
                    base_commit: "0".repeat(40),
                    head_commit: "1".repeat(40),
                    merge_commit: SHA_B.to_owned(),
                },
            ],
            ..request
        };
        assert_eq!(
            validate_candidate_composition_report(&duplicate_head_request, &ok_report),
            Err(EnvironmentRuleError::CandidateCompositionMissingEvidence)
        );
    }
}
