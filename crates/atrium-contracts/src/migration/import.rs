//! Normalized historical data import wire format.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Successful validation or publication of a complete converter v1 batch.
/// Counts describe the verified input even on dry run and replay.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ImportReport {
    /// `dry_run` or `commit`.
    pub mode: String,
    /// Digest of the exact reviewed plan bytes, including the final newline.
    pub plan_sha256: String,
    /// `agentatrium` or `redline`.
    pub source_system: String,
    /// Verified converter `counts.import`, including nested ACL and knowledge counts.
    pub counts: serde_json::Value,
    /// This plan was already committed; no domain rows were created.
    pub replayed: bool,
    /// Number of verified deterministic legacy identities.
    pub identities: usize,
    /// Fixed descriptions of normalization, omissions and inert history.
    pub notices: Vec<String>,
}
