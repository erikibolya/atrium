//! Typed audit actor, outcome, target and record builders.
//!
//! Records are pure data. Redaction and persistence happen in
//! [`crate::audit::repository::AuditRepository`], so every path into `audit_events` applies the
//! same secret-removal rules.

use std::fmt;

use serde_json::{Map, Value};
use uuid::Uuid;

use crate::audit::actions::AuditAction;

/// Kind of actor recorded on an audit event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuditActorType {
    /// Human account acting through a session or personal access token.
    User,
    /// Agent identity acting through an agent token or automated agent record.
    Agent,
    /// Registered worker acting through a worker/agent token.
    Worker,
    /// Server-side automation with no authenticated principal.
    System,
    /// Unauthenticated request (for example a failed login for an unknown email).
    Anonymous,
}

impl AuditActorType {
    /// Returns the `snake_case` database value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Agent => "agent",
            Self::Worker => "worker",
            Self::System => "system",
            Self::Anonymous => "anonymous",
        }
    }

    /// Parses a database value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "user" => Some(Self::User),
            "agent" => Some(Self::Agent),
            "worker" => Some(Self::Worker),
            "system" => Some(Self::System),
            "anonymous" => Some(Self::Anonymous),
            _ => None,
        }
    }
}

impl fmt::Display for AuditActorType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Outcome recorded for an audited action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuditOutcome {
    /// The action completed successfully.
    Success,
    /// The action failed for an authentication or runtime reason.
    Failure,
    /// The action was rejected by authorization, CSRF or scope enforcement.
    Denied,
}

impl AuditOutcome {
    /// Returns the `snake_case` database value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failure => "failure",
            Self::Denied => "denied",
        }
    }

    /// Parses a database value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "success" => Some(Self::Success),
            "failure" => Some(Self::Failure),
            "denied" => Some(Self::Denied),
            _ => None,
        }
    }
}

impl fmt::Display for AuditOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Typed actor identity recorded on an audit event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditActor {
    actor_type: AuditActorType,
    actor_id: Option<Uuid>,
    account_id: Option<Uuid>,
    token_id: Option<Uuid>,
}

impl AuditActor {
    /// Creates an actor of the given type with no ids attached.
    #[must_use]
    pub const fn new(actor_type: AuditActorType) -> Self {
        Self {
            actor_type,
            actor_id: None,
            account_id: None,
            token_id: None,
        }
    }

    /// Creates a human user actor for an account (session authentication).
    #[must_use]
    pub const fn user(account_id: Uuid) -> Self {
        Self {
            actor_type: AuditActorType::User,
            actor_id: Some(account_id),
            account_id: Some(account_id),
            token_id: None,
        }
    }

    /// Creates an agent actor with an agent identity id.
    #[must_use]
    pub const fn agent(agent_id: Uuid) -> Self {
        Self {
            actor_type: AuditActorType::Agent,
            actor_id: Some(agent_id),
            account_id: None,
            token_id: None,
        }
    }

    /// Creates an agent actor identified only by its agent token id.
    #[must_use]
    pub const fn agent_token(token_id: Uuid) -> Self {
        Self {
            actor_type: AuditActorType::Agent,
            actor_id: None,
            account_id: None,
            token_id: Some(token_id),
        }
    }

    /// Creates a registered worker actor.
    #[must_use]
    pub const fn worker(worker_id: Uuid) -> Self {
        Self {
            actor_type: AuditActorType::Worker,
            actor_id: Some(worker_id),
            account_id: None,
            token_id: None,
        }
    }

    /// Creates a system actor (no authenticated principal).
    #[must_use]
    pub const fn system() -> Self {
        Self::new(AuditActorType::System)
    }

    /// Creates an anonymous actor for unauthenticated requests.
    #[must_use]
    pub const fn anonymous() -> Self {
        Self::new(AuditActorType::Anonymous)
    }

    /// Sets the actor entity id.
    #[must_use]
    pub const fn with_actor_id(mut self, actor_id: Uuid) -> Self {
        self.actor_id = Some(actor_id);
        self
    }

    /// Sets the owning account id (for example the account behind a personal access token).
    #[must_use]
    pub const fn with_account_id(mut self, account_id: Uuid) -> Self {
        self.account_id = Some(account_id);
        self
    }

    /// Sets the token id used for authentication (never the token secret).
    #[must_use]
    pub const fn with_token_id(mut self, token_id: Uuid) -> Self {
        self.token_id = Some(token_id);
        self
    }

    /// Returns the actor kind.
    #[must_use]
    pub const fn actor_type(&self) -> AuditActorType {
        self.actor_type
    }

    /// Returns the actor entity id, if any.
    #[must_use]
    pub const fn actor_id(&self) -> Option<Uuid> {
        self.actor_id
    }

    /// Returns the account id, if any.
    #[must_use]
    pub const fn account_id(&self) -> Option<Uuid> {
        self.account_id
    }

    /// Returns the token id, if any (never a secret).
    #[must_use]
    pub const fn token_id(&self) -> Option<Uuid> {
        self.token_id
    }
}

/// Target entity of an audited action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditTarget {
    target_type: String,
    target_id: Uuid,
}

impl AuditTarget {
    /// Creates a target descriptor.
    ///
    /// The repository validates that `target_type` is non-blank before persistence.
    #[must_use]
    pub fn new(target_type: impl Into<String>, target_id: Uuid) -> Self {
        Self {
            target_type: target_type.into(),
            target_id,
        }
    }

    /// Returns the target kind (for example `account`, `project`, `token`).
    #[must_use]
    pub fn target_type(&self) -> &str {
        &self.target_type
    }

