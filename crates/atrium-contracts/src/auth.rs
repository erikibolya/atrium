//! Authentication, account, invite and password-reset DTOs.
//!
//! Sessions use the opaque `atrium_session` cookie plus the double-submit `atrium_csrf` cookie and
//! `X-CSRF-Token` header on unsafe cookie-authenticated methods. Bearer requests never require
//! CSRF. Responses carry `csrf_token` only for session authentication and never carry passwords,
//! password hashes, raw session tokens or token hashes.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::CursorPage;
use crate::ids::{
    AccountId, AgentTokenId, InviteId, PasswordResetId, PatId, ProjectId, RequestId, SessionId,
    WorkerId,
};
use crate::projects::{ProjectRole, ProjectStatus};
use crate::scopes::Scope;
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, is_valid_email, push_bounds, push_optional_text, push_required_text,
    push_unknown_scope,
};

/// Maximum password length accepted by the wire contracts (characters).
pub const MAX_PASSWORD_CHARS: usize = 1024;
/// Maximum display-name length (characters).
pub const MAX_DISPLAY_NAME_CHARS: usize = 120;
/// Maximum email length (characters).
pub const MAX_EMAIL_CHARS: usize = 254;
/// Maximum note/summary length used by capture and review text fields (characters).
pub const MAX_TEXT_NOTE_CHARS: usize = 4000;

/// Global account role.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum GlobalRole {
    /// Single active owner with full global administration rights.
    Owner,
    /// Global administrator.
    Admin,
    /// Regular account scoped to project memberships.
    Member,
}

/// Account status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AccountStatus {
    /// Account may authenticate and act.
    Active,
    /// Account is disabled and cannot authenticate.
    Disabled,
}

/// Kind of authenticated principal behind a request.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PrincipalKind {
    /// Browser/desktop cookie session.
    Session,
    /// Personal access token (Bearer).
    Pat,
    /// Agent/worker token restricted to `/api/v1/worker/*`.
    AgentToken,
}

/// Invite lifecycle status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum InviteStatus {
    /// Issued and not yet accepted, revoked or expired.
    Pending,
    /// Accepted exactly once.
    Accepted,
    /// Revoked by an administrator.
    Revoked,
    /// Past its expiry without acceptance.
    Expired,
}

/// Password reset lifecycle status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PasswordResetStatus {
    /// Issued and not yet used, revoked or expired.
    Pending,
    /// Consumed exactly once.
    Used,
    /// Revoked by an administrator.
    Revoked,
    /// Past its expiry without use.
    Expired,
}

/// Account view; never includes password hashes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccountView {
    /// Account id.
    pub id: AccountId,
    /// Normalized email address.
    pub email: String,
    /// Display name.
    pub display_name: String,
    /// Global role.
    pub global_role: GlobalRole,
    /// Account status.
    pub status: AccountStatus,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Authenticated principal metadata returned to clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PrincipalView {
    /// Authentication method.
    pub kind: PrincipalKind,
    /// Owning account for sessions and PATs; absent for agent tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<AccountId>,
    /// Global role for sessions and PATs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_role: Option<GlobalRole>,
    /// Effective token scopes (`*:read` style for tokens; empty means full account permissions).
    #[serde(default)]
    pub scopes: Vec<Scope>,
    /// Token project allowlist; empty for sessions and agent tokens with no project access.
    #[serde(default)]
    pub project_ids: Vec<ProjectId>,
    /// True when the token is read-only and all mutating requests are denied.
    pub read_only: bool,
    /// PAT metadata id when authenticated with a PAT.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_id: Option<PatId>,
    /// Agent token metadata id when authenticated with an agent token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_token_id: Option<AgentTokenId>,
    /// Bound worker id for agent tokens when registered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<WorkerId>,
}

/// Project link included in the session response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectAccessView {
    /// Project id.
    pub id: ProjectId,
    /// Project name.
    pub name: String,
    /// Project slug.
    pub slug: String,
    /// Project status.
    pub status: ProjectStatus,
    /// Project role for the account; absent for global administrators without membership.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<ProjectRole>,
}

/// Session/principal response returned by login, `GET /auth/session`, `GET /auth/me` and password
/// change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuthSessionView {
    /// Active account.
    pub account: AccountView,
    /// Authenticated principal details.
    pub principal: PrincipalView,
    /// CSRF token for cookie-authenticated mutations; omitted for bearer principals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub csrf_token: Option<String>,
    /// Projects visible to this principal.
    #[serde(default)]
    pub available_projects: Vec<ProjectAccessView>,
    /// Current session id when authenticated by session cookie.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<SessionId>,
    /// Session expiry when authenticated by session cookie.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
    /// Server clock for skew measurement.
    pub server_time: Timestamp,
}

