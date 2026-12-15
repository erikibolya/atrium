//! Atrium wire contracts: API DTOs, events, errors, worker/renderer protocols and capture schema.
//!
//! Contracts must stay serializable and versioned; generated OpenAPI/JSON Schema exports land in
//! P1-07.

/// Crate marker used until contract modules land in P1.
pub const CRATE_MARKER: &str = "atrium-contracts";
