//! Task attempt budgets, failure resolution and the repeated-failure gate.
//!
//! Three counters are deliberately distinct:
//!
//! - `agent_attempts` is the normal, user-visible agent budget. A claim spends one;
//!   infrastructure and configuration failures refund it.
//! - `max_attempts` bounds `agent_attempts`.
//! - `infrastructure_attempts` is the separate infrastructure budget for worker/OpenCode/offline,
//!   worktree, timeout, lease-loss, sandbox/render-environment and artifact-IO failures. It never
//!   spends the agent budget.
//!
//! A task whose agent budget is exhausted must be blocked with [`BlockReason::MaxAttempts`]
//! instead of being left claimable-but-skipped in `Ready`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::failure::{FailureClass, FailureReason, classify_failure};
use crate::model::TaskStatus;

/// Default agent attempt budget used when a task has no explicit maximum.
pub const DEFAULT_MAX_ATTEMPTS: u32 = 5;
/// Default infrastructure attempt budget. Generous enough that deploys, worker restarts and
/// transient OpenCode/lease outages do not strand autonomous tasks for human unblocking.
pub const DEFAULT_MAX_INFRASTRUCTURE_ATTEMPTS: u32 = 15;

/// The three attempt counters plus their limits for one task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttemptBudget {
    /// Number of normal agent attempts spent so far.
    pub agent_attempts: u32,
    /// Maximum normal agent attempts allowed; zero is treated as already exhausted.
    pub max_attempts: u32,
    /// Number of infrastructure failures spent so far.
    pub infrastructure_attempts: u32,
    /// Maximum infrastructure failures allowed; values below one are treated as one.
    pub max_infrastructure_attempts: u32,
}

impl Default for AttemptBudget {
    fn default() -> Self {
        Self {
            agent_attempts: 0,
            max_attempts: DEFAULT_MAX_ATTEMPTS,
            infrastructure_attempts: 0,
            max_infrastructure_attempts: DEFAULT_MAX_INFRASTRUCTURE_ATTEMPTS,
        }
    }
}

impl AttemptBudget {
    /// Creates a fresh budget with no attempts spent.
    #[must_use]
    pub const fn new(max_attempts: u32, max_infrastructure_attempts: u32) -> Self {
        Self {
            agent_attempts: 0,
            max_attempts,
            infrastructure_attempts: 0,
            max_infrastructure_attempts,
        }
    }

    /// Repairs a zero maximum to [`DEFAULT_MAX_ATTEMPTS`] for a direct human retry.
    #[must_use]
    pub const fn normalize_max_attempts(max_attempts: u32) -> u32 {
        if max_attempts == 0 {
            DEFAULT_MAX_ATTEMPTS
        } else {
            max_attempts
        }
    }

    /// True when the normal agent attempt budget is spent (`agent_attempts >= max_attempts`).
    #[must_use]
    pub const fn is_agent_budget_exhausted(&self) -> bool {
        self.agent_attempts >= self.max_attempts
    }

    /// True when the infrastructure attempt budget is spent.
    #[must_use]
    pub const fn is_infrastructure_budget_exhausted(&self) -> bool {
        self.infrastructure_attempts >= self.effective_max_infrastructure_attempts()
    }

    /// Remaining normal agent attempts, saturating at zero.
    #[must_use]
    pub const fn remaining_agent_attempts(&self) -> u32 {
        self.max_attempts.saturating_sub(self.agent_attempts)
    }

    /// Effective infrastructure limit, treating zero as one.
    #[must_use]
    pub const fn effective_max_infrastructure_attempts(&self) -> u32 {
        if self.max_infrastructure_attempts == 0 {
            1
        } else {
            self.max_infrastructure_attempts
        }
    }

    /// Spends one normal agent attempt for a claim.
    ///
    /// # Errors
    ///
    /// Returns [`AttemptError::AgentBudgetExhausted`] when [`AttemptBudget::is_agent_budget_exhausted`]
    /// is true; the queue must block the task instead of claiming it.
    pub fn claim(&self) -> Result<Self, AttemptError> {
        if self.is_agent_budget_exhausted() {
            return Err(AttemptError::AgentBudgetExhausted {
                attempts: self.agent_attempts,
                max_attempts: self.max_attempts,
            });
        }

        Ok(Self {
            agent_attempts: self.agent_attempts.saturating_add(1),
            ..*self
        })
    }

    /// Gives one normal agent attempt back, for example after an infrastructure failure.
    #[must_use]
    pub const fn refund_agent_attempt(&self) -> Self {
        Self {
            agent_attempts: self.agent_attempts.saturating_sub(1),
            ..*self
        }
    }

    /// Records one infrastructure failure on the separate infrastructure budget.
    #[must_use]
    pub const fn record_infrastructure_failure(&self) -> Self {
        Self {
            infrastructure_attempts: self.infrastructure_attempts.saturating_add(1),
            ..*self
        }
    }

