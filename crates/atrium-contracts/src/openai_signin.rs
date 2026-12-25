//! Ephemeral worker device authorization. Never serialize OAuth credentials here.
use crate::ids::WorkerId;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Authenticated worker availability or progress on one owner request.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// Must match the agent registration.
    pub worker_id: WorkerId,
    /// Phase of local authorization.
    pub state: Phase,
    /// Required for verification and terminal outcomes only.
    pub request_id: Option<Uuid>,
    /// Short human-entered device code, only during verification.
    pub code: Option<String>,
}

/// The first two states are idle polls. A request never carries a URL or command.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Worker has an active connection.
    Idle,
    /// Human authorization is required.
    Required,
    /// Waiting for the user to enter the device code.
    Verifying,
    /// The new connection was saved and resolved.
    Connected,
    /// The provider declined the attempt or it timed out.
    Failed,
}

/// Server reply. None means that no attempt should be running.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Directive {
    /// A single opaque, short-lived owner request.
    pub request_id: Option<Uuid>,
}

/// Reject URLs, prose, control characters and token-shaped strings.
#[must_use]
pub fn device_code(value: &str) -> bool {
    (6..=16).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
        && value.bytes().filter(u8::is_ascii_alphanumeric).count() >= 6
}
