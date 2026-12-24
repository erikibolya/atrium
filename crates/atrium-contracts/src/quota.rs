//! AT-S13 quota protocol. No provider payload, account name, credentials or arbitrary labels.
pub use atrium_core::quota::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
/// Stable half of a run observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    /// Before prompting.
    Before,
    /// After the session.
    After,
}
/// Manager observation for an existing boundary.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manual {
    /// Run defining phase, project, model, task and pool.
    pub run_id: Uuid,
    /// Side to supplement.
    pub edge: Edge,
    /// Reported provider value.
    pub reading: Reading,
}
/// Lease-authenticated boundary report. Never log the body.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// Active lease ID.
    pub lease_id: Uuid,
    /// Verified in memory, never persisted.
    pub lease_token: String,
    /// Must match the leased command.
    pub run_id: Uuid,
    /// Stable delivery key with run ID.
    pub edge: Edge,
    /// Allowlisted automatic outcome.
    pub boundary: Boundary,
}
/// Project subscription view.
#[derive(Serialize, Deserialize)]
pub struct View {
    /// Per-pool, per-window summaries.
    pub windows: Vec<Summary>,
    /// Phase history including gaps.
    pub phases: Vec<Phase>,
}
