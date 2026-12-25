//! Additive admin read contracts for Atrium Ops token/session/account metadata (P7-02).
//!
//! These DTOs are the wire shapes of the read-only admin endpoints under
//! `/api/v1/ops/admin/*`:
//!
//! - `GET /api/v1/ops/admin/accounts`
//! - `GET /api/v1/ops/admin/pats`
//! - `GET /api/v1/ops/admin/agent-tokens`
//! - `GET /api/v1/ops/admin/sessions`
//! - `GET /api/v1/ops/admin/audit-events`
//!
//! Responses contain only safe metadata: never plaintext tokens, token/session hashes, CSRF
//! hashes, passwords or secret material. Queries are strict (`deny_unknown_fields`) and
//! validated through [`Validate`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::auth::{AccountStatus, GlobalRole};
use crate::common::{CursorPage, Metadata};
use crate::ids::{
    AccountId, AgentTokenId, AuditEventId, PatId, ProjectId, RequestId, SessionId, WorkerId,
};
use crate::ops::{AuditTarget, OpsProjectAllowlistView};
use crate::scopes::Scope;
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_bounds, push_optional_text};

/// Default page size for Ops admin read endpoints.
pub const OPS_ADMIN_DEFAULT_LIMIT: u32 = 50;
/// Maximum page size accepted by Ops admin read endpoints.
pub const OPS_ADMIN_MAX_LIMIT: u32 = 200;

/// Lifecycle state of a personal access token or agent token at the query time.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum OpsAdminTokenState {
    /// Not revoked and not expired.
    Active,
    /// Revoked by its owner or an administrator.
    Revoked,
    /// Past `expires_at` without revocation.
    Expired,
}

impl OpsAdminTokenState {
    /// Every token state in deterministic order.
    pub const ALL: [Self; 3] = [Self::Active, Self::Revoked, Self::Expired];

    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Revoked => "revoked",
            Self::Expired => "expired",
        }
    }

    /// Parses a `snake_case` token state name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "revoked" => Some(Self::Revoked),
            "expired" => Some(Self::Expired),
            _ => None,
        }
    }
}

/// Lifecycle state of a browser session at the query time.
///
/// Precedence is deterministic: revoked, absolute expiry, idle expiry, disabled account, then
/// active.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum OpsAdminSessionState {
    /// Unrevoked, unexpired, recently active and owned by an active account.
    Active,
    /// Past the configured idle timeout without activity.
    IdleExpired,
    /// Past its absolute `expires_at` timestamp.
    Expired,
    /// Revoked server-side (logout, password change or admin revocation).
    Revoked,
    /// Session is otherwise valid but the owning account is disabled.
    AccountDisabled,
}

impl OpsAdminSessionState {
    /// Every session state in deterministic order.
    pub const ALL: [Self; 5] = [
        Self::Active,
        Self::IdleExpired,
        Self::Expired,
        Self::Revoked,
        Self::AccountDisabled,
    ];

    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::IdleExpired => "idle_expired",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
            Self::AccountDisabled => "account_disabled",
        }
    }

    /// Parses a `snake_case` session state name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "idle_expired" => Some(Self::IdleExpired),
            "expired" => Some(Self::Expired),
            "revoked" => Some(Self::Revoked),
            "account_disabled" => Some(Self::AccountDisabled),
            _ => None,
        }
    }
}

/// Audit outcome exposed by the Ops admin audit read endpoint.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum OpsAdminAuditOutcome {
    /// Action completed successfully.
    Success,
    /// Action failed for an authentication or runtime reason.
    Failure,
    /// Action was rejected by authorization, CSRF or scope enforcement.
    Denied,
}

impl OpsAdminAuditOutcome {
    /// Every audit outcome in deterministic order.
    pub const ALL: [Self; 3] = [Self::Success, Self::Failure, Self::Denied];

    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failure => "failure",
            Self::Denied => "denied",
        }
    }

    /// Parses a `snake_case` audit outcome name.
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

/// Actor kind recorded on an audit event (includes unauthenticated/anonymous attempts).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum OpsAdminAuditActorType {
    /// Human account acting through a session or personal access token.
    User,
    /// Agent identity acting through an agent token or automated agent record.
    Agent,
    /// Registered worker.
    Worker,
    /// Server-side automation.
    System,
    /// Unauthenticated request.
    Anonymous,
}

