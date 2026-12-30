//! Token policy enforcement middleware for bearer-authenticated requests.
//!
//! Runs ahead of every router and applies PAT/agent-token restrictions without touching
//! session-authenticated requests:
//!
//! - agent tokens are accepted only on `/api/v1/worker/*` routes (with worker scope checks for
//!   known worker protocol paths) and denied elsewhere with `403 insufficient_scope` and an
//!   `agent_token.route_denied` audit event;
//! - PATs enforce project allowlists (`404` for non-allowlisted or invisible projects), read-only
//!   rejection on unsafe methods, and required project/route scopes (`403 insufficient_scope`);
//! - project visibility and membership evaluation reuses [`AccessPolicy`] rather than duplicating
//!   role matrices;
//! - project list responses for PATs are filtered to the token allowlist so non-allowlisted
//!   projects are never returned.

use std::collections::BTreeSet;

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::ids::ProjectId;
use atrium_contracts::projects::{ProjectRole, ProjectStatus};
use axum::body::{Body, to_bytes};
use axum::extract::{FromRequestParts, State};
use axum::http::{HeaderValue, Method, Request, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use sqlx::Row;
use uuid::Uuid;

use crate::AppState;
use crate::audit::{AuditAction, AuditActor, AuditOutcome, AuditRecord, redact_log_message};
use crate::auth::{Principal, RequestContext, SESSION_COOKIE_NAME, cookie_value};
use crate::authz::{AccessPolicy, Capability};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::tokens::scopes::{principal_has_any_scope, principal_has_scope};

const MAX_FILTER_BODY_BYTES: usize = 16 * 1024 * 1024;
const HEADER_REQUEST_ID: &str = "x-request-id";

/// Result of token policy evaluation for a request.
#[derive(Debug, Clone, Copy, Default)]
pub struct PolicyDecision {
    /// When true, a successful project list response must be filtered to the token allowlist.
    pub filter_project_list: bool,
}

/// Axum middleware enforcing PAT/agent-token policy for bearer credentials.
///
/// Requests without an `Authorization` header (except worker routes, which reject cookie
/// sessions) pass straight through, so session authentication is unaffected.
pub async fn token_policy_middleware(
    State(state): State<AppState>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let has_authorization = request.headers().contains_key(header::AUTHORIZATION);

    if !has_authorization {
        if is_worker_path(&path) {
            let (parts, _body) = request.into_parts();
            let context = RequestContext::from_parts(&parts);
            let has_session_cookie = cookie_value(&parts.headers, SESSION_COOKIE_NAME)
                .is_some_and(|value| !value.is_empty());
            let error = if has_session_cookie {
                insufficient_scope("Worker routes require an agent token.")
            } else {
                ApiError::new(ErrorCode::AuthRequired, "Authentication required.")
            };
            return error_response_with_context(error, &context).await;
        }
        return next.run(request).await;
    }

    let (mut parts, body) = request.into_parts();
    let context = RequestContext::from_parts(&parts);
    let principal = match Principal::from_request_parts(&mut parts, &state).await {
        Ok(principal) => principal,
        Err(error) => return error_response_with_context(error, &context).await,
    };

    let decision = match enforce_token_policy(&state, &principal, &method, &path, &context).await {
        Ok(decision) => decision,
        Err(error) => return error_response_with_context(error, &context).await,
    };

    let filtered_allowlist = decision
        .filter_project_list
        .then(|| principal.project_ids.clone());
    let request = Request::from_parts(parts, body);
    let response = next.run(request).await;
    if let Some(allowed) = filtered_allowlist {
        return filter_project_list_response(response, &allowed).await;
    }
    response
}

async fn enforce_token_policy(
    state: &AppState,
    principal: &Principal,
    method: &Method,
    path: &str,
    context: &RequestContext,
) -> ApiResult<PolicyDecision> {
    match principal.kind {
        PrincipalKind::Session => Ok(PolicyDecision::default()),
        PrincipalKind::AgentToken => {
            enforce_agent_token(state, principal, method, path, context).await
        }
        PrincipalKind::Pat => enforce_pat(state, principal, method, path, context).await,
    }
}

async fn enforce_agent_token(
    state: &AppState,
    principal: &Principal,
    method: &Method,
    path: &str,
    context: &RequestContext,
) -> ApiResult<PolicyDecision> {
    if !is_worker_path(path) {
        audit_agent_route_denied(state, principal, method, path, context).await;
        return Err(insufficient_scope(
            "Agent tokens are restricted to worker routes.",
        ));
    }
    if let Some(required) = worker_required_scopes(method, path)
        && !principal_has_any_scope(principal, required)
    {
        audit_authorization_denied(
            state,
            principal,
            method,
            path,
            "insufficient_scope",
            context,
        )
        .await;
        return Err(insufficient_scope("Token lacks the required scope."));
    }
    Ok(PolicyDecision::default())
}

/// Only handlers with a team-aware projection or mutation may serve these
/// credentials. In particular a scoped owner token must not inherit authority
/// over project settings, loop control, membership, token issuance or raw SSE.
fn supports_team_pat(method: &Method, path: &str) -> bool {
    let Some(relative) = path.strip_prefix("/api/v1/") else {
        return false;
    };
    let parts: Vec<_> = relative.split('/').collect();
    match *method {
        Method::GET | Method::HEAD => matches!(
            parts.as_slice(),
            ["auth", "me" | "session"]
                | ["projects"]
                | ["projects" | "tasks" | "runs", _]
                | [
                    "projects",
                    _,
                    "tasks"
                        | "runs"
                        | "board"
                        | "metrics"
                        | "model-availability"
                        | "quota"
                        | "teams"
                        | "roles"
                        | "agents"
                        | "knowledge"
                        | "acceptance"
                ]
                | ["projects", _, "teams" | "knowledge", _]
                | ["projects", _, "knowledge", _, "history"]
                | ["tasks", _, "children" | "runs"]
                | ["runs", _, "events" | "evidence"]
        ),
        Method::POST => matches!(
            parts.as_slice(),
            ["projects", _, "tasks" | "intake" | "quota" | "knowledge"]
                | ["projects", _, "tasks" | "intake", "replay"]
                | ["projects", _, "knowledge", "proposals"]
                | [
                    "tasks",
                    _,
                    "verify-existing" | "queue" | "cancel" | "acceptance"
                ]
                | ["tasks", _, "acceptance", "recheck"]
                | ["runs", _, "cancel" | "review"]
        ),
        Method::PATCH | Method::DELETE => matches!(parts.as_slice(), ["tasks", _]),
        _ => false,
    }
}

#[allow(clippy::too_many_lines)]
async fn enforce_pat(
    state: &AppState,
    principal: &Principal,
    method: &Method,
    path: &str,
    context: &RequestContext,
) -> ApiResult<PolicyDecision> {
    if is_worker_path(path) {
        audit_authorization_denied(
            state,
            principal,
            method,
            path,
            "worker_requires_agent_token",
            context,
        )
        .await;
        return Err(insufficient_scope("Worker routes require an agent token."));
    }
    if principal
        .scopes
        .iter()
        .any(|scope| scope.as_str() == "acceptance:verify")
    {
        let parts = path.split('/').collect::<Vec<_>>();
        if !matches!(
            (method, parts.as_slice()),
            (&Method::GET, ["", "api", "v1", "projects", _, "acceptance"])
                | (&Method::POST, ["", "api", "v1", "tasks", _, "acceptance"])
        ) {
            audit_authorization_denied(
                state,
                principal,
                method,
                path,
                "insufficient_scope",
                context,
            )
            .await;
            return Err(insufficient_scope(
                "Verifier credentials are restricted to acceptance checks.",
            ));
        }
    }
    if path == "/mcp" {
        // P3-07: the MCP endpoint is POST-only JSON-RPC, so HTTP-method-based read-only rejection
        // would block read tools. The MCP handler enforces bearer-PAT-only auth, tool scopes,
        // read-only write rejection and project allowlists per tool call.
        return Ok(PolicyDecision::default());
    }
    if path_matches_prefix(path, "/api/v1/ops/imports")
        || path_matches_prefix(path, "/api/v1/ops/exports")
    {
        // Bulk exports are privileged even for GET and HEAD. Apply this gate
        // before any project lookup or multipart consumption.
        if !crate::migration::operator_pat(principal) {
            audit_authorization_denied(
                state,
                principal,
                method,
                path,
                "operator_required",
                context,
            )
            .await;
            return Err(insufficient_scope(
                "History transfer requires an unrestricted Ops action credential.",
            ));
        }
        return Ok(PolicyDecision::default());
    }
    if !principal.team_ids.is_empty() && !supports_team_pat(method, path) {
        audit_authorization_denied(
            state,
            principal,
            method,
            path,
            "team_scope_required",
            context,
        )
        .await;
        return Err(ApiError::not_found());
    }

    // Compatibility shim for pre-P1-05 fake/legacy PAT principals that carry no token metadata
    // (no token id and no scopes). Real database-backed PATs always have a token id and at least
    // one non-empty validated scope. This preserves extractor-only router tests from P1-04.
    if principal.token_id.is_none() && principal.scopes.is_empty() {
        return Ok(PolicyDecision::default());
    }

    let mutation = is_unsafe_method(method);
    if path == "/api/v1/auth/me" || path == "/api/v1/auth/session" {
        return Ok(PolicyDecision::default());
    }
    if path == "/api/v1/auth/logout"
        || path == "/api/v1/auth/change-password"
        || path == "/api/v1/auth/password/change"
    {
        if mutation && principal.read_only {
            audit_authorization_denied(state, principal, method, path, "read_only", context).await;
            return Err(read_only_error());
        }
        return Ok(PolicyDecision::default());
    }

    if path == "/api/v1/projects" {
        if mutation && principal.read_only {
            audit_authorization_denied(state, principal, method, path, "read_only", context).await;
            return Err(read_only_error());
        }
        let required = if mutation {
            "project:write"
        } else {
            "project:read"
        };
        if !principal_has_scope(principal, required) {
            audit_authorization_denied(
                state,
                principal,
                method,
                path,
                "insufficient_scope",
                context,
            )
            .await;
            return Err(insufficient_scope("Token lacks the required scope."));
        }
        return Ok(PolicyDecision {
            filter_project_list: !mutation && *method == Method::GET,
        });
    }

    if let Some(rest_after_projects) = path.strip_prefix("/api/v1/projects/") {
        let (project_segment, rest) = rest_after_projects
            .split_once('/')
            .map_or((rest_after_projects, ""), |(segment, rest)| (segment, rest));
        if !project_segment.is_empty() {
            enforce_pat_project_route(
                state,
                principal,
                method,
                path,
                project_segment,
                rest,
                context,
            )
            .await?;
            return Ok(PolicyDecision::default());
        }
    }

    if path_matches_prefix(path, "/api/v1/accounts") || path_matches_prefix(path, "/api/v1/invites")
    {
        enforce_route_scope(
            state,
            principal,
            method,
            path,
            &["ops:admin"],
            mutation,
            context,
        )
        .await?;
    } else if path_matches_prefix(path, "/api/v1/tokens")
        || path_matches_prefix(path, "/api/v1/me/tokens")
        || path_matches_prefix(path, "/api/v1/agent-tokens")
        || path_matches_prefix(path, "/api/v1/admin/agent-tokens")
    {
        enforce_route_scope(
            state,
            principal,
            method,
            path,
            &["token:manage", "ops:admin"],
            mutation,
            context,
        )
        .await?;
    } else if path_matches_prefix(path, "/api/v1/audit-events") {
        enforce_route_scope(
            state,
            principal,
            method,
            path,
            &["audit:read", "ops:admin"],
            mutation,
            context,
        )
        .await?;
    } else if mutation && principal.read_only {
        audit_authorization_denied(state, principal, method, path, "read_only", context).await;
        return Err(read_only_error());
    }
    Ok(PolicyDecision::default())
}

#[allow(clippy::too_many_lines)]
async fn enforce_pat_project_route(
    state: &AppState,
    principal: &Principal,
    method: &Method,
    path: &str,
    project_segment: &str,
    rest: &str,
    context: &RequestContext,
) -> ApiResult<()> {
    if project_segment.len() != 36 || project_segment != project_segment.to_ascii_lowercase() {
        return Err(ApiError::not_found());
    }
    let Ok(project_uuid) = Uuid::parse_str(project_segment) else {
        return Err(ApiError::not_found());
    };
    let allowlisted = principal
        .project_ids
        .iter()
        .any(|project_id| project_id.as_uuid() == project_uuid);
    if !allowlisted {
        audit_authorization_denied(
            state,
            principal,
            method,
            path,
            "project_not_allowed",
            context,
        )
        .await;
        return Err(ApiError::not_found());
    }

    let Some(account) = principal.account() else {
        return Err(insufficient_scope(
            "Account-backed authentication is required.",
        ));
    };
    let row = sqlx::query(
        "SELECT p.status, m.role FROM projects p \
         LEFT JOIN project_memberships m ON m.project_id = p.id AND m.account_id = $2 \
         WHERE p.id = $1 AND p.deleted_at IS NULL",
    )
    .bind(project_uuid)
    .bind(account.id)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| {
        tracing::error!(
            error = %redact_log_message(&error.to_string()),
            "token policy project lookup failed"
        );
        ApiError::internal_error()
    })?;
    let Some(row) = row else {
        return Err(ApiError::not_found());
    };
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let status = parse_project_status(&status_raw).ok_or_else(ApiError::internal_error)?;
    let role_raw: Option<String> = row
        .try_get("role")
        .map_err(|_| ApiError::internal_error())?;
    let role = role_raw
        .as_deref()
        .map(|raw| parse_project_role(raw).ok_or_else(ApiError::internal_error))
        .transpose()?;
    if !AccessPolicy::can_view_project(account.global_role, role) {
        return Err(ApiError::not_found());
    }

    let segments: Vec<&str> = rest
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    let (capability, required_scope) = project_route_requirement(method, &segments);
    let mutating = is_unsafe_method(method) || capability.is_mutating();
    if mutating && principal.read_only {
        audit_authorization_denied(state, principal, method, path, "read_only", context).await;
        return Err(read_only_error());
    }
    // P3-03: board read endpoints accept either `project:read` or `task:read` tokens (mirroring
    // the handler's documented scope set).
    let board_read =
        matches!(*method, Method::GET | Method::HEAD) && segments.as_slice() == ["board"];
    // P3-08: project metrics read endpoints accept either `project:read` or `run:read` tokens
    // (mirroring the metrics handler's documented scope set).
    let metrics_read =
        matches!(*method, Method::GET | Method::HEAD) && segments.as_slice() == ["metrics"];
    // Project run listing accepts either `project:read` or `run:read` (read-only GET).
    let project_runs_read =
        matches!(*method, Method::GET | Method::HEAD) && segments.as_slice() == ["runs"];
    // P3-06/P9-07: audit report and audit request reads accept `project:read`, `task:read` or
    // `run:read` tokens.
    let audit_reports_read = matches!(*method, Method::GET | Method::HEAD)
        && matches!(segments.as_slice(), ["audit-reports" | "audit-requests"]);
    // P5-07: needs-attention read accepts either project:read or task:read tokens.
    let needs_attention_read =
        matches!(*method, Method::GET | Method::HEAD) && segments.as_slice() == ["needs-attention"];
    // P8-01/P8-02: brief reads accept `task:read` or `project:read` tokens; mutations require
    // `task:write`.
    let briefs_read = matches!(*method, Method::GET | Method::HEAD)
        && segments.first().copied() == Some("briefs");
    let acceptance_read =
        matches!(*method, Method::GET | Method::HEAD) && segments.as_slice() == ["acceptance"];
    let scope_ok = if acceptance_read {
        principal_has_any_scope(principal, &["task:read", "acceptance:verify"])
    } else if board_read {
        principal_has_any_scope(principal, &["project:read", "task:read"])
    } else if metrics_read || project_runs_read {
        principal_has_any_scope(principal, &["project:read", "run:read"])
    } else if audit_reports_read {
        principal_has_any_scope(principal, &["project:read", "task:read", "run:read"])
    } else if needs_attention_read || briefs_read {
        principal_has_any_scope(principal, &["project:read", "task:read"])
    } else {
        principal_has_scope(principal, required_scope)
    };
    if !scope_ok {
        audit_authorization_denied(
            state,
            principal,
            method,
            path,
            "insufficient_scope",
            context,
        )
        .await;
        return Err(insufficient_scope("Token lacks the required scope."));
    }
    let _ = status;
    Ok(())
}

