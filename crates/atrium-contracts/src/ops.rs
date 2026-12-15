//! Project loop, audit read model and health endpoint DTOs.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{ActorRef, CursorPage, Metadata};
use crate::ids::{AccountId, AuditEventId, ProjectId, RequestId};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_bounds, push_optional_text};

/// Minimal persisted project loop state (claim eligibility in P2; full supervisor is P3).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ProjectLoopState {
    /// Workers may claim queued commands for the project.
    Active,
    /// Claim eligibility is paused; active runs are untouched.
    Paused,
    /// Claim eligibility is draining; active runs finish.
    Draining,
}

/// Task/queue counts for a project loop snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LoopCounts {
    /// Tasks with an active queued command.
    pub queued: u64,
    /// Tasks in `ready`.
    pub ready: u64,
    /// Tasks/runs currently running.
    pub running: u64,
    /// Tasks in `blocked` (needs attention).
    pub blocked: u64,
}

/// Project loop status read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectLoopView {
    /// Owning project.
    pub project_id: ProjectId,
    /// Persisted loop state.
    pub state: ProjectLoopState,
    /// Queue/task counts from the same snapshot query.
    pub counts: LoopCounts,
    /// Account that last changed the state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<AccountId>,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Optimistic concurrency revision.
    pub revision: u64,
}

/// `POST /api/v1/projects/{project_id}/loop/pause|resume|drain` request body.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoopActionRequest {
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

/// Outcome of an audited security/administrative action.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AuditOutcome {
    /// Action succeeded.
    Success,
    /// Action was denied or failed.
    Failure,
}

/// Audit target descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditTarget {
    /// Target kind (`account`, `invite`, `project`, `token`, `worker`, ...).
    pub kind: String,
    /// Target id or stable key.
    pub id: String,
}

/// Redacted audit event read model returned to owner/admin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditEventView {
    /// Audit event id.
    pub id: AuditEventId,
    /// Monotonic ordering sequence.
    pub seq: u64,
    /// Actor descriptor.
    pub actor: ActorRef,
    /// Account id when the actor is a user/token owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<AccountId>,
    /// Token id when the actor authenticated with a token (never the secret).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_token_id: Option<String>,
    /// Project id when project-scoped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Action catalog key (`auth.login.failed`, `token.created`, ...).
    pub action: String,
    /// Target entity descriptor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<AuditTarget>,
    /// Outcome.
    pub outcome: AuditOutcome,
    /// Redacted metadata object; never contains raw tokens, passwords or secrets.
    #[serde(default)]
    pub metadata: Metadata,
    /// Coarse client IP hash when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip_hash: Option<String>,
    /// Coarse user-agent hash when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent_hash: Option<String>,
    /// Correlation id matching logs/error envelopes.
    pub request_id: RequestId,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Audit event list query (owner/admin only).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditEventListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Optional project filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Optional exact action filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// `created_at >= created_after`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<Timestamp>,
    /// `created_at < created_before`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_before: Option<Timestamp>,
}

impl Validate for AuditEventListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        push_optional_text(&mut issues, "/action", self.action.as_deref(), 200);
        issues
    }
}

/// Cursor page of audit events.
pub type AuditEventPage = CursorPage<AuditEventView>;

/// Liveness status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LivenessStatus {
    /// Process serves HTTP.
    Ok,
}

/// Readiness status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessStatus {
    /// All required dependencies are ready.
    Ready,
    /// One or more required dependencies are unavailable.
    NotReady,
}

/// Individual component readiness status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ComponentStatus {
    /// Component healthy.
    Ok,
    /// Component unavailable or misconfigured.
    Failing,
}

/// Readiness check details (no credentials or internal paths).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HealthChecks {
    /// Postgres connectivity.
    pub database: ComponentStatus,
    /// Migrations current.
    pub migrations: ComponentStatus,
    /// Artifact root writable/configured.
    pub artifact_store: ComponentStatus,
}

/// `GET /health/live` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HealthLiveResponse {
    /// Always `ok` when the process serves HTTP.
    pub status: LivenessStatus,
    /// Server version.
    pub version: String,
    /// Build commit if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_commit: Option<String>,
    /// Server time.
    pub server_time: Timestamp,
}

/// `GET /health/ready` 200 response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HealthReadyResponse {
    /// Readiness status.
    pub status: ReadinessStatus,
    /// Individual checks.
    pub checks: HealthChecks,
    /// Server time.
    pub server_time: Timestamp,
}

/// Readiness probe timeout query used by callers/tests.
pub const READINESS_NO_LEAK_NOTE: &str =
    "Readiness errors never include DATABASE_URL credentials, SQL or filesystem paths.";
