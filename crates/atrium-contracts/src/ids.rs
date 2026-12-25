//! Wire identifier and content-hash newtypes.
//!
//! Most durable entity identifiers use canonical lowercase hyphenated `UUIDv7` strings.
//! PostgreSQL also generates `UUIDv4` identifiers for bootstrap agents and roles; team IDs
//! retain their legacy UUID format. Content hashes use the content-addressed `sha256:<hex>` form.
//!
//! [`ProjectId`], [`TaskId`] and [`RunId`] convert explicitly to and from their `atrium-core`
//! counterparts; core stays free of wire/schema concerns while values stay type-safe at the
//! boundary.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use uuid::{Uuid, Variant};

/// Canonical lowercase hyphenated `UUIDv7` pattern used in JSON Schema exports.
pub const UUID_V7_PATTERN: &str =
    r"^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$";

const ROSTER_UUID_PATTERN: &str =
    r"^[0-9a-f]{8}-[0-9a-f]{4}-[47][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$";

/// Pattern for prefixed SHA-256 content hashes.
pub const SHA256_PATTERN: &str = r"^sha256:[0-9a-f]{64}$";

/// Error returned when parsing a wire identifier or hash fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WireIdError {
    /// The string is not a 36-character canonical hyphenated UUID.
    InvalidFormat,
    /// The UUID is not version 7.
    NotUuidV7,
    /// The UUID does not use the RFC 4122 variant.
    InvalidVariant,
    /// A content hash is not `sha256:` followed by 64 lowercase hex digits.
    InvalidSha256,
    /// A request correlation id is empty, too long or contains disallowed characters.
    InvalidRequestId,
}

impl fmt::Display for WireIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidFormat => "identifier must be a canonical lowercase hyphenated UUID",
            Self::NotUuidV7 => "identifier must be a UUIDv7",
            Self::InvalidVariant => "identifier must use the RFC 4122 variant",
            Self::InvalidSha256 => {
                "hash must be sha256: followed by 64 lowercase hexadecimal characters"
            }
            Self::InvalidRequestId => "request id must be 1..=128 printable identifier characters",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for WireIdError {}

/// Returns true when `value` is a canonical lowercase hyphenated `UUIDv7` string.
#[must_use]
pub fn is_canonical_uuid_v7(value: &str) -> bool {
    if value.len() != 36 {
        return false;
    }
    let bytes = value.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        let is_hyphen_position = matches!(index, 8 | 13 | 18 | 23);
        if is_hyphen_position {
            if *byte != b'-' {
                return false;
            }
        } else if !matches!(*byte, b'0'..=b'9' | b'a'..=b'f') {
            return false;
        }
    }
    if bytes[14] != b'7' || !matches!(bytes[19], b'8' | b'9' | b'a' | b'b') {
        return false;
    }
    Uuid::parse_str(value).is_ok()
}

fn parse_uuid_v7(value: &str) -> Result<Uuid, WireIdError> {
    if !is_canonical_uuid_v7(value) {
        // Distinguish a well-formed non-v7 UUID from malformed text for better diagnostics.
        if let Ok(uuid) = Uuid::parse_str(value) {
            if uuid.get_version_num() != 7 {
                return Err(WireIdError::NotUuidV7);
            }
            if uuid.get_variant() != Variant::RFC4122 {
                return Err(WireIdError::InvalidVariant);
            }
        }
        return Err(WireIdError::InvalidFormat);
    }
    let uuid = Uuid::parse_str(value).map_err(|_| WireIdError::InvalidFormat)?;
    if uuid.get_variant() != Variant::RFC4122 {
        return Err(WireIdError::InvalidVariant);
    }
    Ok(uuid)
}

fn parse_roster_uuid(value: &str) -> Result<Uuid, WireIdError> {
    let uuid = Uuid::parse_str(value).map_err(|_| WireIdError::InvalidFormat)?;
    if !matches!(uuid.get_version_num(), 4 | 7) || value != uuid.hyphenated().to_string() {
        return Err(WireIdError::InvalidFormat);
    }
    if uuid.get_variant() != Variant::RFC4122 {
        return Err(WireIdError::InvalidVariant);
    }
    Ok(uuid)
}