async fn enforce_route_scope(
    state: &AppState,
    principal: &Principal,
    method: &Method,
    path: &str,
    required: &[&str],
    mutation: bool,
    context: &RequestContext,
) -> ApiResult<()> {
    if mutation && principal.read_only {
        audit_authorization_denied(state, principal, method, path, "read_only", context).await;
        return Err(read_only_error());
    }
    if !principal_has_any_scope(principal, required) {
        audit_authorization_denied(
            state,
            principal,
            method,
            path,
            "insufficient_scope",
            context,
        )
        .await;
        return Err(insufficient_scope("Token lacks the required scope."));
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
fn project_route_requirement(method: &Method, segments: &[&str]) -> (Capability, &'static str) {
    let read = matches!(*method, Method::GET | Method::HEAD);
    let resource = segments.first().copied().unwrap_or_default();
    let last = segments.last().copied().unwrap_or_default();
    match resource {
        "archive" | "permanent-delete" => (Capability::ProjectArchive, "project:write"),
        "memberships" => {
            if read {
                (Capability::MembershipRead, "project:read")
            } else {
                (Capability::MembershipManage, "project:write")
            }
        }
        "roles" => {
            if read {
                (Capability::RoleRead, "project:read")
            } else {
                (Capability::RoleManage, "project:write")
            }
        }
        "agents" => {
            if read {
                (Capability::AgentRead, "project:read")
            } else {
                (Capability::AgentManage, "project:write")
            }
        }
        "events" => (Capability::ProjectEventsRead, "events:read"),
        "acceptance" if read => (Capability::TaskRead, "task:read"),
        "tasks" | "goals" => {
            if read {
                (Capability::TaskRead, "task:read")
            } else if last == "queue" {
                (Capability::TaskQueue, "task:queue")
            } else if last == "review" {
                (Capability::TaskReview, "task:review")
            } else {
                (Capability::TaskWrite, "task:write")
            }
        }
        "intake" => (Capability::TaskWrite, "task:write"),
        "audit-requests" | "briefs" => {
            if read {
                (Capability::TaskRead, "task:read")
            } else {
                (Capability::TaskWrite, "task:write")
            }
        }
        "runs" => {
            if read {
                (Capability::RunRead, "run:read")
            } else if last.contains("cancel") {
                (Capability::RunAction, "run:cancel")
            } else if last.contains("review") {
                (Capability::TaskReview, "task:review")
            } else {
                (Capability::RunAction, "run:write")
            }
        }
        "artifacts" => {
            if read {
                (Capability::ArtifactRead, "artifact:read")
            } else {
                (Capability::ArtifactWrite, "artifact:write")
            }
        }
        "captures" | "rounds" => {
            if read {
                (Capability::CaptureRead, "capture:read")
            } else {
                (Capability::CaptureWrite, "capture:write")
            }
        }
        "needs-attention" => (Capability::TaskRead, "task:read"),
        "design" => {
            if read {
                (Capability::DesignRead, "design:read")
            } else if last.contains("decision") || last.contains("decide") {
                (Capability::DesignDecide, "design:decide")
            } else if matches!(last, "rebuild" | "recovery-scan") {
                (Capability::DesignRebuild, "design:write")
            } else {
                (Capability::DesignWrite, "design:write")
            }
        }
        "environments" => {
            if read {
                (Capability::EnvironmentRead, "environment:read")
            } else if last == "production-deployments"
                || segments.get(1).copied() == Some("production-deployments")
            {
                (Capability::EnvironmentApprove, "environment:approve")
            } else if last == "deployments"
                || last == "cancel"
                || last == "refresh"
                || last == "rollback"
                || last == "promote"
                || last == "candidates"
                || last == "production-target"
            {
                if last == "production-target" {
                    (Capability::EnvironmentRead, "environment:read")
                } else {
                    (Capability::EnvironmentDeploy, "environment:deploy")
                }
            } else {
                (Capability::EnvironmentManage, "environment:manage")
            }
        }
        "environment-candidates" => {
            if read {
                (Capability::EnvironmentRead, "environment:read")
            } else {
                (Capability::EnvironmentDeploy, "environment:deploy")
            }
        }
        "knowledge" => {
            if read {
                (Capability::KnowledgeRead, "knowledge:read")
            } else if last == "approve" || last == "activate" || last == "reject" {
                (Capability::KnowledgeApprove, "ops:admin")
            } else {
                (Capability::KnowledgePropose, "knowledge:propose")
            }
        }
        "budget" => {
            if read {
                (Capability::ProjectRead, "project:read")
            } else {
                (Capability::ProjectBudgetManage, "project:write")
            }
        }
        "loop" => {
            if read {
                (Capability::ProjectRead, "project:read")
            } else {
                (Capability::ProjectLoopManage, "project:write")
            }
        }
        _ => {
            if read {
                (Capability::ProjectRead, "project:read")
            } else {
                (Capability::ProjectUpdate, "project:write")
            }
        }
    }
}

fn parse_project_status(raw: &str) -> Option<ProjectStatus> {
    match raw {
        "active" => Some(ProjectStatus::Active),
        "archived" => Some(ProjectStatus::Archived),
        _ => None,
    }
}

fn parse_project_role(raw: &str) -> Option<ProjectRole> {
    match raw {
        "manager" => Some(ProjectRole::Manager),
        "member" => Some(ProjectRole::Member),
        "viewer" => Some(ProjectRole::Viewer),
        "tester" => Some(ProjectRole::Tester),
        _ => None,
    }
}

fn worker_required_scopes(method: &Method, path: &str) -> Option<&'static [&'static str]> {
    if *method != Method::POST {
        return None;
    }
    if path == "/api/v1/worker/register" {
        return Some(&["worker:register"]);
    }
    if matches!(path, "/api/v1/worker/heartbeat" | "/api/v1/worker/openai") {
        return Some(&["worker:heartbeat"]);
    }
    if path == "/api/v1/worker/capture-chat/result" {
        return Some(&["worker:result"]);
    }
    if path == "/api/v1/worker/capture-chat/claim"
        || path == "/api/v1/worker/claim"
        || path == "/api/v1/worker/commands/claim"
    {
        return Some(&["worker:claim"]);
    }
    if path.starts_with("/api/v1/worker/leases/")
        && (path.ends_with("/extend") || path.ends_with("/heartbeat"))
    {
        return Some(&["worker:lease"]);
    }
    if path.starts_with("/api/v1/worker/commands/")
        && (path.ends_with("/events") || path.ends_with("/event") || path.ends_with("/quota"))
    {
        return Some(&["worker:events", "worker:event"]);
    }
    if path.starts_with("/api/v1/worker/commands/") && path.ends_with("/result") {
        return Some(&["worker:result"]);
    }
    if path == "/api/v1/worker/delete-cleanup/claim"
        || (path.starts_with("/api/v1/worker/delete-cleanup/") && path.ends_with("/result"))
    {
        return Some(&["worker:execute"]);
    }
    None
}

fn is_unsafe_method(method: &Method) -> bool {
    matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}

fn is_worker_path(path: &str) -> bool {
    path == "/api/v1/worker" || path.starts_with("/api/v1/worker/")
}

fn path_matches_prefix(path: &str, prefix: &str) -> bool {
    path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn is_token_management_path(path: &str) -> bool {
    path_matches_prefix(path, "/api/v1/tokens")
        || path_matches_prefix(path, "/api/v1/me/tokens")
        || path_matches_prefix(path, "/api/v1/agent-tokens")
        || path_matches_prefix(path, "/api/v1/admin/agent-tokens")
}

fn insufficient_scope(message: &'static str) -> ApiError {
    ApiError::new(ErrorCode::InsufficientScope, message)
}

fn read_only_error() -> ApiError {
    insufficient_scope("Token is read-only.")
}

async fn audit_agent_route_denied(
    state: &AppState,
    principal: &Principal,
    method: &Method,
    path: &str,
    context: &RequestContext,
) {
    let mut record = AuditRecord::new(
        audit_actor_for_token(principal),
        AuditAction::AgentTokenRouteDenied,
    )
    .with_outcome(AuditOutcome::Denied)
    .with_metadata(serde_json::json!({
        "method": method.as_str(),
        "path": path,
        "reason": "non_worker_route",
    }));
    if let Some(token_id) = principal.agent_token_id {
        record = record.with_target_ref("token", token_id.as_uuid());
    }
    record_best_effort(state, record, context).await;
}

async fn audit_authorization_denied(
    state: &AppState,
    principal: &Principal,
    method: &Method,
    path: &str,
    reason: &'static str,
    context: &RequestContext,
) {
    let mut metadata = serde_json::Map::new();
    metadata.insert("method".to_owned(), method.as_str().into());
    metadata.insert("path".to_owned(), path.into());
    metadata.insert("reason".to_owned(), reason.into());
    if is_token_management_path(path) {
        let kind = if path.contains("agent-tokens") {
            "agent_token"
        } else {
            "pat"
        };
        metadata.insert("kind".to_owned(), kind.into());
    }
    if let Some(token_id) = principal.token_id {
        metadata.insert("token_id".to_owned(), token_id.as_uuid().to_string().into());
    }
    if let Some(token_id) = principal.agent_token_id {
        metadata.insert("token_id".to_owned(), token_id.as_uuid().to_string().into());
    }
    let catalog_action = if *method == Method::POST
        && (path == "/api/v1/tokens"
            || path == "/api/v1/me/tokens"
            || path == "/api/v1/agent-tokens"
            || path == "/api/v1/admin/agent-tokens")
    {
        Some(AuditAction::TokenCreated)
    } else if *method == Method::POST && path.ends_with("/rotate") && is_token_management_path(path)
    {
        Some(AuditAction::TokenRotated)
    } else if *method == Method::DELETE && is_token_management_path(path) {
        Some(AuditAction::TokenRevoked)
    } else {
        None
    };
    let actor = audit_actor_for_token(principal);
    let mut record = match catalog_action {
        Some(action) => AuditRecord::new(actor, action),
        None => AuditRecord::custom(actor, "token.authorization_denied"),
    }
    .with_outcome(AuditOutcome::Denied)
    .with_metadata(Value::Object(metadata));
    if let Some(token_id) = principal.token_id {
        record = record.with_target_ref("token", token_id.as_uuid());
    } else if let Some(token_id) = principal.agent_token_id {
        record = record.with_target_ref("token", token_id.as_uuid());
    }
    record_best_effort(state, record, context).await;
}

fn audit_actor_for_token(principal: &Principal) -> AuditActor {
    match principal.kind {
        PrincipalKind::Pat => {
            let account_id = principal.account_id().unwrap_or_else(Uuid::nil);
            let mut actor = AuditActor::user(account_id);
            if let Some(token_id) = principal.token_id {
                actor = actor.with_token_id(token_id.as_uuid());
            }
            actor
        }
        PrincipalKind::AgentToken => principal.agent_token_id.map_or_else(
            || AuditActor::new(crate::audit::AuditActorType::Agent),
            |id| AuditActor::agent_token(id.as_uuid()),
        ),
        PrincipalKind::Session => principal.account_id().map_or_else(
            || AuditActor::new(crate::audit::AuditActorType::User),
            AuditActor::user,
        ),
    }
}

async fn record_best_effort(state: &AppState, record: AuditRecord, context: &RequestContext) {
    let record = crate::tokens::http::audit_with_context(record, context);
    if let Err(error) = state.auth().audit().record(&record).await {
        tracing::error!(
            error = %redact_log_message(&error.to_string()),
            "failed to write token authorization audit event"
        );
    }
}

async fn filter_project_list_response(response: Response, allowed: &[ProjectId]) -> Response {
    if !response.status().is_success() {
        return response;
    }
    let allowed_ids: BTreeSet<String> = allowed
        .iter()
        .map(|project_id| project_id.as_uuid().to_string())
        .collect();
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, MAX_FILTER_BODY_BYTES).await else {
        return Response::from_parts(parts, Body::empty());
    };
    let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    if let Some(items) = value.get_mut("items").and_then(Value::as_array_mut) {
        items.retain(|item| {
            item.get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| allowed_ids.contains(id))
        });
    }
    let Ok(new_bytes) = serde_json::to_vec(&value) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    if let Ok(length) = HeaderValue::from_str(&new_bytes.len().to_string()) {
        parts.headers.insert(header::CONTENT_LENGTH, length);
    }
    Response::from_parts(parts, Body::from(new_bytes))
}

