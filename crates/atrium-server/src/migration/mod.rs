//! Owner-controlled history migration. No worker routes or supervisor actions.
mod export;
mod import;

use crate::AppState;
use crate::api::access::{Actor, MutationCredential, require_actor};
use crate::api::http::{forbidden_error, insufficient_scope_error};
use crate::audit::{AuditActor, AuditOutcome, AuditRecord};
use crate::auth::{COOKIE_SESSION, Principal, RequestContext};
use crate::error::ApiResult;
use atrium_contracts::auth::{GlobalRole, PrincipalKind};
use axum::Router;
use axum::http::{HeaderMap, header};

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .merge(import::router())
        .merge(export::router())
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

/// A project export includes historical data outside ordinary project reads.
/// Require the same explicit operator grant as for committing an import.
pub(crate) fn operator_pat(principal: &Principal) -> bool {
    principal.kind == PrincipalKind::Pat
        && principal.token_id.is_some()
        && !principal.read_only
        && principal.project_ids.is_empty()
        && principal.team_ids.is_empty()
        && principal
            .scopes
            .iter()
            .any(|scope| matches!(scope.as_str(), "ops:admin" | "ops:action"))
}

fn single_credential(principal: &Principal, headers: &HeaderMap) -> bool {
    // Count across header lines as well as within a single Cookie line.
    // A proxy and the session extractor can otherwise choose different values.
    let mut cookies = 0;
    for line in headers.get_all(header::COOKIE) {
        let Ok(line) = line.to_str() else {
            return false;
        };
        cookies += line
            .split(';')
            .filter(|part| {
                part.split_once('=')
                    .is_some_and(|(key, _)| key.trim() == COOKIE_SESSION)
            })
            .count();
    }
    let bearers = headers.get_all(header::AUTHORIZATION).iter().count();
    match principal.kind {
        PrincipalKind::Session => principal.session.is_some() && cookies == 1 && bearers == 0,
        PrincipalKind::Pat => operator_pat(principal) && cookies == 0 && bearers == 1,
        PrincipalKind::AgentToken => false,
    }
}

async fn authorize<'a>(
    state: &AppState,
    principal: &'a Principal,
    context: &RequestContext,
    headers: &HeaderMap,
    action: &'static str,
) -> ApiResult<(Actor<'a>, MutationCredential<'a>)> {
    let authorized = require_actor(principal).and_then(|actor| {
        if !matches!(actor.global_role, GlobalRole::Owner | GlobalRole::Admin) {
            return Err(forbidden_error());
        }
        if !single_credential(principal, headers) {
            return Err(insufficient_scope_error(
                "A single unrestricted administrator credential is required.",
            ));
        }
        Ok((actor, MutationCredential::new(principal, headers)?))
    });
    if authorized.is_err() {
        let identity = require_actor(principal).map_or_else(
            |_| {
                principal
                    .agent_token_id
                    .map_or_else(AuditActor::anonymous, |t| {
                        AuditActor::agent_token(t.as_uuid())
                    })
            },
            |actor| actor.audit_actor(),
        );
        state
            .auth()
            .record_audit(
                &AuditRecord::custom(identity, action)
                    .with_request_id(context.request_id)
                    .with_outcome(AuditOutcome::Denied),
            )
            .await?;
    }
    authorized
}