impl OpsAdminAuditActorType {
    /// Returns the stable `snake_case` wire name.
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

    /// Parses a `snake_case` actor kind name.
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

/// Safe account metadata for Ops lookups (never includes password hashes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsAdminAccountView {
    /// Account id.
    pub id: AccountId,
    /// Normalized email address.
    pub email: String,
    /// Display name.
    pub display_name: String,
    /// Global account role.
    pub global_role: GlobalRole,
    /// Account lifecycle status.
    pub status: AccountStatus,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Strict query parameters for `GET /api/v1/ops/admin/accounts`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsAdminAccountListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor returned by a previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Optional case-insensitive text search over email/display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
    /// Optional account status filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<AccountStatus>,
    /// Optional global role filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_role: Option<GlobalRole>,
}

impl Validate for OpsAdminAccountListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        validate_limit(&mut issues, self.limit);
        push_optional_text(&mut issues, "/q", self.q.as_deref(), 200);
        push_optional_text(&mut issues, "/cursor", self.cursor.as_deref(), 512);
        issues
    }
}

/// Cursor page of safe account metadata rows.
pub type OpsAdminAccountPage = CursorPage<OpsAdminAccountView>;

/// Safe personal access token metadata (never includes token hash or plaintext token).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsAdminPatView {
    /// Token metadata id.
    pub id: PatId,
    /// Owning account id.
    pub account_id: AccountId,
    /// Owning account email.
    pub account_email: String,
    /// Owning account display name.
    pub account_display_name: String,
    /// Owning account global role.
    pub account_global_role: GlobalRole,
    /// Human-readable token name.
    pub name: String,
    /// Non-secret display prefix.
    pub token_prefix: String,
    /// Granted token scopes.
    #[serde(default)]
    pub scopes: Vec<Scope>,
    /// True when the token rejects every mutating request.
    pub read_only: bool,
    /// Lifecycle state at the query time.
    pub state: OpsAdminTokenState,
    /// Project allowlist ids (may be empty for global admin tokens).
    #[serde(default)]
    pub project_ids: Vec<ProjectId>,
    /// Project allowlist safe names/statuses, sorted by project id.
    #[serde(default)]
    pub projects: Vec<OpsProjectAllowlistView>,
    /// Optional expiry timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
    /// Last successful use timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<Timestamp>,
    /// Revocation timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<Timestamp>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Strict query parameters for `GET /api/v1/ops/admin/pats`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsAdminPatListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor returned by a previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Optional lifecycle state filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<OpsAdminTokenState>,
    /// Optional owning account filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<AccountId>,
}

impl Validate for OpsAdminPatListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        validate_limit(&mut issues, self.limit);
        push_optional_text(&mut issues, "/cursor", self.cursor.as_deref(), 512);
        issues
    }
}

/// Cursor page of safe personal access token metadata rows.
pub type OpsAdminPatPage = CursorPage<OpsAdminPatView>;

/// Safe agent token metadata (never includes token hash or plaintext secret).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsAdminAgentTokenView {
    /// Token metadata id.
    pub id: AgentTokenId,
    /// Human-readable token name.
    pub name: String,
    /// Non-secret display prefix.
    pub token_prefix: String,
    /// Granted worker scopes.
    #[serde(default)]
    pub scopes: Vec<Scope>,
    /// Lifecycle state at the query time.
    pub state: OpsAdminTokenState,
    /// Bound worker id when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<WorkerId>,
    /// Project allowlist ids.
    #[serde(default)]
    pub project_ids: Vec<ProjectId>,
    /// Project allowlist safe names/statuses, sorted by project id.
    #[serde(default)]
    pub projects: Vec<OpsProjectAllowlistView>,
    /// Account that created the token.
    pub created_by: AccountId,
    /// Creator account email.
    pub created_by_email: String,
    /// Creator account display name.
    pub created_by_display_name: String,
    /// Optional expiry timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
    /// Last successful use timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<Timestamp>,
    /// Revocation timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<Timestamp>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Strict query parameters for `GET /api/v1/ops/admin/agent-tokens`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsAdminAgentTokenListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor returned by a previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Optional lifecycle state filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<OpsAdminTokenState>,
    /// Optional creator account filter (`created_by`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<AccountId>,
}

impl Validate for OpsAdminAgentTokenListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        validate_limit(&mut issues, self.limit);
        push_optional_text(&mut issues, "/cursor", self.cursor.as_deref(), 512);
        issues
    }
}

/// Cursor page of safe agent token metadata rows.
pub type OpsAdminAgentTokenPage = CursorPage<OpsAdminAgentTokenView>;

/// Safe browser session metadata (never includes session/CSRF token hashes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsAdminSessionView {
    /// Session id.
    pub id: SessionId,
    /// Owning account id.
    pub account_id: AccountId,
    /// Owning account email.
    pub account_email: String,
    /// Owning account display name.
    pub account_display_name: String,
    /// Owning account global role.
    pub account_global_role: GlobalRole,
    /// Owning account status.
    pub account_status: AccountStatus,
    /// Lifecycle state at the query time.
    pub state: OpsAdminSessionState,
    /// True when this row is the session authenticating the current request.
    pub current: bool,
    /// Redacted and bounded client IP recorded at login, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip_address: Option<String>,
    /// Redacted and bounded client user agent recorded at login, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last activity timestamp.
    pub last_seen_at: Timestamp,
    /// Absolute expiry timestamp.
    pub expires_at: Timestamp,
    /// Revocation timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<Timestamp>,
}

/// Strict query parameters for `GET /api/v1/ops/admin/sessions`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsAdminSessionListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor returned by a previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Optional lifecycle state filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<OpsAdminSessionState>,
    /// Optional owning account filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<AccountId>,
}

impl Validate for OpsAdminSessionListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        validate_limit(&mut issues, self.limit);
        push_optional_text(&mut issues, "/cursor", self.cursor.as_deref(), 512);
        issues
    }
}

/// Cursor page of safe browser session metadata rows.
pub type OpsAdminSessionPage = CursorPage<OpsAdminSessionView>;

/// Redacted audit event read model for the Ops admin audit view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsAdminAuditEventView {
    /// Audit event id.
    pub id: AuditEventId,
    /// Monotonic ordering sequence.
    pub seq: u64,
    /// Actor kind.
    pub actor_type: OpsAdminAuditActorType,
    /// Actor entity id string when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_id: Option<String>,
    /// Owning account id when the actor is account-backed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<AccountId>,
    /// Token id used to authenticate, when present (never the secret).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_token_id: Option<String>,
    /// Project id when project-scoped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Action catalog key or additive action key.
    pub action: String,
    /// Target descriptor when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<AuditTarget>,
    /// Recorded outcome.
    pub outcome: OpsAdminAuditOutcome,
    /// Redacted metadata object; never contains raw tokens, passwords or secrets.
    #[serde(default)]
    pub metadata: Metadata,
    /// Redacted and bounded client IP metadata when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip_address: Option<String>,
    /// Redacted and bounded user agent metadata when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    /// Request correlation id when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<RequestId>,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Strict query parameters for `GET /api/v1/ops/admin/audit-events`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsAdminAuditEventListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor returned by a previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Optional actor account filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<AccountId>,
    /// Optional exact action key filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// Optional project filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Optional outcome filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<OpsAdminAuditOutcome>,
    /// `created_at >= created_after`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<Timestamp>,
    /// `created_at < created_before`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_before: Option<Timestamp>,
}

impl Validate for OpsAdminAuditEventListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        validate_limit(&mut issues, self.limit);
        push_optional_text(&mut issues, "/cursor", self.cursor.as_deref(), 512);
        push_optional_text(&mut issues, "/action", self.action.as_deref(), 200);
        if let (Some(after), Some(before)) = (self.created_after, self.created_before)
            && after >= before
        {
            issues.push(ValidationIssue::query(
                "/created_before",
                "invalid_range",
                "`created_before` must be greater than `created_after`.",
            ));
        }
        issues
    }
}

/// Cursor page of redacted audit event rows.
pub type OpsAdminAuditEventPage = CursorPage<OpsAdminAuditEventView>;