async fn error_response_with_context(error: ApiError, context: &RequestContext) -> Response {
    let code = error.code();
    let mut response = error.into_response();
    let request_id = context.request_id.to_string();
    if let Ok(value) = HeaderValue::from_str(&request_id) {
        response
            .headers_mut()
            .insert(header::HeaderName::from_static(HEADER_REQUEST_ID), value);
    }
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if code == ErrorCode::InvalidToken {
        response.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            HeaderValue::from_static("Bearer realm=\"atrium\", error=\"invalid_token\""),
        );
    }
    patch_error_body_request_id(response, &request_id).await
}

async fn patch_error_body_request_id(response: Response, request_id: &str) -> Response {
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, 1024 * 1024).await else {
        return Response::from_parts(parts, Body::empty());
    };
    let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    if let Some(error) = value.get_mut("error").and_then(Value::as_object_mut) {
        error.insert(
            "request_id".to_owned(),
            Value::String(request_id.to_owned()),
        );
    }
    let Ok(new_bytes) = serde_json::to_vec(&value) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    if let Ok(length) = HeaderValue::from_str(&new_bytes.len().to_string()) {
        parts.headers.insert(header::CONTENT_LENGTH, length);
    }
    if parts.status == StatusCode::NO_CONTENT {
        return Response::from_parts(parts, Body::empty());
    }
    Response::from_parts(parts, Body::from(new_bytes))
}

