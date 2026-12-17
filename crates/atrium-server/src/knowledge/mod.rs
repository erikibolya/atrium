//! Project- and role-scoped knowledge store, proposal lifecycle and trusted auto-curator (P3-05).
//!
//! # Endpoints
//!
//! All routes live under `/api/v1/projects/{project_id}/knowledge` and are built by [`router`]:
//!
//! - `GET /` — list Active documents by default (explicit `status` filters allow history views;
//!   Proposed/Rejected rows are visible only to project managers/global admins or the proposer,
//!   and Superseded history is readable by project members);
//! - `POST /` and `POST /proposals` — create a `Proposed` document only (member+ with
//!   `knowledge:propose` PAT or session+CSRF);
//! - `GET /active` — bounded, redacted active slice for one role (Active only);
//! - `GET /{document_id}` — read one visible document (`ETag` revision);
//! - `GET /{document_id}/history` — visible supersede chain and immutable history;
//! - `POST /{document_id}/approve|reject` — human-only interactive session + CSRF decisions for
//!   project managers or global owner/admin (PATs are always rejected; no auto-approval scope).
//!
//! # Trust boundary
//!
//! The trusted Orchestrator auto-curator is exposed only as the in-process [`CuratorService`];
//! it is deliberately not wired into any HTTP, MCP or agent-token route and can maintain only the
//! allowlisted stable guideline keys. General proposal requests reject those reserved keys. New
//! projects and empty-document backfills are seeded through the same validated curator
//! provenance/history/audit path via [`CuratorService::ensure_default_guidelines`].
//!
//! # Integration surfaces
//!
//! - P3-07 MCP uses [`KnowledgeService::propose`] with [`ProposalContext`] and a
//!   [`ProposalDraft`](atrium_core::knowledge::KnowledgeDocumentDraft) built through the
//!   contracts DTO/core validation; it must never call [`KnowledgeService::approve`].
//! - Prompt/read integration uses [`ActiveKnowledgeProvider::load_prompt_entries`] or
//!   [`ActiveKnowledgeProvider::load_slice`] to obtain Active-only, same-project, role-filtered,
//!   ordered, cited, redacted and byte-capped entries for `atrium_core::prompt` renderers.

mod curation;
mod curator;
mod handlers;
pub(crate) mod learning;
mod model;
mod provider;
mod service;

use axum::Router;

use crate::AppState;

pub use curator::{
    CuratorService, CuratorWriteInput, CuratorWriteOutcome, GuidelinesSeedOutcome,
    seed_default_guidelines_in_tx,
};
pub use model::{
    CuratorError, KnowledgeDocumentRecord, KnowledgeHistoryRecord, KnowledgeServiceError,
};
pub use provider::{ActiveKnowledgeProvider, active_slice_to_view};
pub use service::{
    DecisionContext, IdempotencyContext, KnowledgeHistoryResult, KnowledgeKeysetPosition,
    KnowledgeListResult, KnowledgeRequestMeta, KnowledgeService, ListKnowledgeExtra,
    ListKnowledgeFilter, ProposalContext, WriteOutcome, can_view_document, request_fingerprint,
};
pub(crate) use service::{HistoryInsert, insert_history};

/// Returns the knowledge router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    handlers::router().merge(curation::router())
}