/// Response shape for login.
pub type LoginResponse = AuthSessionView;
/// Response shape for `GET /auth/session` and `GET /auth/me`.
pub type SessionResponse = AuthSessionView;
/// Response shape for password change after session rotation.
pub type ChangePasswordResponse = AuthSessionView;

/// `POST /api/v1/auth/login` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    /// Account email.
    pub email: String,
    /// Plaintext password (bounded, never logged).
    pub password: String,
}

impl Validate for LoginRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !is_valid_email(&self.email) {
            issues.push(ValidationIssue::body(
                "/email",
                "invalid_format",
                "Must be a valid email address.",
            ));
        }
        push_required_text(&mut issues, "/password", &self.password, MAX_PASSWORD_CHARS);
        issues
    }
}

/// `POST /api/v1/auth/logout` request body (empty JSON object).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LogoutRequest {}

/// `POST /api/v1/auth/logout` response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LogoutResponse {
    /// True when the current session was revoked or absent.
    pub logged_out: bool,
}

/// `POST /api/v1/auth/change-password` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangePasswordRequest {
    /// Current password.
    pub current_password: String,
    /// New password.
    pub new_password: String,
}

impl Validate for ChangePasswordRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(
            &mut issues,
            "/current_password",
            &self.current_password,
            MAX_PASSWORD_CHARS,
        );
        push_required_text(
            &mut issues,
            "/new_password",
            &self.new_password,
            MAX_PASSWORD_CHARS,
        );
        if self.new_password == self.current_password && !self.new_password.is_empty() {
            issues.push(ValidationIssue::body(
                "/new_password",
                "conflict",
                "New password must differ from the current password.",
            ));
        }
        issues
    }
}

/// `POST /api/v1/auth/invite/accept` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InviteAcceptRequest {
    /// One-time invite token.
    pub token: String,
    /// Chosen display name.
    pub display_name: String,
    /// Chosen password.
    pub password: String,
}

impl Validate for InviteAcceptRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/token", &self.token, 512);
        push_required_text(
            &mut issues,
            "/display_name",
            &self.display_name,
            MAX_DISPLAY_NAME_CHARS,
        );
        push_required_text(&mut issues, "/password", &self.password, MAX_PASSWORD_CHARS);
        issues
    }
}

/// `POST /api/v1/auth/invite/accept` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InviteAcceptResponse {
    /// Newly created active account.
    pub account: AccountView,
}

/// `POST /api/v1/invites` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InviteCreateRequest {
    /// Invitee email.
    pub email: String,
    /// Role granted on acceptance; defaults to `member` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_role: Option<GlobalRole>,
    /// Optional TTL override in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_in_ms: Option<u64>,
}

impl Validate for InviteCreateRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.email.chars().count() > MAX_EMAIL_CHARS || !is_valid_email(&self.email) {
            issues.push(ValidationIssue::body(
                "/email",
                "invalid_format",
                "Must be a valid email address.",
            ));
        }
        if self.expires_in_ms == Some(0) {
            issues.push(ValidationIssue::body(
                "/expires_in_ms",
                "out_of_range",
                "Must be greater than 0.",
            ));
        }
        issues
    }
}

/// Invite read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InviteView {
    /// Invite id.
    pub id: InviteId,
    /// Invitee email.
    pub email: String,
    /// Global role granted on acceptance.
    pub global_role: GlobalRole,
    /// Lifecycle status.
    pub status: InviteStatus,
    /// Account that created the invite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Expiry timestamp.
    pub expires_at: Timestamp,
    /// Acceptance timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted_at: Option<Timestamp>,
    /// Account created by accepting the invite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted_by: Option<AccountId>,
    /// Revocation timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<Timestamp>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// `POST /api/v1/invites` response. `token` and `accept_url` are shown once and never logged or
/// audited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InviteCreatedResponse {
    /// Invite read model.
    pub invite: InviteView,
    /// One-time invite token returned only in this response.
    pub token: String,
    /// One-time acceptance link containing the token.
    pub accept_url: String,
}

/// Invite list query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InviteListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Optional status filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<InviteStatus>,
}

/// Cursor page of invites.
pub type InvitePage = CursorPage<InviteView>;

/// `POST /api/v1/auth/password/forgot` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForgotPasswordRequest {
    /// Account email; response is always generic.
    pub email: String,
}

impl Validate for ForgotPasswordRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !is_valid_email(&self.email) || self.email.chars().count() > MAX_EMAIL_CHARS {
            issues.push(ValidationIssue::body(
                "/email",
                "invalid_format",
                "Must be a valid email address.",
            ));
        }
        issues
    }
}

/// Generic accepted response (HTTP 202) that never reveals account existence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AcceptedResponse {
    /// Always true for enumeration-safe acceptance endpoints.
    pub accepted: bool,
}

/// `POST /api/v1/accounts/{id}/password-reset` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PasswordResetCreateRequest {
    /// Optional TTL override in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_in_ms: Option<u64>,
}

