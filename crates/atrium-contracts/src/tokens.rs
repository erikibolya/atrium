//! Personal access token (PAT) and agent token DTOs.
//!
//! Token secrets are shown exactly once in create/rotate responses (`token`) and are never
//! present in list/detail/revoke views. Views expose only the non-secret display prefix and
//! metadata: id, name, scopes, project allowlist, read-only flag, expiry and usage/revocation
//! timestamps.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::auth::validate_scopes;
use crate::common::CursorPage;
use crate::ids::{AccountId, AgentTokenId, PatId, ProjectId, TeamId, WorkerId};
use crate::scopes::Scope;
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_required_text};

/// Maximum token display name length.
pub const MAX_TOKEN_NAME_CHARS: usize = 120;

/// Personal access token metadata view (never includes a plaintext token or hash).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PersonalAccessTokenView {
    /// Token metadata id.
    pub id: PatId,
    /// Owning account.
    pub account_id: AccountId,
    /// Human-readable name.
    pub name: String,
    /// Non-secret display prefix.
    pub token_prefix: String,
    /// Granted scopes.
    pub scopes: Vec<Scope>,
    /// Project allowlist; empty means the token can access no projects.
    pub project_ids: Vec<ProjectId>,
    /// Optional team allowlist; empty means all teams in the allowed projects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub team_ids: Vec<TeamId>,
    /// True when the token rejects every mutating request.
    pub read_only: bool,
    /// Optional expiry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
    /// Last successful use.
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

/// `POST /api/v1/tokens` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTokenRequest {
    /// Token display name.
    pub name: String,
    /// Requested scopes; must be non-empty known non-worker scopes.
    pub scopes: Vec<Scope>,
    /// Non-empty project allowlist.
    pub project_ids: Vec<ProjectId>,
    /// Optional team allowlist narrowing access inside the allowed projects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub team_ids: Vec<TeamId>,
    /// When true, all mutating requests are rejected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only: Option<bool>,
    /// Optional expiry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
}

impl Validate for CreateTokenRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/name", &self.name, MAX_TOKEN_NAME_CHARS);
        validate_scopes(&mut issues, "/scopes", &self.scopes, false);
        validate_project_allowlist(&mut issues, &self.project_ids);
        issues
    }
}

/// `POST /api/v1/tokens` and rotate response. `token` is shown once and never logged/audited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PatCreateResponse {
    /// Plaintext PAT (`atr_pat_...`), returned only in this response.
    pub token: String,
    /// Token metadata view.
    pub pat: PersonalAccessTokenView,
}

/// Response shape for PAT rotation.
pub type PatRotateResponse = PatCreateResponse;

/// PAT revoke response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PatRevokeResponse {
    /// Revoked token metadata view.
    pub pat: PersonalAccessTokenView,
}

/// Empty request body for token rotation/revocation-style actions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RotateTokenRequest {}

/// PAT list query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PatListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Include revoked tokens when true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_revoked: Option<bool>,
}

impl Validate for PatListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit
            && !(1..=200).contains(&limit)
        {
            issues.push(ValidationIssue::query(
                "/limit",
                "out_of_range",
                "Must be between 1 and 200.",
            ));
        }
        issues
    }
}

/// Cursor page of personal access tokens.
pub type PatPage = CursorPage<PersonalAccessTokenView>;

/// Agent token metadata view (never includes a plaintext token or hash).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentTokenView {
    /// Agent token metadata id.
    pub id: AgentTokenId,
    /// Display name.
    pub name: String,
    /// Non-secret display prefix.
    pub token_prefix: String,
    /// Granted scopes; agent tokens only carry worker scopes.
    pub scopes: Vec<Scope>,
    /// Project allowlist; non-empty.
    pub project_ids: Vec<ProjectId>,
    /// Optional team allowlist; empty means all teams in the allowed projects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub team_ids: Vec<TeamId>,
    /// Bound worker id when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<WorkerId>,
    /// Optional expiry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
    /// Last successful use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<Timestamp>,
    /// Revocation timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<Timestamp>,
    /// Account that created the token.
    pub created_by: AccountId,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// `POST /api/v1/agent-tokens` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateAgentTokenRequest {
    /// Display name.
    pub name: String,
    /// Requested scopes; must be non-empty `worker:*` scopes.
    pub scopes: Vec<Scope>,
    /// Non-empty project allowlist.
    pub project_ids: Vec<ProjectId>,
    /// Optional team allowlist narrowing worker claims inside the allowed projects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub team_ids: Vec<TeamId>,
    /// Optional bound worker id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<WorkerId>,
    /// Optional expiry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
}

impl Validate for CreateAgentTokenRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/name", &self.name, MAX_TOKEN_NAME_CHARS);
        validate_scopes(&mut issues, "/scopes", &self.scopes, true);
        validate_project_allowlist(&mut issues, &self.project_ids);
        issues
    }
}

/// `POST /api/v1/agent-tokens` and rotate response. `token` is shown once and never logged or
/// audited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentTokenCreateResponse {
    /// Plaintext agent token (`atr_agt_...`), returned only in this response.
    pub token: String,
    /// Agent token metadata view.
    pub agent_token: AgentTokenView,
}

/// Response shape for agent token rotation.
pub type AgentTokenRotateResponse = AgentTokenCreateResponse;

/// Agent token revoke response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentTokenRevokeResponse {
    /// Revoked agent token metadata view.
    pub agent_token: AgentTokenView,
}

/// Agent token list query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentTokenListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Include revoked tokens when true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_revoked: Option<bool>,
}

impl Validate for AgentTokenListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit
            && !(1..=200).contains(&limit)
        {
            issues.push(ValidationIssue::query(
                "/limit",
                "out_of_range",
                "Must be between 1 and 200.",
            ));
        }
        issues
    }
}

/// Cursor page of agent tokens.
pub type AgentTokenPage = CursorPage<AgentTokenView>;

fn validate_project_allowlist(issues: &mut Vec<ValidationIssue>, project_ids: &[ProjectId]) {
    if project_ids.is_empty() {
        issues.push(ValidationIssue::body(
            "/project_ids",
            "required",
            "At least one project id is required.",
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for (index, project_id) in project_ids.iter().enumerate() {
        if !seen.insert(*project_id) {
            issues.push(ValidationIssue::body(
                format!("/project_ids/{index}"),
                "duplicate",
                "Project ids must be unique.",
            ));
        }
    }
}
