//! Visual proof server module (P5-06): prompt evidence loading, proof compare read APIs,
//! project proof overview and the worker proof round upload service seams.
//!
//! Routes owned here:
//! - `GET /api/v1/tasks/{task_id}/visual-proof` — full proof comparison read model for project
//!   members (original intake vs latest proof, round history, confirmations, verify/review,
//!   needs-attention, evidence-only gate flags).
//! - `GET /api/v1/projects/{project_id}/visual-proof` — bounded project overview of tasks with
//!   visual rounds.
//!
//! The worker proof upload route lives in [`crate::worker_api::proof`] and delegates to
//! [`service::validate_worker_proof_upload_context`] /
//! [`service::create_worker_proof_round_in_tx`].

pub mod api;
pub mod service;

use axum::Router;

use crate::AppState;

pub use service::{
    NewWorkerProofRoundInput, VisualPromptEvidence, WorkerProofContext,
    create_worker_proof_round_in_tx, load_project_visual_proof, load_prompt_visual_context,
    load_task_proof_compare, load_task_visual_evidence, load_visual_prompt_evidence,
    sanitize_proof_annotation, task_project_id, validate_worker_proof_upload_context,
};

/// Returns the visual proof read router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    api::router()
}