impl Validate for PasswordResetCreateRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.expires_in_ms == Some(0) {
            issues.push(ValidationIssue::body(
                "/expires_in_ms",
                "out_of_range",
                "Must be greater than 0.",
            ));
        }
        issues
    }
}

/// Password reset read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PasswordResetView {
    /// Reset record id.
    pub id: PasswordResetId,
    /// Account whose password will be reset.
    pub account_id: AccountId,
    /// Lifecycle status.
    pub status: PasswordResetStatus,
    /// Account that issued an admin reset, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Expiry timestamp.
    pub expires_at: Timestamp,
    /// Consumption timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_at: Option<Timestamp>,
    /// Revocation timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<Timestamp>,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Admin-issued password reset response; token/url are shown once and never logged or audited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PasswordResetCreatedResponse {
    /// Reset read model.
    pub password_reset: PasswordResetView,
    /// One-time reset token returned only in this response.
    pub token: String,
    /// One-time reset link containing the token.
    pub reset_url: String,
}

/// `POST /api/v1/auth/password/reset` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PasswordResetRequest {
    /// One-time reset token.
    pub token: String,
    /// New password.
    pub new_password: String,
}

impl Validate for PasswordResetRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/token", &self.token, 512);
        push_required_text(
            &mut issues,
            "/new_password",
            &self.new_password,
            MAX_PASSWORD_CHARS,
        );
        issues
    }
}

/// `POST /api/v1/auth/password/reset` response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PasswordResetCompleteResponse {
    /// True when the password was updated and sessions were revoked.
    pub ok: bool,
}

/// `POST /api/v1/accounts` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateAccountRequest {
    /// Account email.
    pub email: String,
    /// Display name.
    pub display_name: String,
    /// Initial password.
    pub password: String,
    /// Global role; defaults to `member` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_role: Option<GlobalRole>,
}

impl Validate for CreateAccountRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !is_valid_email(&self.email) || self.email.chars().count() > MAX_EMAIL_CHARS {
            issues.push(ValidationIssue::body(
                "/email",
                "invalid_format",
                "Must be a valid email address.",
            ));
        }
        push_required_text(
            &mut issues,
            "/display_name",
            &self.display_name,
            MAX_DISPLAY_NAME_CHARS,
        );
        push_required_text(&mut issues, "/password", &self.password, MAX_PASSWORD_CHARS);
        issues
    }
}

/// `PATCH /api/v1/accounts/{id}` request body. Present fields are changed; `expected_revision`
/// is an alternative to `If-Match`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateAccountRequest {
    /// New display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// New global role (owner-only rules apply).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_role: Option<GlobalRole>,
    /// New account status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<AccountStatus>,
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for UpdateAccountRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_optional_text(
            &mut issues,
            "/display_name",
            self.display_name.as_deref(),
            MAX_DISPLAY_NAME_CHARS,
        );
        if self.display_name.as_deref() == Some("") {
            issues.push(ValidationIssue::body(
                "/display_name",
                "required",
                "Must not be empty.",
            ));
        }
        if self.display_name.is_none() && self.global_role.is_none() && self.status.is_none() {
            issues.push(ValidationIssue::body(
                "",
                "required",
                "At least one mutable field must be provided.",
            ));
        }
        issues
    }
}

/// Account list query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccountListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Optional status filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<AccountStatus>,
    /// Optional global role filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_role: Option<GlobalRole>,
    /// Optional text search (trimmed, max 200 chars).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
}

impl Validate for AccountListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        push_optional_text(&mut issues, "/q", self.q.as_deref(), 200);
        issues
    }
}

/// Cursor page of accounts.
pub type AccountPage = CursorPage<AccountView>;

/// Validates token scopes for request DTOs that carry them.
pub(crate) fn validate_scopes(
    issues: &mut Vec<ValidationIssue>,
    path: &str,
    scopes: &[Scope],
    worker_only: bool,
) {
    if scopes.is_empty() {
        issues.push(ValidationIssue::body(
            path,
            "required",
            "At least one scope is required.",
        ));
    }
    for (index, scope) in scopes.iter().enumerate() {
        let issue_path = format!("{path}/{index}");
        let known = scope.is_known();
        push_unknown_scope(issues, &issue_path, scope.as_str(), known);
        if worker_only && !scope.is_worker() {
            issues.push(ValidationIssue::body(
                issue_path.clone(),
                "invalid_enum",
                "Agent tokens accept only worker:* scopes.",
            ));
        }
        if !worker_only && scope.is_worker() {
            issues.push(ValidationIssue::body(
                issue_path,
                "invalid_enum",
                "Personal access tokens cannot carry worker:* scopes.",
            ));
        }
    }
}

/// Re-exported request correlation id for convenience in auth modules.
pub type AuthRequestId = RequestId;