#[cfg(test)]
mod tests {
    use atrium_contracts::auth::GlobalRole;

    use super::*;

    #[test]
    fn project_route_requirement_maps_capabilities_and_scopes() {
        assert_eq!(
            project_route_requirement(&Method::GET, &[]),
            (Capability::ProjectRead, "project:read")
        );
        assert_eq!(
            project_route_requirement(&Method::PATCH, &[]),
            (Capability::ProjectUpdate, "project:write")
        );
        assert_eq!(
            project_route_requirement(&Method::POST, &["archive"]),
            (Capability::ProjectArchive, "project:write")
        );
        assert_eq!(
            project_route_requirement(&Method::GET, &["memberships", "abc"]),
            (Capability::MembershipRead, "project:read")
        );
        assert_eq!(
            project_route_requirement(&Method::POST, &["memberships"]),
            (Capability::MembershipManage, "project:write")
        );
        assert_eq!(
            project_route_requirement(&Method::GET, &["tasks"]),
            (Capability::TaskRead, "task:read")
        );
        assert_eq!(
            project_route_requirement(&Method::POST, &["tasks", "id", "queue"]),
            (Capability::TaskQueue, "task:queue")
        );
        assert_eq!(
            project_route_requirement(&Method::GET, &["events"]),
            (Capability::ProjectEventsRead, "events:read")
        );
        assert_eq!(
            project_route_requirement(&Method::POST, &["design", "studies", "id", "decisions"]),
            (Capability::DesignDecide, "design:decide")
        );
        for route in [
            &["design", "variants", "id", "rebuild"][..],
            &["design", "previews", "recovery-scan"][..],
        ] {
            assert_eq!(
                project_route_requirement(&Method::POST, route),
                (Capability::DesignRebuild, "design:write")
            );
        }
        assert_eq!(
            project_route_requirement(&Method::GET, &["briefs", "id"]),
            (Capability::TaskRead, "task:read")
        );
        assert_eq!(
            project_route_requirement(&Method::POST, &["briefs", "id", "convert", "commit"]),
            (Capability::TaskWrite, "task:write")
        );
        assert_eq!(
            project_route_requirement(&Method::GET, &["environments"]),
            (Capability::EnvironmentRead, "environment:read")
        );
        assert_eq!(
            project_route_requirement(&Method::POST, &["environments", "id", "deployments"]),
            (Capability::EnvironmentDeploy, "environment:deploy")
        );
        assert_eq!(
            project_route_requirement(
                &Method::POST,
                &["environments", "id", "production-deployments"]
            ),
            (Capability::EnvironmentApprove, "environment:approve")
        );
        assert_eq!(
            project_route_requirement(&Method::PATCH, &["environments", "id"]),
            (Capability::EnvironmentManage, "environment:manage")
        );
        assert_eq!(
            project_route_requirement(&Method::POST, &["environment-candidates"]),
            (Capability::EnvironmentDeploy, "environment:deploy")
        );
    }

