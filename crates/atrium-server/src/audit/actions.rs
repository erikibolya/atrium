//! Catalog of stable audit action names for P1 security and administration events.
//!
//! Later phases may add new variants or use [`AuditRecord::custom`] for additive actions; existing
//! names must not be renamed because audit rows are append-only evidence.

use std::fmt;

/// Stable audit action keys used by P1 handlers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuditAction {
    /// Successful interactive login (session issued).
    AuthLoginSucceeded,
    /// Failed interactive login (unknown account, bad password or disabled account).
    AuthLoginFailed,
    /// Session logout and revocation.
    AuthLogout,
    /// Password change through an authenticated session.
    AuthPasswordChanged,
    /// Cookie-authenticated mutation rejected for a missing or invalid CSRF token.
    AuthCsrfRejected,
    /// Login, password-reset or token operation rejected by the rate limiter.
    AuthRateLimited,
    /// Account created by an administrator or accepted invite.
    AccountCreated,
    /// Account profile or global role updated.
    AccountUpdated,
    /// Account disabled.
    AccountDisabled,
    /// Account re-enabled.
    AccountEnabled,
    /// Single active owner created through the bootstrap path.
    AccountOwnerBootstrapped,
    /// Invite created and its one-time token returned once.
    InviteCreated,
    /// Invite accepted and account created.
    InviteAccepted,
    /// Pending invite revoked.
    InviteRevoked,
    /// Password reset link requested.
    PasswordResetRequested,
    /// Password reset link consumed and password replaced.
    PasswordResetCompleted,
    /// Project created.
    ProjectCreated,
    /// Project settings updated.
    ProjectUpdated,
    /// Project archived (soft archive).
    ProjectArchived,
    /// Project membership added.
    MembershipAdded,
    /// Project membership role changed.
    MembershipChanged,
    /// Project membership removed.
    MembershipRemoved,
    /// Project role definition created.
    RoleCreated,
    /// Project role definition updated.
    RoleUpdated,
    /// Project role definition disabled.
    RoleDisabled,
    /// Project agent instance created.
    AgentCreated,
    /// Project agent instance updated.
    AgentUpdated,
    /// Project agent instance disabled.
    AgentDisabled,
    /// Personal access or agent token created (metadata carries id and prefix, never the secret).
    TokenCreated,
    /// Token rotated; the old token is revoked.
    TokenRotated,
    /// Token revoked.
    TokenRevoked,
    /// Bearer token authentication failed (malformed, unknown, expired or revoked).
    TokenAuthFailed,
    /// Agent token attempted to call a non-worker route.
    AgentTokenRouteDenied,
}

impl AuditAction {
    /// All P1 catalog actions in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::AuthLoginSucceeded,
        Self::AuthLoginFailed,
        Self::AuthLogout,
        Self::AuthPasswordChanged,
        Self::AuthCsrfRejected,
        Self::AuthRateLimited,
        Self::AccountCreated,
        Self::AccountUpdated,
        Self::AccountDisabled,
        Self::AccountEnabled,
        Self::AccountOwnerBootstrapped,
        Self::InviteCreated,
        Self::InviteAccepted,
        Self::InviteRevoked,
        Self::PasswordResetRequested,
        Self::PasswordResetCompleted,
        Self::ProjectCreated,
        Self::ProjectUpdated,
        Self::ProjectArchived,
        Self::MembershipAdded,
        Self::MembershipChanged,
        Self::MembershipRemoved,
        Self::RoleCreated,
        Self::RoleUpdated,
        Self::RoleDisabled,
        Self::AgentCreated,
        Self::AgentUpdated,
        Self::AgentDisabled,
        Self::TokenCreated,
        Self::TokenRotated,
        Self::TokenRevoked,
        Self::TokenAuthFailed,
        Self::AgentTokenRouteDenied,
    ];

    /// Returns the stable dotted action key persisted in `audit_events.action`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AuthLoginSucceeded => "auth.login.succeeded",
            Self::AuthLoginFailed => "auth.login.failed",
            Self::AuthLogout => "auth.logout",
            Self::AuthPasswordChanged => "auth.password_changed",
            Self::AuthCsrfRejected => "auth.csrf_rejected",
            Self::AuthRateLimited => "auth.rate_limited",
            Self::AccountCreated => "account.created",
            Self::AccountUpdated => "account.updated",
            Self::AccountDisabled => "account.disabled",
            Self::AccountEnabled => "account.enabled",
            Self::AccountOwnerBootstrapped => "account.owner_bootstrapped",
            Self::InviteCreated => "invite.created",
            Self::InviteAccepted => "invite.accepted",
            Self::InviteRevoked => "invite.revoked",
            Self::PasswordResetRequested => "password_reset.requested",
            Self::PasswordResetCompleted => "password_reset.completed",
            Self::ProjectCreated => "project.created",
            Self::ProjectUpdated => "project.updated",
            Self::ProjectArchived => "project.archived",
            Self::MembershipAdded => "membership.added",
            Self::MembershipChanged => "membership.changed",
            Self::MembershipRemoved => "membership.removed",
            Self::RoleCreated => "role.created",
            Self::RoleUpdated => "role.updated",
            Self::RoleDisabled => "role.disabled",
            Self::AgentCreated => "agent.created",
            Self::AgentUpdated => "agent.updated",
            Self::AgentDisabled => "agent.disabled",
            Self::TokenCreated => "token.created",
            Self::TokenRotated => "token.rotated",
            Self::TokenRevoked => "token.revoked",
            Self::TokenAuthFailed => "token.auth_failed",
            Self::AgentTokenRouteDenied => "agent_token.route_denied",
        }
    }

    /// Parses a persisted action key back into a catalog variant.
    ///
    /// Returns `None` for additive or custom actions outside the P1 catalog.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|action| action.as_str() == value)
    }
}

impl fmt::Display for AuditAction {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}
