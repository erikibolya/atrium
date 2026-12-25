//! Authorization helpers for P1-03 account administration endpoints.
//!
//! Account administration requires an active global `owner` or `admin` account authenticated by a
//! session cookie (with extractor-enforced CSRF on unsafe methods) or, per `docs/CONTRACTS.md`
//! §3.2, a personal access token carrying the explicit `ops:admin` scope. Agent tokens are never
//! accepted for account administration.

use atrium_contracts::auth::{AccountStatus, GlobalRole, PrincipalKind};
use uuid::Uuid;

use crate::auth::Principal;
use crate::error::{ApiError, ErrorCode};

use super::http::{forbidden, insufficient_scope};

/// Authenticated administrator context for an account-admin request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AdminActor {
    pub account_id: Uuid,
    pub global_role: GlobalRole,
}

impl AdminActor {
    /// True when the actor is the global owner.
    pub(crate) const fn is_owner(self) -> bool {
        matches!(self.global_role, GlobalRole::Owner)
    }
}

fn has_scope(principal: &Principal, required: &str) -> bool {
    let resource = required
        .split_once(':')
        .map_or(required, |(resource, _)| resource);
    principal.scopes.iter().any(|scope| {
        scope.as_str() == required || (scope.resource() == resource && scope.action() == "*")
    })
}

/// Authorizes an account-administration request; `mutation` enforces read-only PAT denial.
pub(crate) fn require_admin(principal: &Principal, mutation: bool) -> Result<AdminActor, ApiError> {
    if matches!(principal.kind, PrincipalKind::AgentToken) {
        return Err(insufficient_scope(
            "Agent tokens cannot access account administration.",
        ));
    }
    let Some(account) = principal.account() else {
        return Err(forbidden("Administrator access is required."));
    };
    if account.status != AccountStatus::Active {
        return Err(ApiError::new(
            ErrorCode::SessionExpired,
            "Session expired or invalid.",
        ));
    }
    if !matches!(account.global_role, GlobalRole::Owner | GlobalRole::Admin) {
        return Err(forbidden("Administrator access is required."));
    }
    if matches!(principal.kind, PrincipalKind::Pat) {
        if !has_scope(principal, "ops:admin") {
            return Err(insufficient_scope(
                "Token lacks the required ops:admin scope.",
            ));
        }
        if mutation && principal.read_only {
            return Err(insufficient_scope("Token is read-only."));
        }
    }
    Ok(AdminActor {
        account_id: account.id,
        global_role: account.global_role,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::AccountIdentity;
    use atrium_contracts::ids::PatId;
    use atrium_contracts::scopes::Scope;
    use time::OffsetDateTime;

    fn identity(role: GlobalRole, status: AccountStatus) -> AccountIdentity {
        let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");
        AccountIdentity {
            id: Uuid::now_v7(),
            email: "admin@example.test".to_owned(),
            display_name: "Admin".to_owned(),
            global_role: role,
            status,
            created_at: now,
            updated_at: now,
        }
    }

    #[test]
    fn member_and_agent_token_are_denied() {
        let member = Principal::bearer(
            PrincipalKind::Pat,
            Some(identity(GlobalRole::Member, AccountStatus::Active)),
            vec![Scope::parse("ops:admin").expect("scope")],
            Vec::new(),
            false,
            Some(PatId::from_uuid(Uuid::now_v7())),
            None,
            None,
        );
        assert_eq!(
            require_admin(&member, false)
                .expect_err("member denied")
                .code(),
            ErrorCode::Forbidden
        );

        let agent = Principal::bearer(
            PrincipalKind::AgentToken,
            None,
            Vec::new(),
            Vec::new(),
            false,
            None,
            None,
            None,
        );
        assert_eq!(
            require_admin(&agent, false)
                .expect_err("agent denied")
                .code(),
            ErrorCode::InsufficientScope
        );
    }

    #[test]
    fn pat_requires_ops_admin_and_write_for_mutations() {
        let admin_identity = identity(GlobalRole::Admin, AccountStatus::Active);
        let without_scope = Principal::bearer(
            PrincipalKind::Pat,
            Some(admin_identity.clone()),
            vec![Scope::parse("project:read").expect("scope")],
            Vec::new(),
            false,
            Some(PatId::from_uuid(Uuid::now_v7())),
            None,
            None,
        );
        assert_eq!(
            require_admin(&without_scope, false)
                .expect_err("missing scope")
                .code(),
            ErrorCode::InsufficientScope
        );

        let read_only = Principal::bearer(
            PrincipalKind::Pat,
            Some(admin_identity.clone()),
            vec![Scope::parse("ops:admin").expect("scope")],
            Vec::new(),
            true,
            Some(PatId::from_uuid(Uuid::now_v7())),
            None,
            None,
        );
        assert!(require_admin(&read_only, false).is_ok());
        assert_eq!(
            require_admin(&read_only, true)
                .expect_err("read-only")
                .code(),
            ErrorCode::InsufficientScope
        );

        let wildcard = Principal::bearer(
            PrincipalKind::Pat,
            Some(admin_identity),
            vec![Scope::parse("ops:*").expect("scope")],
            Vec::new(),
            false,
            Some(PatId::from_uuid(Uuid::now_v7())),
            None,
            None,
        );
        assert!(require_admin(&wildcard, true).is_ok());
    }
}