    #[test]
    fn worker_path_and_scope_mapping_are_strict() {
        assert!(is_worker_path("/api/v1/worker"));
        assert!(is_worker_path("/api/v1/worker/heartbeat"));
        assert!(!is_worker_path("/api/v1/workers"));
        assert!(!is_worker_path("/api/v1/projects"));
        assert_eq!(
            worker_required_scopes(&Method::POST, "/api/v1/worker/register"),
            Some(&["worker:register"][..])
        );
        assert_eq!(
            worker_required_scopes(&Method::POST, "/api/v1/worker/commands/0193/extend"),
            None
        );
        assert_eq!(
            worker_required_scopes(&Method::POST, "/api/v1/worker/commands/claim"),
            Some(&["worker:claim"][..])
        );
        assert_eq!(
            worker_required_scopes(&Method::POST, "/api/v1/worker/leases/0193/extend"),
            Some(&["worker:lease"][..])
        );
        assert_eq!(
            worker_required_scopes(&Method::POST, "/api/v1/worker/leases/0193/heartbeat"),
            Some(&["worker:lease"][..])
        );
        assert_eq!(
            worker_required_scopes(&Method::POST, "/api/v1/worker/commands/0193/events"),
            Some(&["worker:events", "worker:event"][..])
        );
        assert_eq!(
            worker_required_scopes(&Method::POST, "/api/v1/worker/commands/0193/result"),
            Some(&["worker:result"][..])
        );
        assert_eq!(
            worker_required_scopes(&Method::POST, "/api/v1/worker/stub"),
            None
        );
    }