macro_rules! define_id {
    ($(#[$meta:meta])* $name:ident, $doc:literal) => {
        define_id!($(#[$meta])* $name, $doc, parse_uuid_v7, UUID_V7_PATTERN, "UUIDv7");
    };
    ($(#[$meta:meta])* $name:ident, $doc:literal, roster) => {
        define_id!($(#[$meta])* $name, $doc, parse_roster_uuid, ROSTER_UUID_PATTERN, "UUIDv4 or UUIDv7");
    };
    ($(#[$meta:meta])* $name:ident, $doc:literal, $parse:ident, $pattern:ident, $versions:literal) => {
        $(#[$meta])*
        #[doc = $doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(Uuid);

        impl $name {
            #[doc = concat!("Creates a ", $doc, " from a UUID value.")]
            ///
            /// Callers supply a typed UUID with a supported version; this constructor
            /// does not re-validate it.
            #[must_use]
            pub const fn from_uuid(value: Uuid) -> Self {
                Self(value)
            }

            /// Creates the identifier from a UUID; alias of [`Self::from_uuid`].
            #[must_use]
            pub const fn new(value: Uuid) -> Self {
                Self(value)
            }

            /// Returns the underlying UUID.
            #[must_use]
            pub const fn as_uuid(self) -> Uuid {
                self.0
            }

            #[doc = concat!("Parses a canonical lowercase hyphenated ", $versions, " string.")]
            ///
            /// # Errors
            ///
            /// Returns [`WireIdError`] for an unsupported version or malformed text.
            pub fn parse(value: &str) -> Result<Self, WireIdError> {
                $parse(value).map(Self)
            }
        }

        impl From<Uuid> for $name {
            fn from(value: Uuid) -> Self {
                Self(value)
            }
        }

        impl From<$name> for Uuid {
            fn from(value: $name) -> Self {
                value.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(formatter, "{}", self.0.hyphenated())
            }
        }

        impl FromStr for $name {
            type Err = WireIdError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::parse(value)
            }
        }

        impl TryFrom<String> for $name {
            type Error = WireIdError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::parse(&value)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.to_string()
            }
        }

        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }

            fn schema_id() -> Cow<'static, str> {
                concat!(module_path!(), "::", stringify!($name)).into()
            }

            fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
                json_schema!({
                    "type": "string",
                    "format": "uuid",
                    "pattern": $pattern,
                    "description": concat!($versions, " string identifier (", $doc, ")"),
                })
            }
        }
    };
}

define_id!(
    /// Stable identifier of a project.
    ProjectId,
    "project id"
);
define_id!(
    /// Immutable version of the original request and acceptance checks.
    AcceptanceVersion,
    "acceptance version"
);
define_id!(
    /// Stable identifier of a task or goal task.
    TaskId,
    "task id"
);
define_id!(
    /// Stable identifier of one bounded design live-preview session.
    LivePreviewSessionId,
    "live preview session id"
);
define_id!(
    /// Stable identifier of one temporary externalist boost.
    TemporaryAgentBoostId,
    "temporary agent boost id"
);
define_id!(
    /// Stable identifier of one temporary externalist agent.
    TemporaryAgentId,
    "temporary agent id"
);
/// Stable identifier of a project team.
///
/// Team rows predate the `UUIDv7` convention (project bootstrap uses `gen_random_uuid()`), so this
/// wire id accepts any canonical hyphenated UUID while still serializing as a string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TeamId(Uuid);

impl TeamId {
    /// Creates a team id from a UUID value.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// Creates a team id from a UUID value.
    #[must_use]
    pub const fn new(value: Uuid) -> Self {
        Self(value)
    }

    /// Returns the underlying UUID.
    #[must_use]
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }

    /// Parses a canonical hyphenated UUID string.
    ///
    /// # Errors
    ///
    /// Returns [`WireIdError::InvalidFormat`] when the string is not a canonical UUID.
    pub fn parse(value: &str) -> Result<Self, WireIdError> {
        Uuid::parse_str(value)
            .map(Self)
            .map_err(|_| WireIdError::InvalidFormat)
    }
}

impl From<Uuid> for TeamId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl From<TeamId> for Uuid {
    fn from(value: TeamId) -> Self {
        value.0
    }
}

impl fmt::Display for TeamId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0.hyphenated())
    }
}

