//! Worker protocol v1 public surface shared with the server through `atrium-contracts`.
//!
//! The DTOs live in [`atrium_contracts::worker`] so server, worker, CLI and desktop consume the
//! exact same wire types; this module re-exports them and adds worker-side path/version helpers.

pub use atrium_contracts::worker::*;

use atrium_contracts::common::HEADER_ATRIUM_PROTOCOL;
use atrium_contracts::time::Timestamp;

/// Protocol major version spoken by this worker.
pub const PROTOCOL_VERSION: u32 = WORKER_PROTOCOL_VERSION;

/// Header carrying the protocol major version.
pub const PROTOCOL_HEADER: &str = HEADER_ATRIUM_PROTOCOL;

/// Worker API base path.
pub const WORKER_API_BASE: &str = "/api/v1/worker";

/// Registration endpoint path.
pub const PATH_REGISTER: &str = "/api/v1/worker/register";
/// Heartbeat endpoint path.
pub const PATH_HEARTBEAT: &str = "/api/v1/worker/heartbeat";
/// Claim endpoint path (canonical P2 path).
pub const PATH_CLAIM: &str = "/api/v1/worker/commands/claim";
/// Lease renewal endpoint path.
pub const PATH_LEASE_HEARTBEAT: &str = "/api/v1/worker/leases";
/// Command events endpoint prefix.
pub const PATH_COMMANDS: &str = "/api/v1/worker/commands";
/// Update job claim endpoint path.
pub const PATH_UPDATE_JOBS_CLAIM: &str = "/api/v1/worker/update-jobs/claim";
/// Checkout sync job claim endpoint path.
pub const PATH_CHECKOUT_SYNC_CLAIM: &str = "/api/v1/worker/checkout-sync/claim";
/// Permanent-delete workspace cleanup claim endpoint path.
pub const PATH_DELETE_CLEANUP_CLAIM: &str = "/api/v1/worker/delete-cleanup/claim";

/// Formats the update job state report path for one job id.
#[must_use]
pub fn update_job_state_path(job_id: &str) -> String {
    format!("/api/v1/worker/update-jobs/{job_id}/state")
}

/// Formats the checkout sync result report path for one job id.
#[must_use]
pub fn checkout_sync_result_path(job_id: &str) -> String {
    format!("/api/v1/worker/checkout-sync/{job_id}/result")
}

/// Formats the delete-cleanup result report path for one job id.
#[must_use]
pub fn delete_cleanup_result_path(job_id: &str) -> String {
    format!("/api/v1/worker/delete-cleanup/{job_id}/result")
}

/// Returns the current UTC wire timestamp truncated to milliseconds.
///
/// The fallback to the Unix epoch only applies if the host clock is before 1970 or outside the
/// representable years; it never fabricates a future/current time.
#[must_use]
#[allow(clippy::missing_panics_doc)]
pub fn timestamp_now() -> Timestamp {
    Timestamp::now().unwrap_or_else(|_| {
        Timestamp::from_unix_millis(0).expect("unix epoch is a valid wire timestamp")
    })
}

/// Formats the lease-heartbeat path for one lease id.
#[must_use]
pub fn lease_heartbeat_path(lease_id: &str) -> String {
    format!("{PATH_LEASE_HEARTBEAT}/{lease_id}/heartbeat")
}

/// Formats the command events path for one command id.
#[must_use]
pub fn command_events_path(command_id: &str) -> String {
    format!("{PATH_COMMANDS}/{command_id}/events")
}

/// Formats the command result path for one command id.
#[must_use]
pub fn command_result_path(command_id: &str) -> String {
    format!("{PATH_COMMANDS}/{command_id}/result")
}
