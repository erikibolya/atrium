//! Projects, memberships, roles, agent instances and project-scoped RBAC routes (P1-04).
//!
//! Routes mounted under `/api/v1`:
//!
//! - `GET|POST /api/v1/projects`
//! - `GET|PATCH /api/v1/projects/{project_id}`
//! - `POST /api/v1/projects/{project_id}/archive`
//! - `GET|POST /api/v1/projects/{project_id}/memberships`
//! - `PATCH|DELETE /api/v1/projects/{project_id}/memberships/{account_id}`
//! - `GET|POST /api/v1/projects/{project_id}/roles`
//! - `PATCH /api/v1/projects/{project_id}/roles/{role_id}`
//! - `GET|POST /api/v1/projects/{project_id}/agents`
//! - `PATCH /api/v1/projects/{project_id}/agents/{agent_id}`
//!
//! Authorization is delegated to [`crate::authz::AccessPolicy`] only; handlers never contain
//! ad-hoc role matrices. Project creation is allowed for every active authenticated account and
//! adds the creator as a `manager`; the seeded system role definitions are `orchestrator`,
//! `designer`, `programmer`, `reviewer` and `qa` (`is_system = true`), and new projects receive
//! the default Development team roster (Aria orchestrator, Milo programmer, Nova designer, Vera
//! reviewer, Quinn QA). Aria is the singleton system-managed Orchestrator and cannot be created
//! again, disabled, deleted or role-changed.
//!
//! Project list visibility: global `owner`/`admin` see all projects; global `member` accounts see
//! only projects with their membership row. Lists default to active projects and include
//! archived projects only when `status=archived` is requested (documented filter behavior; there
//! is no combined status wildcard in the P1-07 query DTO). Archived projects remain readable and
//! reject mutating endpoints with `409 conflict`.
//!
//! Baseline schema constraints and deviations:
//!
//! - `projects`, `roles` and `agent_instances` have no `revision` column in the P1-01 baseline,
//!   so wire `revision` is the documented placeholder `1` and `ETag: W/"1"`; `If-Match` /
//!   `expected_revision` are enforced against that value and stale values return
//!   `409 revision_conflict` with `details.revision = 1`.
//! - `roles` and `agent_instances` are disabled rather than hard-deleted where applicable; there
//!   are no DELETE routes in the P1-07 contracts. Agent instances are disabled through
//!   `PATCH .../agents/{agent_id}` (`status: "disabled"`), and role definitions keep their
//!   immutable `key`/`system`/`status` protection (only name/description can change). Role
//!   disable/delete routes await a contract extension and are recorded in the P1-04 handoff.
//! - Worker registration protocol routes are owned by P2-02; P1-04 verifies the baseline
//!   `workers` registration constraints in its DB tests without adding worker protocol routes.
//!
//! P1-04 owns this module and mounts its routes through [`router`]. Shared server wiring lives in
//! `lib.rs` and must not be edited concurrently by this module's owner.

pub(crate) mod access;
mod handlers_agents;
mod handlers_memberships;
mod handlers_projects;
mod handlers_roles;
pub(crate) mod http;
pub mod roster;
mod store;
pub(crate) use store::{parse_global_role, parse_project_role, parse_project_status};

use axum::Router;

use crate::AppState;

/// Command context is informational. Only the checkout protocol can authorize
/// the actual Git destination. Do not copy a partial signed URL into a prompt.
pub(crate) fn command_repository_url(value: Option<&str>) -> Option<String> {
    use atrium_core::redaction::{REDACTED, redact_text};
    let url = value.filter(|v| !v.trim().is_empty())?;
    if atrium_contracts::validation::is_valid_repository_url(url) && redact_text(url) == url {
        Some(url.to_owned())
    } else {
        Some(REDACTED.to_owned())
    }
}

/// Normalizes an optional configured model reference to canonical `provider/id#variant` form.
///
/// Only whitespace around the reference and its components is normalized; invalid references are
/// preserved (trimmed) so the worker fails closed with an explicit unavailable-model explanation
/// instead of silently falling back to another provider/model.
pub(crate) fn normalize_model_reference(value: Option<&str>) -> Option<String> {
    let trimmed = value.map(str::trim).filter(|value| !value.is_empty())?;
    let (reference, variant) = match trimmed.split_once('#') {
        Some((reference, variant)) => {
            let variant = variant.trim();
            if variant.is_empty() {
                return Some(trimmed.to_owned());
            }
            (reference.trim(), Some(variant))
        }
        None => (trimmed, None),
    };
    let Some((provider, id)) = reference.split_once('/') else {
        return Some(trimmed.to_owned());
    };
    let provider = provider.trim();
    let id = id.trim();
    if provider.is_empty() || id.is_empty() {
        return Some(trimmed.to_owned());
    }
    let mut normalized = format!("{provider}/{id}");
    if let Some(variant) = variant {
        normalized.push('#');
        normalized.push_str(variant);
    }
    Some(normalized)
}

/// Returns the projects/memberships/roles/agents router merged by `build_router`.
pub fn router() -> Router<AppState> {
    Router::new()
        .merge(handlers_projects::router())
        .merge(handlers_memberships::router())
        .merge(handlers_roles::router())
        .merge(handlers_agents::router())
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}
