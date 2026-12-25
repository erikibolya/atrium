//! Token scope grammar and baseline scope catalog.
//!
//! A scope is `<resource>:<action>` or `<resource>:*` with lowercase `snake_case` segments. The
//! catalog follows the normative baseline in `docs/CONTRACTS.md` §3.2 and adds the additive v1
//! scopes required by the P1/P2 routes (`events:read` and the granular worker scopes). New scopes
//! are additive in v1; validation rejects malformed syntax everywhere and the server checks
//! catalog membership for token creation.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

/// Pattern accepted for a syntactically valid scope string.
pub const SCOPE_PATTERN: &str = r"^[a-z][a-z0-9_]*:(\*|[a-z][a-z0-9_]*)$";

/// Baseline scope catalog for v1 tokens.
///
/// Projects/tasks use singular resources (`project`, `task`); runs/evidence, knowledge, design,
/// capture, operations and worker scopes follow `docs/CONTRACTS.md` §3.2. `events:read` and the
/// granular worker scopes (`worker:heartbeat`, `worker:lease`, `worker:events`, `worker:result`,
/// `worker:event`, `worker:execute`) are additive v1 scopes needed by the P1/P2 routes.
pub const SCOPE_CATALOG: &[&str] = &[
    "acceptance:verify",
    "artifact:read",
    "artifact:write",
    "audit:read",
    "capture:read",
    "capture:write",
    "design:decide",
    "design:read",
    "design:write",
    "environment:approve",
    "environment:deploy",
    "environment:manage",
    "environment:read",
    "events:read",
    "knowledge:propose",
    "knowledge:read",
    "ops:action",
    "ops:admin",
    "ops:read",
    "project:read",
    "project:write",
    "run:cancel",
    "run:read",
    "run:write",
    "task:queue",
    "task:read",
    "task:review",
    "task:write",
    "token:manage",
    "worker:claim",
    "worker:event",
    "worker:events",
    "worker:execute",
    "worker:heartbeat",
    "worker:lease",
    "worker:register",
    "worker:result",
    "worker:update",
];

/// Subset of scopes allowed for agent tokens (worker protocol routes only).
pub const WORKER_SCOPE_CATALOG: &[&str] = &[
    "worker:claim",
    "worker:event",
    "worker:events",
    "worker:execute",
    "worker:heartbeat",
    "worker:lease",
    "worker:register",
    "worker:result",
    "worker:update",
];

/// Error returned when parsing a token scope fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScopeError {
    /// The scope does not match `<resource>:<action>` or `<resource>:*`.
    InvalidSyntax,
}

impl fmt::Display for ScopeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("scope must match <resource>:<action> or <resource>:*")
    }
}

impl std::error::Error for ScopeError {}

/// Validated token scope string.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Scope(String);

impl Scope {
    /// Parses and validates a scope string.
    ///
    /// # Errors
    ///
    /// Returns [`ScopeError::InvalidSyntax`] when the grammar is invalid.
    pub fn parse(value: &str) -> Result<Self, ScopeError> {
        let Some((resource, action)) = value.split_once(':') else {
            return Err(ScopeError::InvalidSyntax);
        };
        let valid_segment = |segment: &str| {
            let mut characters = segment.bytes();
            let Some(first) = characters.next() else {
                return false;
            };
            first.is_ascii_lowercase()
                && characters
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        };
        let valid_action = action == "*" || valid_segment(action);
        if valid_segment(resource) && valid_action && !value[resource.len() + 1..].contains(':') {
            Ok(Self(value.to_owned()))
        } else {
            Err(ScopeError::InvalidSyntax)
        }
    }

    /// Returns the scope string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the resource segment before the colon.
    #[must_use]
    pub fn resource(&self) -> &str {
        self.0
            .split_once(':')
            .map_or(&self.0, |(resource, _)| resource)
    }

    /// Returns the action segment after the colon (`*` for a wildcard scope).
    #[must_use]
    pub fn action(&self) -> &str {
        self.0.split_once(':').map_or("", |(_, action)| action)
    }

    /// True when this scope is part of the baseline catalog.
    #[must_use]
    pub fn is_known(&self) -> bool {
        is_known_scope(self)
    }

    /// True when this scope is a worker-route scope.
    #[must_use]
    pub fn is_worker(&self) -> bool {
        is_worker_scope(self)
    }

    /// True when this scope can authorize a mutation (anything other than `<resource>:read`).
    #[must_use]
    pub fn is_mutating(&self) -> bool {
        !matches!(self.action(), "read")
    }
}

/// Accept catalog entries and wildcards except for the dedicated verifier credential.
#[must_use]
pub fn is_known_scope_str(scope: &str) -> bool {
    if SCOPE_CATALOG.contains(&scope) {
        return true;
    }
    if let Some(resource) = scope.strip_suffix(":*") {
        if resource == "acceptance" {
            return false;
        }
        let prefix = format!("{resource}:");
        return SCOPE_CATALOG
            .iter()
            .any(|known| known.starts_with(prefix.as_str()));
    }
    false
}

/// Returns true when `scope` is present in the baseline catalog.
#[must_use]
pub fn is_known_scope(scope: &Scope) -> bool {
    is_known_scope_str(scope.as_str())
}

/// Returns true when `scope` is allowed on an agent token (worker routes only).
#[must_use]
pub fn is_worker_scope(scope: &Scope) -> bool {
    WORKER_SCOPE_CATALOG.contains(&scope.as_str())
        || (scope.resource() == "worker" && scope.action() == "*")
}

impl fmt::Display for Scope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for Scope {
    type Err = ScopeError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for Scope {
    type Error = ScopeError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<Scope> for String {
    fn from(value: Scope) -> Self {
        value.0
    }
}

impl JsonSchema for Scope {
    fn schema_name() -> Cow<'static, str> {
        "Scope".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::Scope").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": SCOPE_PATTERN,
            "description": "Token scope in <resource>:<action> or <resource>:* form.",
        })
    }
}
