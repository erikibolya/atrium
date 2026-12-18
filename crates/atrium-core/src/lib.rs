//! Atrium domain rules: pure task/run/loop state, validation and scheduling primitives.
//!
//! This crate is deliberately pure: it performs no I/O and depends on no database, async runtime,
//! HTTP framework or environment. Every rule here is deterministic and unit-tested so the server,
//! worker and clients can share one definition.
//!
//! The main areas are:
//!
//! - [`TaskStatus`], [`TaskKind`], [`RunStatus`] and typed ids ([`ProjectId`], [`TaskId`],
//!   [`RunId`]).
//! - [`TaskStateMachine`] and [`RunStateMachine`] transition validation.
//! - [`ParentGoalStatusRule`] for deriving goal status from children.
//! - [`FailureReason`], [`FailureClass`] and the shared [`classify_failure`] /
//!   [`is_infrastructure`] predicates.
//! - [`AttemptBudget`], [`RepeatedFailureGate`] and failure resolution.
//! - [`ReviewFeedbackSignature`], [`ReviewFeedbackHistory`] and [`ReviewFeedbackPolicy`].
//! - Deterministic fair-share scheduling in [`allocate`], [`choose_next`] and [`next_rotation`].
//! - Simple spend-limit evaluation in [`evaluate_budget`].
//! - Deterministic secret redaction in [`redaction`].

#![forbid(unsafe_code)]

mod attempts;
pub mod board;
pub mod boost;
pub mod brief;
pub mod budget;
pub mod design;
mod failure;
mod fair_share;
mod goal;
pub mod hiring;
mod ids;
pub mod knowledge;
mod model;
pub mod prompt;
pub mod redaction;
pub mod renderer;
mod review;
pub mod roles;
pub mod split;
mod state;
pub mod temporary_boost;
pub mod visual;
pub mod visual_evidence;

pub use attempts::{
    AttemptBudget, AttemptError, BlockReason, DEFAULT_MAX_ATTEMPTS,
    DEFAULT_MAX_INFRASTRUCTURE_ATTEMPTS, FailureAction, FailureResolution, RepeatedFailureGate,
};
pub use budget::{BudgetEvaluation, evaluate_budget};
pub use failure::{
    FailureClass, FailureReason, MSB3026, MSB3027, RunFailureClassifier, classify_failure,
    contains_missing_toolchain_marker, contains_msb_lock_marker, is_infrastructure,
    is_task_attributable_failure,
};
pub use fair_share::{ProjectShare, allocate, choose_next, next_rotation};
pub use goal::ParentGoalStatusRule;
pub use hiring::{
    HIRING_UTILIZATION_THRESHOLD_PERCENT, HiringConfidence, HiringEvidence, HiringRecommendation,
    HiringRecommendationKind, MAX_SUGGESTED_EXTRA_AGENTS, evaluate_hiring,
};
pub use ids::{ProjectId, RunId, TaskId};
pub use model::{MergePolicy, RunStatus, TaskKind, TaskStatus};
pub use review::{
    REVIEW_PROGRESS_EXTENSION_CAP, REVIEW_PROGRESS_EXTENSION_STEP, ReviewEvidence,
    ReviewFeedbackAction, ReviewFeedbackHistory, ReviewFeedbackInput, ReviewFeedbackLimits,
    ReviewFeedbackPolicy, ReviewFeedbackReason, ReviewFeedbackSignature, ReviewFinding,
    ReviewFindingSeverity, ReviewResolution, ReviewVerdict,
    progressing_review_extension_max_attempts,
};
pub use roles::{
    CANONICAL_ROLE_KEYS, CANONICAL_ROLES, DEFAULT_ROSTER, DEFAULT_ROSTER_TEMPLATE_VERSION,
    DefaultRosterAgent, RoleDefinition, default_roster_for_role, is_canonical_role_key,
    role_definition, role_prompt_template,
};
pub use state::{RunStateMachine, RunTransitionError, TaskStateMachine, TaskTransitionError};
