//! Review policy, deterministic feedback gate and human decision service (P2-06).
//!
//! The review module owns the server-side deterministic review/merge gate:
//!
//! - [`policy`] holds project review policy snapshots, automatic merge eligibility (only
//!   `Implementation` tasks under `FullAutonomy` with passed verify, reviewer approval and clean
//!   tree; never `DesignStudy`/`VisualTask` automatically) and worker error-code mapping into the
//!   shared `atrium_core::FailureReason` enum.
//! - [`gate`] applies the core `ReviewFeedbackSignature`, `ReviewFeedbackHistory`,
//!   `ReviewFeedbackPolicy` and `AttemptBudget` rules transactionally for reviewer rejections,
//!   verify/task failures and human rejections.
//! - [`human`] exposes the human review decision service used by `POST /api/v1/runs/{run_id}/review`
//!   and by P2-07/CLI clients through [`submit_human_review`].

pub mod gate;
pub mod human;
pub mod policy;

pub use human::{
    HumanReviewContext, HumanReviewOutcome, HumanReviewRequest, ReviewService,
    review_decision_view, submit_human_review,
};
pub use policy::{
    ReviewPolicyConfig, auto_merge_permitted, human_approval_merges, merge_target_permitted,
};
