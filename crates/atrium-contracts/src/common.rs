//! Shared envelopes, actor descriptors, pagination and protocol header constants.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::time::Timestamp;
use crate::validation::ValidationIssue;

/// JSON object used for open-ended settings/config/metadata maps.
pub type Metadata = serde_json::Map<String, serde_json::Value>;

/// Header carrying the request correlation id and matching `error.request_id`.
pub const HEADER_REQUEST_ID: &str = "X-Request-Id";
/// Header carrying an idempotency key (`UUIDv7` recommended).
pub const HEADER_IDEMPOTENCY_KEY: &str = "Idempotency-Key";
/// Header carrying optimistic concurrency `W/"<revision>"`.
pub const HEADER_IF_MATCH: &str = "If-Match";
/// Header used by SSE clients to resume after a sequence number.
pub const HEADER_LAST_EVENT_ID: &str = "Last-Event-ID";
/// Response header carrying the stream head sequence number.
pub const HEADER_STREAM_SEQ: &str = "X-Atrium-Stream-Seq";
/// Header carrying `Retry-After` seconds on 429/503 responses.
pub const HEADER_RETRY_AFTER: &str = "Retry-After";
/// Header carrying the worker/renderer protocol major version.
pub const HEADER_ATRIUM_PROTOCOL: &str = "X-Atrium-Protocol";
/// Header carrying the double-submit CSRF token on cookie-authenticated mutations.
pub const HEADER_CSRF_TOKEN: &str = "X-CSRF-Token";
/// Response header marking an idempotent replay.
pub const HEADER_IDEMPOTENT_REPLAY: &str = "X-Atrium-Idempotent-Replay";
/// Response header carrying the Bearer challenge on 401.
pub const HEADER_WWW_AUTHENTICATE: &str = "WWW-Authenticate";
/// Name of the opaque session cookie.
pub const COOKIE_SESSION: &str = "atrium_session";
/// Name of the non-`HttpOnly` double-submit CSRF cookie.
pub const COOKIE_CSRF: &str = "atrium_csrf";

/// Default page size for cursor-paginated collections.
pub const DEFAULT_PAGE_LIMIT: u32 = 50;
/// Maximum allowed page size for cursor-paginated collections.
pub const MAX_PAGE_LIMIT: u32 = 200;

/// Deserializes a PATCH nullable field so missing (`None`) differs from explicit `null`
/// (`Some(None)`) and a value (`Some(Some(value))`). Use with `#[serde(default)]` on
/// `Option<Option<T>>` fields.
///
/// # Errors
///
/// Returns the underlying deserializer error when the value has the wrong type.
pub fn deserialize_double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Returns the `W/"<revision>"` weak `ETag` value for a resource revision.
#[must_use]
pub fn weak_etag(revision: u64) -> String {
    format!("W/\"{revision}\"")
}

/// Kind of authenticated or system actor recorded on events and audit rows.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    /// Human user account (session or PAT).
    User,
    /// Agent identity acting through an agent token or run.
    Agent,
    /// Registered worker executing a command.
    Worker,
    /// Server/system automation.
    System,
}

impl ActorKind {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Agent => "agent",
            Self::Worker => "worker",
            Self::System => "system",
        }
    }
}

impl fmt::Display for ActorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Actor descriptor attached to event envelopes and audit read models.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ActorRef {
    /// Actor kind.
    pub kind: ActorKind,
    /// Actor id (entity UUID string for user/agent/worker; a stable label such as `system`).
    #[schemars(length(min = 1, max = 128))]
    pub id: String,
}

impl ActorRef {
    /// Creates an actor descriptor.
    #[must_use]
    pub fn new(kind: ActorKind, id: impl Into<String>) -> Self {
        Self {
            kind,
            id: id.into(),
        }
    }

    /// Creates a user actor descriptor.
    #[must_use]
    pub fn user(id: impl Into<String>) -> Self {
        Self::new(ActorKind::User, id)
    }

    /// Creates an agent actor descriptor.
    #[must_use]
    pub fn agent(id: impl Into<String>) -> Self {
        Self::new(ActorKind::Agent, id)
    }

    /// Creates a worker actor descriptor.
    #[must_use]
    pub fn worker(id: impl Into<String>) -> Self {
        Self::new(ActorKind::Worker, id)
    }

    /// Creates a system actor descriptor.
    #[must_use]
    pub fn system(label: impl Into<String>) -> Self {
        Self::new(ActorKind::System, label)
    }
}

/// Query parameters shared by cursor-paginated collection endpoints.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PageQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque keyset cursor returned as `next_cursor` by a previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

impl PageQuery {
    /// Returns the effective page size, applying the default and rejecting out-of-range values.
    ///
    /// # Errors
    ///
    /// Returns a validation issue when `limit` is outside `1..=200`.
    pub fn effective_limit(&self) -> Result<u32, ValidationIssue> {
        match self.limit {
            None => Ok(DEFAULT_PAGE_LIMIT),
            Some(limit) if (1..=MAX_PAGE_LIMIT).contains(&limit) => Ok(limit),
            Some(_) => Err(ValidationIssue::query(
                "/limit",
                "out_of_range",
                format!("Must be between 1 and {MAX_PAGE_LIMIT}."),
            )),
        }
    }
}

/// Cursor-paginated response envelope.
///
/// `next_cursor` is present if and only if `has_more` is true. Cursors are opaque base64url
/// versioned keyset positions bound to the endpoint, filter and sort.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CursorPage<T> {
    /// Items in the requested sort order.
    pub items: Vec<T>,
    /// Opaque cursor for the next page; omitted when there are no more items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// True when more items exist beyond this page.
    pub has_more: bool,
}

impl<T> Default for CursorPage<T> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<T> CursorPage<T> {
    /// Creates an empty final page.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            items: Vec::new(),
            next_cursor: None,
            has_more: false,
        }
    }

    /// Creates a page and derives `has_more` from `next_cursor`.
    #[must_use]
    pub fn new(items: Vec<T>, next_cursor: Option<String>) -> Self {
        Self {
            items,
            has_more: next_cursor.is_some(),
            next_cursor,
        }
    }

    /// Creates a final page with no further cursor.
    #[must_use]
    pub fn from_items(items: Vec<T>) -> Self {
        Self::new(items, None)
    }
}

/// Usage/cost accounting carried by run evidence and worker results.
///
/// Monetary values use integer micro-units (`cost_micros`) rather than floating-point money.
/// Unreported values use zero for compatibility. On run views consult `usage_status`
/// to distinguish a complete count, a reported subtotal and an unknown amount.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TokenUsage {
    /// Input/prompt tokens reported by the runtime (0 when unavailable).
    pub input_tokens: u64,
    /// Output/completion tokens reported by the runtime (0 when unavailable).
    pub output_tokens: u64,
    /// Monetary cost in integer micro-units.
    pub cost_micros: u64,
}

/// Generic snapshot envelope pairing authoritative data with a stream sequence.
///
/// Snapshot recovery stores `as_of_seq`, opens SSE with `Last-Event-ID: as_of_seq` (or a WS
/// subscription with `last_seq`), buffers live events until the snapshot applies and drops events
/// with `seq <= as_of_seq`. REST remains authoritative; events are applied idempotently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SnapshotEnvelope<T> {
    /// Authoritative snapshot data.
    pub data: T,
    /// Stream sequence the snapshot reflects, used as the resume cursor.
    pub as_of_seq: u64,
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
}
