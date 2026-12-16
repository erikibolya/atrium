//! P3-02 retry/block/review feedback, human unblock and split goal creation services.
//!
//! This module is the server-side integration surface for review feedback history, retry
//! guidance lifecycle, bounded human unblock, transactional split goal creation and the shared
//! feedback-gate application hooks. It composes the pure `atrium-core` rules
//! (`atrium_core::split`, `ReviewFeedbackPolicy`, `ReviewFeedbackHistory` counters,
//! `AttemptBudget`, `ParentGoalStatusRule` and `redaction`) with the existing P2-01 queue/task
//! transaction helpers and the existing P2-06 review/run gate helpers; it never re-implements
//! signature normalization, gate decisions or state-machine transitions.
//!
//! # Routes (mounted by [`crate::build_router`] via [`router`])
//!
//! - `GET /api/v1/tasks/{task_id}/feedback` — task feedback state + cursor-paginated
//!   `review_decisions` history (project membership + PAT `task:read`; viewer/tester allowed;
//!   archived readable; non-members 404).
//! - `PATCH /api/v1/tasks/{task_id}/feedback` — update/clear redacted bounded retry guidance
//!   (member+ `TaskWrite` + PAT `task:write`; viewer/tester forbidden; read-only denied; archived
//!   409; `If-Match`/`expected_revision` supported).
//! - `POST /api/v1/tasks/{task_id}/unblock` — explicit bounded `Blocked -> Ready` transition with
//!   `reset_signature_streak` and/or `grant_extra_attempts` choices, event/audit and optional
//!   `Idempotency-Key` replay (`TaskReview`, PAT `task:write`/`task:review`; member+).
//! - `POST /api/v1/tasks/{task_id}/split` — transactional split goal creation with `children` or
//!   `findings`, core validation (same project, no cycles, depth/child caps), deterministic stable
//!   keys, idempotent replay and `task.split`/audit rows (`TaskWrite`, PAT `task:write`).
//!
//! # Reviewer-configuration-failure split policy
//!
//! The deterministic default is **block for attention** (existing P2-06 behavior; no hidden
//! auto-split). A project may explicitly opt in through
//! `projects.settings.reviewer_config_failure_policy = "split"`; the trusted
//! [`FeedbackService::handle_reviewer_config_failure`] hook then creates diagnosed remediation
//! children through the same core split planner. Normal progressing rejections are never
//! auto-split.
//!
//! # P2-06/P2-05 integration hooks
//!
//! Existing completion flows (`RunsCompletionHook`) already persist decisions, retry/block
//! outcomes and the next command. P3-02 exposes:
//!
//! - [`FeedbackGateService`] / [`apply_feedback_gate_in_tx`] — wrapper delegating to the existing
//!   `review::gate` and `runs::failure` helpers and returning typed outcomes.
//! - [`evaluate_feedback_gate`] — pure regression-matrix planner over the shared core rules.
//! - [`load_next_prompt_context`] — next-attempt prompt rendering through the P2-05 renderer using
//!   `runs::load_task_feedback_for_run` + task retry guidance + previous failure reason.
//! - [`parse_reviewer_config_failure_policy`] — opt-in project setting parser for orchestrator
//!   wiring in the reviewer-config-failure completion path.

pub mod error;
pub mod gate;
pub mod http;
pub mod prompt;
pub mod service;

use axum::Router;

use crate::AppState;

pub use error::FeedbackError;
pub use gate::{
    FeedbackGateApplyContext, FeedbackGateDecision, FeedbackGateEvaluationInput,
    FeedbackGateOutcome, FeedbackGateService, FeedbackSignatureInput, apply_feedback_gate,
    apply_feedback_gate_in_tx, evaluate_feedback_gate, queued_run_task_command_id,
};
pub use prompt::{NextPromptContext, load_next_prompt_context};
pub use service::{
    FeedbackService, MAX_IDEMPOTENCY_KEY_CHARS, REVIEWER_CONFIG_FAILURE_POLICY_SETTING_KEY,
    RetryGuidanceUpdateOutcome, ReviewerConfigFailureOutcome, ReviewerConfigFailurePolicy,
    SplitOutcome, UnblockOutcome, parse_reviewer_config_failure_policy,
    split_response_from_outcome, task_view_from_record, unblock_response_from_outcome,
};

/// Returns the P3-02 feedback router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    http::router()
}
