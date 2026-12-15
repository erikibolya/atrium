//! Token scope catalog validation and scope-matching helpers.
//!
//! The catalog itself lives in `atrium-contracts` (`SCOPE_CATALOG`/`WORKER_SCOPE_CATALOG`); this
//! module only validates token-kind-specific scope selections and evaluates whether a principal's
//! scopes satisfy a required scope (exact match or `<resource>:*` wildcard).

use atrium_contracts::Scope;

use crate::auth::Principal;

/// Returns true when `scopes` satisfy `required`.
///
/// A scope matches when it is exactly equal or carries the same resource with the `*` action
/// wildcard (`project:*` satisfies `project:read` and `project:write`).
#[must_use]
pub fn scopes_satisfy(scopes: &[Scope], required: &str) -> bool {
    let Some((resource, _action)) = required.split_once(':') else {
        return scopes.iter().any(|scope| scope.as_str() == required);
    };
    scopes.iter().any(|scope| {
        scope.as_str() == required || (scope.resource() == resource && scope.action() == "*")
    })
}

/// Returns true when any of `required` is satisfied by `scopes`.
#[must_use]
pub fn scopes_satisfy_any(scopes: &[Scope], required: &[&str]) -> bool {
    required.iter().any(|scope| scopes_satisfy(scopes, scope))
}

/// Returns true when the principal's scopes satisfy `required`.
#[must_use]
pub fn principal_has_scope(principal: &Principal, required: &str) -> bool {
    scopes_satisfy(&principal.scopes, required)
}

/// Returns true when the principal's scopes satisfy any of `required`.
#[must_use]
pub fn principal_has_any_scope(principal: &Principal, required: &[&str]) -> bool {
    scopes_satisfy_any(&principal.scopes, required)
}

/// Returns true when `scopes` is a valid non-empty PAT selection: every scope is in the shared
/// catalog and none is a worker scope.
#[must_use]
pub fn pat_scope_selection_valid(scopes: &[Scope]) -> bool {
    !scopes.is_empty()
        && scopes
            .iter()
            .all(|scope| scope.is_known() && !scope.is_worker())
}

/// Returns true when `scopes` is a valid non-empty agent-token selection: every scope is in the
/// shared worker catalog.
#[must_use]
pub fn agent_scope_selection_valid(scopes: &[Scope]) -> bool {
    !scopes.is_empty()
        && scopes
            .iter()
            .all(|scope| scope.is_worker() && scope.is_known())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(value: &str) -> Scope {
        Scope::parse(value).expect("valid scope")
    }

    #[test]
    fn scope_matching_supports_exact_and_resource_wildcard() {
        let scopes = vec![scope("project:read"), scope("task:*")];
        assert!(scopes_satisfy(&scopes, "project:read"));
        assert!(!scopes_satisfy(&scopes, "project:write"));
        assert!(scopes_satisfy(&scopes, "task:write"));
        assert!(scopes_satisfy(&scopes, "task:queue"));
        assert!(!scopes_satisfy(&scopes, "run:read"));
        assert!(scopes_satisfy_any(&scopes, &["run:read", "project:read"]));
        assert!(!scopes_satisfy_any(&scopes, &["run:read", "capture:write"]));
    }

    #[test]
    fn pat_and_agent_scope_selections_reject_unknown_or_wrong_kind() {
        assert!(pat_scope_selection_valid(&[
            scope("project:read"),
            scope("task:write"),
            scope("token:manage")
        ]));
        assert!(!pat_scope_selection_valid(&[]));
        assert!(!pat_scope_selection_valid(&[scope("worker:claim")]));
        assert!(!pat_scope_selection_valid(&[scope("made_up:read")]));
        assert!(agent_scope_selection_valid(&[
            scope("worker:register"),
            scope("worker:claim"),
            scope("worker:*")
        ]));
        assert!(!agent_scope_selection_valid(&[]));
        assert!(!agent_scope_selection_valid(&[scope("project:read")]));
        assert!(!agent_scope_selection_valid(&[scope("worker:unknown")]));
    }
}
