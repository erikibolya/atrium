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
pub mod environments;
pub mod escalation;
mod failure;
mod fair_share;
mod goal;
pub mod hiring;
mod ids;
pub mod knowledge;
mod model;
pub mod prompt;
pub mod quota;
pub mod ready_wait;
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
pub use budget::{
    AiBudgetConfig, ModelCallEstimate, ModelCallPhase, ModelPrice, ReportedUsage,
    RunBudgetEstimate, TokenEstimate, estimate_model_call, estimate_run_budget,
    parse_ai_budget_config,
};
pub use budget::{BudgetEvaluation, evaluate_budget};
pub use escalation::{
    ESCALATION_REASON_NEW_HYPOTHESIS, EscalationDecision, EscalationInput, EscalationPlan,
    EscalationPolicy, EscalationPolicyError, EscalationSkipReason, evaluate_escalation,
    normalize_escalation_hypothesis,
};
pub use failure::{
    FailureClass, FailureReason, MSB3026, MSB3027, PROVIDER_AUTH_ERROR_CODE,
    PROVIDER_AUTH_EXPIRED_DIAGNOSTIC, PROVIDER_CONFIG_ERROR_CODE, RunFailureClassifier,
    VERIFICATION_UNAVAILABLE_RETRY_BASE_MS, VERIFICATION_UNAVAILABLE_RETRY_MAX_MS,
    VERIFY_UNAVAILABLE_EXIT_CODE, VERIFY_UNAVAILABLE_MARKER, agent_error_failure_reason,
    classify_failure, configuration_agent_error_code, contains_configuration_agent_error_text,
    contains_missing_toolchain_marker, contains_msb_lock_marker, contains_provider_auth_error_text,
    contains_verify_unavailable_marker, is_configuration_agent_error,
    is_configuration_agent_error_code, is_infrastructure, is_provider_auth_error,
    is_provider_auth_error_code, is_task_attributable_failure, is_verify_unavailable,
    verification_unavailable_retry_delay_ms,
};
pub use fair_share::{ProjectShare, allocate, choose_next, next_rotation};
pub use goal::ParentGoalStatusRule;
pub use hiring::{
    HIRING_UTILIZATION_THRESHOLD_PERCENT, HiringConfidence, HiringEvidence, HiringRecommendation,
    HiringRecommendationKind, MAX_SUGGESTED_EXTRA_AGENTS, evaluate_hiring,
};
pub use ids::{ProjectId, RunId, TaskId};
pub use model::{MergePolicy, RunStatus, TaskKind, TaskStatus};
pub use ready_wait::{
    ReadyWaitCause, ReadyWaitEvaluation, ReadyWaitInput, ReadyWaitProjectState, ReadyWaitState,
    ReadyWaitTask, evaluate_ready_wait,
};
pub use review::{
    REVIEW_PROGRESS_EXTENSION_CAP, REVIEW_PROGRESS_EXTENSION_STEP, ReviewEvidence,
    ReviewFeedbackAction, ReviewFeedbackHistory, ReviewFeedbackInput, ReviewFeedbackLimits,
    ReviewFeedbackPolicy, ReviewFeedbackReason, ReviewFeedbackSignature, ReviewFinding,
    ReviewFindingSeverity, ReviewResolution, ReviewVerdict,
    progressing_review_extension_max_attempts,
};
pub use roles::{
    CANONICAL_ROLE_KEYS, CANONICAL_ROLES, DEFAULT_ROSTER, DEFAULT_ROSTER_TEMPLATE_VERSION,
    DEFAULT_TASK_ROLE_KEY, DESIGNER_ROLE_KEY, DefaultRosterAgent, ORCHESTRATOR_ROLE_KEY,
    PROGRAMMER_ROLE_KEY, QA_ROLE_KEY, REVIEWER_ROLE_KEY, RoleDefinition, default_role_for_task,
    default_roster_for_role, has_visual_ui_ux_keywords, is_canonical_role_key,
    resolve_task_role_key, role_definition, role_prompt_template, task_routes_to_designer,
};
pub use state::{RunStateMachine, RunTransitionError, TaskStateMachine, TaskTransitionError};
