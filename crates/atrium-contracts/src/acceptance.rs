//! Trusted verification input. No free-form transcripts, network destinations or commands.
use crate::ids::{AcceptanceVersion, Sha256Hash};
use crate::orchestrator::ServiceRequirement;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Observed result of an approved test, independent of the planner and reviewer.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Observation {
    /// Connection failed.
    Offline,
    /// Operation permission missing or revoked.
    Denied,
    /// Source data too old.
    Stale,
    /// Only connectivity was checked.
    Connected,
    /// Check did not run.
    Skipped,
    /// Implementation or assertion failed with the service available.
    Failed,
    /// Completed with measured assertions.
    Passed,
}

/// Positive evidence for a specific check. Counters and digests only.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ObservationReport {
    /// Plan identity (also versions the test definition).
    pub version: AcceptanceVersion,
    /// Compare-and-set protection, also invalidated by a new verification request.
    pub expected_revision: u64,
    /// Full commit of the tested integrated build.
    pub build_commit: String,
    /// Required child merges, followed by the plan's original local build
    /// when the tested deployment is a distinct, verified remote merge.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub included_commits: Vec<String>,
    /// Exact key from the plan.
    pub check_key: String,
    /// Exact operation and environment, when needed.
    pub service: Option<ServiceRequirement>,
    /// Deployment observed by an external probe. Changes invalidate even a same-commit redeploy.
    pub deployment_id: Option<crate::environments::EnvironmentDeploymentId>,
    /// Observation timestamp, Unix milliseconds.
    pub observed_at_ms: i64,
    /// Outcome of this check.
    pub result: Observation,
    /// Digest of the verifier's redacted test record.
    pub evidence: Option<Sha256Hash>,
    /// Executed assertions.
    pub assertions: u32,
    /// Time of the actual source read, Unix milliseconds.
    pub data_at_ms: Option<i64>,
    /// Source row count, when checking an import.
    pub source_count: Option<u32>,
    /// Target count at test start.
    pub initial_count: Option<u32>,
    /// Number of exact source identities matched after reload.
    pub matched_count: Option<u32>,
}

/// Ask the verifier for another check without a new coding attempt.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RepeatAcceptance {
    /// Current task revision.
    pub expected_revision: u64,
}
