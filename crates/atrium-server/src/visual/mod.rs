//! Visual intake, visual proof server seams, capture/round APIs, comments, notifications,
//! intake task links, confirm/STOP semantics and needs-attention projections (P5-02 / P5-07).

pub mod api;
pub(crate) mod conversation;
mod derivation;
pub(crate) mod evidence;
pub mod media;
pub(crate) mod notifications;
pub mod repo;
pub mod service;
mod write;

use axum::Router;

use crate::AppState;

pub use media::{VisualConfig, install_visual_config, read_capture_multipart, visual_config};
pub use service::{
    NewNotification, ProofRoundArtifactInput, ProofRoundInput, ServiceOutcome,
    append_account_event_in_tx, create_notification_in_tx, create_proof_round,
    create_proof_round_in_tx, load_needs_attention, load_proof_compare_summary,
    load_visual_prompt_context,
};

/// Returns the visual router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    api::router()
}
