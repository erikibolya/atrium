//! Deterministic merge/failure policy helpers shared by the run completion hook and the human
//! review service.
//!
//! All lifecycle, failure and review decisions delegate to `atrium-core`: task/run state
//! machines, `RunFailureClassifier`, `ReviewFeedbackPolicy` and `AttemptBudget`. This module only
//! holds the P2-06 project policy snapshot rules (which task kinds/policies may auto-merge) and
//! typed error-code mapping to the shared [`FailureReason`] enum.

use atrium_contracts::worker::{CommandError, is_protected_branch};
use atrium_core::{FailureReason, MergePolicy, ReviewFeedbackLimits, TaskKind, TaskStateMachine};
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use crate::queue::QueueError;

/// Configured bounds for the deterministic review-feedback gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReviewPolicyConfig {
    /// Limits passed to `atrium_core::ReviewFeedbackPolicy::evaluate`.
    pub feedback_limits: ReviewFeedbackLimits,
}

impl Default for ReviewPolicyConfig {
    fn default() -> Self {
        Self {
            feedback_limits: ReviewFeedbackLimits::DEFAULT,
        }
    }
}

/// Project fields consulted by the P2-06 run/review policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectReviewSettings {
    pub status: String,
    pub default_branch: String,
    pub verify_command: Option<String>,
    pub review_policy: MergePolicy,
    pub protected_integration: bool,
}

/// Loads the project review settings inside an existing transaction.
///
/// # Errors
///
/// Returns [`QueueError::NotFound`] for an unknown project, [`QueueError::CorruptRow`] for an
/// invalid persisted policy value, or database errors.
pub(crate) async fn load_project_review_settings_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<ProjectReviewSettings, QueueError> {
    let row = sqlx::query(
        "SELECT status, default_branch, verify_command, review_policy,
             COALESCE(settings->'checkout_sync'->>'mode'='protected_integration',false) AS protected_integration
         FROM projects WHERE id = $1",
    )
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await?
    .ok_or(QueueError::NotFound("project"))?;
    let status: String = row.try_get("status")?;
    let default_branch: String = row.try_get("default_branch")?;
    let verify_command: Option<String> = row.try_get("verify_command")?;
    let review_policy_raw: String = row.try_get("review_policy")?;
    let review_policy = match review_policy_raw.as_str() {
        "human_approval" => MergePolicy::HumanApproval,
        "full_autonomy" => MergePolicy::FullAutonomy,
        _ => return Err(QueueError::CorruptRow("project review policy")),
    };
    Ok(ProjectReviewSettings {
        status,
        default_branch,
        verify_command: verify_command
            .map(|command| command.trim().to_owned())
            .filter(|command| !command.is_empty()),
        review_policy,
        protected_integration: row.try_get("protected_integration")?,
    })
}

/// Returns the stable wire/database name of a merge policy.
#[must_use]
pub(crate) const fn merge_policy_label(policy: MergePolicy) -> &'static str {
    match policy {
        MergePolicy::HumanApproval => "human_approval",
        MergePolicy::FullAutonomy => "full_autonomy",
    }
}

/// True when the server policy authorizes enqueueing a `merge_run` automatically.
///
/// P2-06 policy: automatic merge requires an `Implementation` task, `FullAutonomy`, a passed
/// deterministic verify, reviewer approval and a clean tree. `DesignStudy` and `VisualTask` are
/// never automerged, even when the project is `FullAutonomy` and the reviewer approved; they wait
/// for an explicit human decision.
#[must_use]
pub fn auto_merge_permitted(
    kind: TaskKind,
    policy: MergePolicy,
    verify_passed: bool,
    reviewer_approved: bool,
    dirty_tree: bool,
) -> bool {
    kind == TaskKind::Implementation
        && !dirty_tree
        && TaskStateMachine::automerge_allowed(kind, policy, verify_passed, reviewer_approved)
}

/// True when an explicit human approval of `kind` may enqueue a merge.
///
/// `DesignStudy` never merges: a human approval completes the study directly without touching the
/// project default branch. `VisualTask` and `Implementation` may merge after explicit human
/// approval under either merge policy.
#[must_use]
pub const fn human_approval_merges(kind: TaskKind) -> bool {
    matches!(kind, TaskKind::Implementation | TaskKind::VisualTask)
}

/// True when `branch` may be used as a merge target: non-empty, no whitespace, and never the
/// protected `main`/`master` branches (including `refs/heads/` prefixes).
#[must_use]
pub fn merge_target_permitted(branch: &str) -> bool {
    let trimmed = branch.trim();
    !trimmed.is_empty()
        && !trimmed.chars().any(char::is_whitespace)
        && !is_protected_branch(trimmed)
}

/// Maps a worker command error to the shared typed [`FailureReason`].
///
/// The worker's proposed classification is advisory only: callers re-classify the mapped reason
/// through `atrium_core::RunFailureClassifier` so a worker can never reclassify a task failure (or
/// exhausted attempts) as infrastructure. Unknown error codes map to
/// [`FailureReason::Unexpected`], which the shared classifier treats as task-attributable.
#[must_use]
pub fn map_command_error_reason(error: &CommandError) -> FailureReason {
    let code = error.code.trim().to_ascii_lowercase();
    // Check structured provider diagnostics before generic code parsing so legacy
    // `opencode_failed` errors carrying `opencode_error_code=provider.auth` remain
    // configuration failures instead of falling into task attribution.
    let configuration_kind = crate::runs::failure::command_error_configuration_kind(error);
    if configuration_kind.is_global() {
        return if matches!(
            code.as_str(),
            "reviewer_config_failed"
                | "reviewer_failure"
                | "reviewer_unavailable"
                | "reviewer_malformed"
                | "reviewer_mutated"
                | "reviewer_output_invalid"
        ) {
            FailureReason::ReviewerConfigFailed
        } else {
            FailureReason::ConfigurationFailed
        };
    }
    if let Some(reason) = crate::queue::parse_failure_reason(&code) {
        return reason;
    }
    match code.as_str() {
        "toolchain_missing" | "toolchain_mismatch" | "renderer_crash" | "manifest_invalid"
        | "protocol_error" => FailureReason::RendererEnvironmentFailed,
        "worktree_dirty" | "worktree_conflict" | "worktree_error" | "worktree_lock"
        | "worktree_failed" => FailureReason::WorktreeFailed,
        "verify_command_missing"
        | "missing_verify_command"
        | "config_invalid"
        | "opencode_config_invalid"
        | "configuration"
        | "provider_auth_required" => FailureReason::ConfigurationFailed,
        "reviewer_malformed"
        | "reviewer_mutated"
        | "reviewer_failure"
        | "reviewer_output_invalid"
        | "reviewer_unavailable" => FailureReason::ReviewerConfigFailed,
        "dirty_worktree" | "worktree_left_dirty" => FailureReason::VerifyDirtyTree,
        "sandbox_start_failed" => FailureReason::SandboxUnavailable,
        "oom" | "output_limit" | "infra" | "internal_error" | "cancelled" | "worker_shutdown"
        | "command_cancelled" => FailureReason::Infrastructure,
        "tests_failed" | "build_failed" | "compile_failed" | "verify_error" => {
            FailureReason::VerifyFailed
        }
        "agent_failed" | "opencode_failed" => FailureReason::OpencodeFailed,
        _ => FailureReason::Unexpected,
    }
}

/// Returns the wire label for a worker's proposed classification (evidence only).
#[must_use]
pub fn proposed_classification_label(
    classification: atrium_contracts::domain::ProtocolFailureClass,
) -> &'static str {
    classification.as_str()
}