    /// Applies a failed run to an already-claimed budget and chooses the task's next status.
    ///
    /// - Infrastructure failures refund the claimed agent attempt, increment the infrastructure
    ///   counter and return to `Ready` until the infrastructure budget is exhausted, then block
    ///   with [`BlockReason::InfrastructureExhausted`].
    /// - Configuration failures refund the current claim and block immediately with
    ///   [`BlockReason::ConfigurationFailure`] or [`BlockReason::BudgetExhausted`].
    /// - Task-attributable failures and review rejections keep the spent agent attempt and return
    ///   to `Ready` until the agent budget is exhausted, then block with [`BlockReason::MaxAttempts`].
    ///
    /// Review rejections should additionally pass through
    /// [`ReviewFeedbackPolicy`](crate::ReviewFeedbackPolicy) to split or block repeated feedback.
    #[must_use]
    pub fn apply_failure(
        &self,
        reason: FailureReason,
        feedback: Option<&str>,
    ) -> FailureResolution {
        let failure_class = classify_failure(reason, feedback);

        match failure_class {
            FailureClass::Infrastructure => {
                let budget = self.refund_agent_attempt().record_infrastructure_failure();
                if budget.is_infrastructure_budget_exhausted() {
                    FailureResolution {
                        action: FailureAction::Block,
                        next_status: TaskStatus::Blocked,
                        block_reason: Some(BlockReason::InfrastructureExhausted),
                        failure_class,
                        budget,
                    }
                } else {
                    FailureResolution::retry(failure_class, budget)
                }
            }
            FailureClass::Configuration => {
                let block_reason = if reason == FailureReason::BudgetExhausted {
                    BlockReason::BudgetExhausted
                } else {
                    BlockReason::ConfigurationFailure
                };
                FailureResolution::block(failure_class, block_reason, self.refund_agent_attempt())
            }
            FailureClass::TaskAttributable | FailureClass::ReviewRejection => {
                if self.is_agent_budget_exhausted() {
                    FailureResolution::block(failure_class, BlockReason::MaxAttempts, *self)
                } else {
                    FailureResolution::retry(failure_class, *self)
                }
            }
        }
    }
}

/// Error returned by attempt-budget operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AttemptError {
    /// No normal agent attempt remains.
    #[error("agent attempt budget exhausted ({attempts} of {max_attempts})")]
    AgentBudgetExhausted {
        /// Number of agent attempts already spent.
        attempts: u32,
        /// Configured maximum agent attempts.
        max_attempts: u32,
    },
}

/// What the core rule decides to do after a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureAction {
    /// Return the task to `Ready` for another attempt.
    Retry,
    /// Move the task to `Blocked` for a human.
    Block,
}

/// Why a task was blocked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockReason {
    /// The normal agent attempt budget was exhausted.
    MaxAttempts,
    /// The separate infrastructure attempt budget was exhausted.
    InfrastructureExhausted,
    /// Project, reviewer or audit configuration must be repaired by a human.
    ConfigurationFailure,
    /// A task/project/daily budget was exhausted; retrying would keep spending.
    BudgetExhausted,
    /// Reviewer feedback stalled and the task was split; the original task is blocked.
    ReviewStalled,
    /// A reviewer requires externally supplied evidence.
    ExternalDependency,
    /// Reviewer configuration or evidence failed; a human must repair it.
    ReviewConfigurationFailure,
}

/// Deterministic outcome of applying one failure to an [`AttemptBudget`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailureResolution {
    /// Whether to retry or block.
    pub action: FailureAction,
    /// Next task status (`Ready` for retry, `Blocked` for block).
    pub next_status: TaskStatus,
    /// Set exactly when `action` is [`FailureAction::Block`].
    pub block_reason: Option<BlockReason>,
    /// Classified failure class used for the decision.
    pub failure_class: FailureClass,
    /// Budget counters after applying the failure (including refunds and infrastructure spend).
    pub budget: AttemptBudget,
}

impl FailureResolution {
    fn retry(failure_class: FailureClass, budget: AttemptBudget) -> Self {
        Self {
            action: FailureAction::Retry,
            next_status: TaskStatus::Ready,
            block_reason: None,
            failure_class,
            budget,
        }
    }

    fn block(
        failure_class: FailureClass,
        block_reason: BlockReason,
        budget: AttemptBudget,
    ) -> Self {
        Self {
            action: FailureAction::Block,
            next_status: TaskStatus::Blocked,
            block_reason: Some(block_reason),
            failure_class,
            budget,
        }
    }

    /// True when the task returns to `Ready`.
    #[must_use]
    pub const fn is_retry(&self) -> bool {
        matches!(self.action, FailureAction::Retry)
    }

    /// True when the task is blocked.
    #[must_use]
    pub const fn is_blocked(&self) -> bool {
        matches!(self.action, FailureAction::Block)
    }
}

/// Persistent cross-project repeated-failure streak gate.
///
/// Only task-attributable failures advance the streak. Infrastructure
/// failures and configuration/auth failures leave the gate unchanged, so neither an
/// infrastructure-only streak nor a global provider configuration error stops the task-failure
/// gate. A `limit` of zero disables the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RepeatedFailureGate {
    /// Consecutive task-attributable failures observed so far.
    pub consecutive_task_failures: u32,
    /// Threshold at which the gate trips; zero disables the gate.
    pub limit: u32,
}

impl RepeatedFailureGate {
    /// Creates a gate with the given trip threshold.
    #[must_use]
    pub const fn new(limit: u32) -> Self {
        Self {
            consecutive_task_failures: 0,
            limit,
        }
    }

    /// Returns the gate after observing one failure.
    ///
    /// Infrastructure and configuration failures (including `VerifyFailed` feedback naming
    /// `MSB3026`/`MSB3027` and provider auth/config failures) leave the streak unchanged; only
    /// task-attributable failures increment it.
    #[must_use]
    pub fn observe(&self, reason: FailureReason, feedback: Option<&str>) -> Self {
        if classify_failure(reason, feedback).counts_toward_failure_streak() {
            Self {
                consecutive_task_failures: self.consecutive_task_failures.saturating_add(1),
                ..*self
            }
        } else {
            *self
        }
    }

    /// True when the configured limit is positive and has been reached.
    #[must_use]
    pub const fn is_tripped(&self) -> bool {
        self.limit > 0 && self.consecutive_task_failures >= self.limit
    }

    /// Returns a copy with the streak reset to zero while keeping the limit.
    #[must_use]
    pub const fn reset(&self) -> Self {
        Self {
            consecutive_task_failures: 0,
            limit: self.limit,
        }
    }
}