    /// Returns the target entity id.
    #[must_use]
    pub const fn target_id(&self) -> Uuid {
        self.target_id
    }
}

/// Audit event to be persisted by [`crate::audit::repository::AuditRepository`].
///
/// Metadata is an arbitrary JSON value at build time; the repository requires it to be a JSON
/// object and recursively redacts it before insert. `Debug` never prints metadata, IP addresses
/// or user agents.
#[derive(Clone, PartialEq)]
pub struct AuditRecord {
    actor: AuditActor,
    action: String,
    outcome: AuditOutcome,
    project_id: Option<Uuid>,
    target: Option<AuditTarget>,
    request_id: Option<Uuid>,
    metadata: Value,
    ip_address: Option<String>,
    user_agent: Option<String>,
}

impl AuditRecord {
    /// Creates a record for a catalog action with a default `success` outcome and empty metadata.
    #[must_use]
    pub fn new(actor: AuditActor, action: AuditAction) -> Self {
        Self {
            actor,
            action: action.as_str().to_owned(),
            outcome: AuditOutcome::Success,
            project_id: None,
            target: None,
            request_id: None,
            metadata: Value::Object(Map::new()),
            ip_address: None,
            user_agent: None,
        }
    }

    /// Creates a record for an additive or custom action key.
    ///
    /// Custom keys are validated and redacted by the repository before persistence.
    #[must_use]
    pub fn custom(actor: AuditActor, action: impl Into<String>) -> Self {
        Self {
            actor,
            action: action.into(),
            outcome: AuditOutcome::Success,
            project_id: None,
            target: None,
            request_id: None,
            metadata: Value::Object(Map::new()),
            ip_address: None,
            user_agent: None,
        }
    }

    /// Sets the outcome.
    #[must_use]
    pub const fn with_outcome(mut self, outcome: AuditOutcome) -> Self {
        self.outcome = outcome;
        self
    }

    /// Associates the event with a project.
    #[must_use]
    pub const fn with_project_id(mut self, project_id: Uuid) -> Self {
        self.project_id = Some(project_id);
        self
    }

    /// Attaches a target descriptor.
    #[must_use]
    pub fn with_target(mut self, target: AuditTarget) -> Self {
        self.target = Some(target);
        self
    }

    /// Attaches a target from kind and id.
    #[must_use]
    pub fn with_target_ref(mut self, target_type: impl Into<String>, target_id: Uuid) -> Self {
        self.target = Some(AuditTarget::new(target_type, target_id));
        self
    }

    /// Sets the request correlation id.
    #[must_use]
    pub const fn with_request_id(mut self, request_id: Uuid) -> Self {
        self.request_id = Some(request_id);
        self
    }

    /// Sets the metadata value (must be a JSON object when recorded).
    #[must_use]
    pub fn with_metadata(mut self, metadata: Value) -> Self {
        self.metadata = metadata;
        self
    }

    /// Inserts or replaces one metadata field.
    #[must_use]
    pub fn with_metadata_field(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        if !self.metadata.is_object() {
            self.metadata = Value::Object(Map::new());
        }
        if let Value::Object(map) = &mut self.metadata {
            map.insert(key.into(), value.into());
        }
        self
    }

    /// Inserts or replaces the `details` metadata object.
    #[must_use]
    pub fn with_details(self, details: impl Into<Value>) -> Self {
        self.with_metadata_field("details", details)
    }

    /// Sets the optional client IP address; redacted and bounded before persistence.
    #[must_use]
    pub fn with_ip_address(mut self, ip_address: impl Into<String>) -> Self {
        self.ip_address = Some(ip_address.into());
        self
    }

    /// Sets the optional client user agent; redacted and bounded before persistence.
    #[must_use]
    pub fn with_user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = Some(user_agent.into());
        self
    }

    /// Returns the actor.
    #[must_use]
    pub const fn actor(&self) -> &AuditActor {
        &self.actor
    }

    /// Returns the action key.
    #[must_use]
    pub fn action(&self) -> &str {
        &self.action
    }

    /// Returns the outcome.
    #[must_use]
    pub const fn outcome(&self) -> AuditOutcome {
        self.outcome
    }

    /// Returns the project id, if any.
    #[must_use]
    pub const fn project_id(&self) -> Option<Uuid> {
        self.project_id
    }

    /// Returns the target, if any.
    #[must_use]
    pub const fn target(&self) -> Option<&AuditTarget> {
        self.target.as_ref()
    }

    /// Returns the request id, if any.
    #[must_use]
    pub const fn request_id(&self) -> Option<Uuid> {
        self.request_id
    }

    /// Returns the unredacted metadata value as supplied by the caller.
    #[must_use]
    pub const fn metadata(&self) -> &Value {
        &self.metadata
    }

    /// Returns the client IP address as supplied by the caller.
    #[must_use]
    pub fn ip_address(&self) -> Option<&str> {
        self.ip_address.as_deref()
    }

    /// Returns the user agent as supplied by the caller.
    #[must_use]
    pub fn user_agent(&self) -> Option<&str> {
        self.user_agent.as_deref()
    }
}

impl fmt::Debug for AuditRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AuditRecord")
            .field("actor", &self.actor)
            .field(
                "action",
                &atrium_core::redaction::redact_text(self.action.as_str()),
            )
            .field("outcome", &self.outcome)
            .field("project_id", &self.project_id)
            .field("target", &self.target)
            .field("request_id", &self.request_id)
            .field("metadata", &"<redacted>")
            .field(
                "ip_address",
                &self.ip_address.as_ref().map(|_| "<redacted>"),
            )
            .field(
                "user_agent",
                &self.user_agent.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}