impl FromStr for TeamId {
    type Err = WireIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for TeamId {
    type Error = WireIdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<TeamId> for String {
    fn from(value: TeamId) -> Self {
        value.to_string()
    }
}

impl JsonSchema for TeamId {
    fn schema_name() -> Cow<'static, str> {
        "TeamId".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::TeamId").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "format": "uuid",
            "description": "Canonical hyphenated UUID string identifier (team id).",
        })
    }
}
define_id!(
    /// Stable identifier of one run attempt.
    RunId,
    "run id"
);
define_id!(
    /// Stable identifier of one audit request created through the audit request API.
    AuditRequestId,
    "audit request id"
);
define_id!(
    /// Stable identifier of one task-scoped remediation chat conversation.
    RemediationChatId,
    "remediation chat id"
);
define_id!(
    /// Stable identifier of one persisted remediation chat message.
    RemediationChatMessageId,
    "remediation chat message id"
);
define_id!(
    /// Stable identifier of a user account.
    AccountId,
    "account id"
);
define_id!(
    /// Stable identifier of an authenticated browser session.
    SessionId,
    "session id"
);
define_id!(
    /// Stable identifier of an invite.
    InviteId,
    "invite id"
);
define_id!(
    /// Stable identifier of an admin-issued password reset record.
    PasswordResetId,
    "password reset id"
);
define_id!(
    /// Stable identifier of a personal access token metadata row.
    PatId,
    "personal access token id"
);
define_id!(
    /// Stable identifier of an agent token metadata row.
    AgentTokenId,
    "agent token id"
);
define_id!(
    /// Stable identifier of a project-scoped role definition.
    RoleId,
    "role id",
    roster
);
define_id!(
    /// Stable identifier of a project-scoped agent instance record.
    AgentInstanceId,
    "agent instance id",
    roster
);
define_id!(
    /// Stable identifier of a registered worker.
    WorkerId,
    "worker id"
);
define_id!(
    /// Stable identifier of a worker command.
    CommandId,
    "command id"
);
define_id!(
    /// Stable identifier of a worker lease.
    LeaseId,
    "lease id"
);
define_id!(
    /// Stable identifier of an append-only realtime/domain event.
    EventId,
    "event id"
);
define_id!(
    /// Stable identifier of an audit event.
    AuditEventId,
    "audit event id"
);
define_id!(
    /// Stable identifier of an artifact metadata row.
    ArtifactId,
    "artifact id"
);
define_id!(
    /// Stable identifier of a visual capture.
    CaptureId,
    "capture id"
);
define_id!(
    /// Stable identifier of an annotation inside a visual capture.
    AnnotationId,
    "annotation id"
);
define_id!(
    /// Stable identifier of a visual round.
    RoundId,
    "visual round id"
);
define_id!(
    /// Stable identifier of a review decision.
    ReviewDecisionId,
    "review decision id"
);
define_id!(
    /// Stable identifier of a design study.
    DesignStudyId,
    "design study id"
);
define_id!(
    /// Stable identifier of a design variant.
    DesignVariantId,
    "design variant id"
);
define_id!(
    /// Stable identifier of a design decision.
    DesignDecisionId,
    "design decision id"
);
define_id!(
    /// Stable identifier of a knowledge document proposal or active revision.
    KnowledgeDocumentId,
    "knowledge document id"
);
define_id!(
    /// Stable identifier of a renderer request.
    RenderRequestId,
    "renderer request id"
);
define_id!(
    /// Stable identifier of a scheduled autonomy session.
    AutonomySessionId,
    "autonomy session id"
);
define_id!(
    /// Stable identifier of an autonomy proposal.
    AutonomyProposalId,
    "autonomy proposal id"
);