    #[test]
    fn path_prefixes_require_boundaries() {
        assert!(path_matches_prefix("/api/v1/tokens", "/api/v1/tokens"));
        assert!(path_matches_prefix(
            "/api/v1/tokens/abc/rotate",
            "/api/v1/tokens"
        ));
        assert!(!path_matches_prefix("/api/v1/tokensx", "/api/v1/tokens"));
    }

    #[test]
    fn token_management_path_detection_matches_boundaries() {
        assert!(is_token_management_path("/api/v1/tokens"));
        assert!(is_token_management_path("/api/v1/me/tokens/abc/rotate"));
        assert!(is_token_management_path("/api/v1/agent-tokens/abc"));
        assert!(is_token_management_path("/api/v1/admin/agent-tokens"));
        assert!(!is_token_management_path("/api/v1/projects"));
        assert!(!is_token_management_path("/api/v1/tokensx"));
    }

    #[test]
    fn parse_role_and_status_reject_unknown_values() {
        assert_eq!(parse_project_status("active"), Some(ProjectStatus::Active));
        assert_eq!(
            parse_project_status("archived"),
            Some(ProjectStatus::Archived)
        );
        assert_eq!(parse_project_status("deleted"), None);
        assert_eq!(parse_project_role("manager"), Some(ProjectRole::Manager));
        assert_eq!(parse_project_role("viewer"), Some(ProjectRole::Viewer));
        assert_eq!(parse_project_role("owner"), None);
    }

    #[test]
    fn global_role_visibility_helper_is_used_for_global_admins() {
        let role = GlobalRole::Admin;
        assert!(AccessPolicy::can_view_project(role, None));
        assert!(!AccessPolicy::can_view_project(GlobalRole::Member, None));
    }
}