fn validate_limit(issues: &mut Vec<ValidationIssue>, limit: Option<u32>) {
    if let Some(limit) = limit {
        push_bounds(
            issues,
            "/limit",
            u64::from(limit),
            1,
            u64::from(OPS_ADMIN_MAX_LIMIT),
        );
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn ops_admin_queries_are_strict_and_validated() {
        assert!(
            serde_json::from_str::<OpsAdminAccountListQuery>(r#"{"q":"owner","extra":true}"#)
                .is_err()
        );
        assert!(serde_json::from_str::<OpsAdminPatListQuery>(r#"{"limit":10,"extra":1}"#).is_err());
        assert!(
            serde_json::from_str::<OpsAdminAgentTokenListQuery>(r#"{"status":"active","x":1}"#)
                .is_err()
        );
        assert!(serde_json::from_str::<OpsAdminSessionListQuery>(r#"{"limit":1,"x":1}"#).is_err());
        assert!(
            serde_json::from_str::<OpsAdminAuditEventListQuery>(r#"{"outcome":"denied","x":1}"#)
                .is_err()
        );

        let valid = OpsAdminPatListQuery {
            limit: Some(OPS_ADMIN_DEFAULT_LIMIT),
            cursor: None,
            status: Some(OpsAdminTokenState::Active),
            account_id: None,
        };
        assert!(valid.validate().is_ok());

        let issues = OpsAdminSessionListQuery {
            limit: Some(OPS_ADMIN_MAX_LIMIT + 1),
            cursor: Some("c".repeat(513)),
            ..OpsAdminSessionListQuery::default()
        }
        .validate()
        .expect_err("invalid query");
        assert!(issues.iter().any(|issue| issue.path == "/limit"));
        assert!(issues.iter().any(|issue| issue.path == "/cursor"));

        let ts_after = Timestamp::parse("2026-12-15T12:00:00.000Z").expect("timestamp");
        let ts_before = Timestamp::parse("2026-12-15T11:00:00.000Z").expect("timestamp");
        let range_issues = OpsAdminAuditEventListQuery {
            created_after: Some(ts_after),
            created_before: Some(ts_before),
            action: Some("a".repeat(201)),
            ..OpsAdminAuditEventListQuery::default()
        }
        .validate()
        .expect_err("invalid audit query");
        assert!(range_issues.iter().any(|issue| issue.path == "/action"));
        assert!(
            range_issues
                .iter()
                .any(|issue| issue.path == "/created_before")
        );

        assert_eq!(
            OpsAdminTokenState::parse("revoked"),
            Some(OpsAdminTokenState::Revoked)
        );
        assert_eq!(OpsAdminTokenState::parse("nope"), None);
        assert_eq!(
            OpsAdminSessionState::parse("idle_expired"),
            Some(OpsAdminSessionState::IdleExpired)
        );
        assert_eq!(
            OpsAdminAuditOutcome::parse("denied"),
            Some(OpsAdminAuditOutcome::Denied)
        );
        assert_eq!(
            OpsAdminAuditActorType::parse("anonymous"),
            Some(OpsAdminAuditActorType::Anonymous)
        );
        assert_eq!(OpsAdminTokenState::ALL.len(), 3);
        assert_eq!(OpsAdminSessionState::ALL.len(), 5);
        assert_eq!(OpsAdminAuditOutcome::ALL.len(), 3);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn ops_admin_dto_fixtures_roundtrip_generate_schema_and_hide_secrets() {
        let account_json = json!({
            "id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
            "email": "owner@p702.test",
            "display_name": "Owner",
            "global_role": "owner",
            "status": "active",
            "created_at": "2026-12-15T12:00:00.000Z",
            "updated_at": "2026-12-15T12:00:00.000Z"
        });
        let account: OpsAdminAccountView =
            serde_json::from_value(account_json).expect("account fixture");
        assert_eq!(
            serde_json::from_value::<OpsAdminAccountView>(
                serde_json::to_value(&account).expect("serialize")
            )
            .expect("roundtrip"),
            account
        );

        let project = OpsProjectAllowlistView {
            project_id: ProjectId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10").expect("id"),
            name: "Project [REDACTED]".to_owned(),
            status: crate::projects::ProjectStatus::Active,
        };
        let pat = OpsAdminPatView {
            id: PatId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20").expect("pat id"),
            account_id: account.id,
            account_email: account.email.clone(),
            account_display_name: account.display_name.clone(),
            account_global_role: account.global_role,
            name: "ops read".to_owned(),
            token_prefix: "atr_pat_TESTprfx".to_owned(),
            scopes: vec![Scope::parse("ops:read").expect("scope")],
            read_only: true,
            state: OpsAdminTokenState::Active,
            project_ids: vec![project.project_id],
            projects: vec![project.clone()],
            expires_at: None,
            last_used_at: None,
            revoked_at: None,
            created_at: account.created_at,
            updated_at: account.updated_at,
        };
        let pat_value = serde_json::to_value(&pat).expect("pat json");
        let pat_roundtrip: OpsAdminPatView =
            serde_json::from_value(pat_value.clone()).expect("pat roundtrip");
        assert_eq!(pat, pat_roundtrip);
        assert!(!pat_value.to_string().contains("token_hash"));
        assert!(!pat_value.to_string().contains("password"));

        let agent_token = OpsAdminAgentTokenView {
            id: AgentTokenId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30").expect("agent id"),
            name: "worker token".to_owned(),
            token_prefix: "atr_agt_TESTprfx".to_owned(),
            scopes: vec![Scope::parse("worker:claim").expect("scope")],
            state: OpsAdminTokenState::Active,
            worker_id: Some(
                WorkerId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31").expect("worker id"),
            ),
            project_ids: vec![project.project_id],
            projects: vec![project.clone()],
            created_by: account.id,
            created_by_email: account.email.clone(),
            created_by_display_name: account.display_name.clone(),
            expires_at: None,
            last_used_at: None,
            revoked_at: None,
            created_at: account.created_at,
            updated_at: account.updated_at,
        };
        let agent_roundtrip: OpsAdminAgentTokenView =
            serde_json::from_value(serde_json::to_value(&agent_token).expect("agent json"))
                .expect("agent roundtrip");
        assert_eq!(agent_roundtrip, agent_token);

        let session = OpsAdminSessionView {
            id: SessionId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e40").expect("session id"),
            account_id: account.id,
            account_email: account.email.clone(),
            account_display_name: account.display_name.clone(),
            account_global_role: account.global_role,
            account_status: account.status,
            state: OpsAdminSessionState::Active,
            current: true,
            ip_address: Some("127.0.0.1".to_owned()),
            user_agent: Some("AtriumP702Test/1.0".to_owned()),
            created_at: account.created_at,
            last_seen_at: account.updated_at,
            expires_at: account.updated_at,
            revoked_at: None,
        };
        let session_roundtrip: OpsAdminSessionView =
            serde_json::from_value(serde_json::to_value(&session).expect("session json"))
                .expect("session roundtrip");
        assert_eq!(session_roundtrip, session);

        let audit = OpsAdminAuditEventView {
            id: AuditEventId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e50").expect("audit id"),
            seq: 7,
            actor_type: OpsAdminAuditActorType::User,
            actor_id: Some(account.id.to_string()),
            account_id: Some(account.id),
            actor_token_id: Some(pat.id.to_string()),
            project_id: Some(project.project_id),
            action: "token.revoked".to_owned(),
            target: Some(AuditTarget {
                kind: "token".to_owned(),
                id: pat.id.to_string(),
            }),
            outcome: OpsAdminAuditOutcome::Success,
            metadata: {
                let mut map = Metadata::new();
                map.insert("token_prefix".to_owned(), json!("atr_pat_TESTprfx"));
                map
            },
            ip_address: None,
            user_agent: None,
            request_id: Some(
                RequestId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e51").expect("request id"),
            ),
            created_at: account.created_at,
        };
        let audit_roundtrip: OpsAdminAuditEventView =
            serde_json::from_value(serde_json::to_value(&audit).expect("audit json"))
                .expect("audit roundtrip");
        assert_eq!(audit_roundtrip, audit);

        for schema in [
            serde_json::to_value(schemars::schema_for!(OpsAdminAccountView)).expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminAccountListQuery)).expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminPatView)).expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminPatListQuery)).expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminAgentTokenView)).expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminAgentTokenListQuery))
                .expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminSessionView)).expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminSessionListQuery)).expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminAuditEventView)).expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminAuditEventListQuery))
                .expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminTokenState)).expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminSessionState)).expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminAuditOutcome)).expect("schema"),
            serde_json::to_value(schemars::schema_for!(OpsAdminPatPage)).expect("schema"),
        ] {
            assert!(schema.is_object());
        }
    }
}