impl From<atrium_core::ProjectId> for ProjectId {
    fn from(value: atrium_core::ProjectId) -> Self {
        Self::from_uuid(value.as_uuid())
    }
}

impl From<ProjectId> for atrium_core::ProjectId {
    fn from(value: ProjectId) -> Self {
        Self::new(value.as_uuid())
    }
}

impl From<atrium_core::TaskId> for TaskId {
    fn from(value: atrium_core::TaskId) -> Self {
        Self::from_uuid(value.as_uuid())
    }
}

impl From<TaskId> for atrium_core::TaskId {
    fn from(value: TaskId) -> Self {
        Self::new(value.as_uuid())
    }
}

impl From<atrium_core::RunId> for RunId {
    fn from(value: atrium_core::RunId) -> Self {
        Self::from_uuid(value.as_uuid())
    }
}

impl From<RunId> for atrium_core::RunId {
    fn from(value: RunId) -> Self {
        Self::new(value.as_uuid())
    }
}

/// Content-addressed SHA-256 hash in the canonical `sha256:<64 lowercase hex>` form.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Sha256Hash(String);

impl Sha256Hash {
    /// Parses a `sha256:<64 lowercase hex>` content hash.
    ///
    /// # Errors
    ///
    /// Returns [`WireIdError::InvalidSha256`] when the format is invalid.
    pub fn parse(value: &str) -> Result<Self, WireIdError> {
        let Some(hex) = value.strip_prefix("sha256:") else {
            return Err(WireIdError::InvalidSha256);
        };
        if hex.len() != 64
            || !hex
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(WireIdError::InvalidSha256);
        }
        Ok(Self(value.to_owned()))
    }

    /// Returns the hash as its canonical string including the `sha256:` prefix.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the 64 lowercase hex digits without the `sha256:` prefix.
    #[must_use]
    pub fn hex(&self) -> &str {
        self.0.strip_prefix("sha256:").unwrap_or(&self.0)
    }
}

impl fmt::Display for Sha256Hash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for Sha256Hash {
    type Err = WireIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for Sha256Hash {
    type Error = WireIdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<Sha256Hash> for String {
    fn from(value: Sha256Hash) -> Self {
        value.0
    }
}

impl JsonSchema for Sha256Hash {
    fn schema_name() -> Cow<'static, str> {
        "Sha256Hash".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::Sha256Hash").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": SHA256_PATTERN,
            "description": "Content hash formatted as sha256:<64 lowercase hex>.",
        })
    }
}

/// Correlation id echoed in error envelopes and the `X-Request-Id` response header.
///
/// Client-supplied request ids are accepted when they are 1..=128 ASCII identifier characters;
/// the server otherwise generates a `UUIDv7` string.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RequestId(String);

impl RequestId {
    /// Validates and wraps a request correlation id.
    ///
    /// # Errors
    ///
    /// Returns [`WireIdError::InvalidRequestId`] when the value is empty, over 128 bytes or
    /// contains characters outside `[A-Za-z0-9._:-]`.
    pub fn parse(value: &str) -> Result<Self, WireIdError> {
        let valid = !value.is_empty()
            && value.len() <= 128
            && value.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-')
            });
        if valid {
            Ok(Self(value.to_owned()))
        } else {
            Err(WireIdError::InvalidRequestId)
        }
    }

    /// Creates a request id from a `UUIDv7` string.
    #[must_use]
    pub fn from_uuid(value: Uuid) -> Self {
        Self(value.hyphenated().to_string())
    }

    /// Returns the request id string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RequestId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for RequestId {
    type Err = WireIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for RequestId {
    type Error = WireIdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<RequestId> for String {
    fn from(value: RequestId) -> Self {
        value.0
    }
}

impl JsonSchema for RequestId {
    fn schema_name() -> Cow<'static, str> {
        "RequestId".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::RequestId").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "minLength": 1,
            "maxLength": 128,
            "pattern": r"^[A-Za-z0-9._:-]{1,128}$",
            "description": "Request correlation id matching the X-Request-Id header.",
        })
    }
}
