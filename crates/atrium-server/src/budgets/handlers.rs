//! HTTP handlers for budget limits and temporary boosts (`/api/v1/projects/{project_id}/...`).

use atrium_contracts::budgets::{
    BoostKind, BoostListQuery, BoostView, CreateBoostRequest, RevokeBoostRequest,
    UpdateBudgetLimitsRequest,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue};
use atrium_core::budget::BudgetLimit;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, post};
use serde::Deserialize;

use crate::AppState;
use crate::api::access::{Actor, authorize_project, lock_and_authorize_project, require_actor};
use crate::api::http::{
    body_validation_failed, database_error, json_ok, parse_if_match, parse_path_uuid,
    query_validation_failed, read_json_body, validate_body,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::budgets::boosts::{
    BoostService, GrantBoostInput, RevokeBoostInput, grant_boost_for_team_in_tx, revoke_boost_in_tx,
};
use crate::budgets::error::BudgetActor;
use crate::budgets::gate::reconcile_waits_in_tx;
use crate::budgets::limits::{
    BudgetLimitService, ReplaceBudgetLimitsInput, TaskBudgetLimitRecord, replace_limits_in_tx,
};
use crate::budgets::status::BudgetStatusService;
use crate::error::{ApiError, ApiResult};

fn parse_query<T: serde::de::DeserializeOwned>(request: &Request) -> ApiResult<T> {
    axum::extract::Query::<T>::try_from_uri(request.uri())
        .map(|query| query.0)
        .map_err(|_| ApiError::malformed_request())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyQuery {}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct BudgetStatusQuery {
    #[serde(default)]
    task_id: Option<uuid::Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateBoostBody {
    #[serde(default)]
    kind: BoostKind,
    slots: u32,
    starts_at: Timestamp,
    expires_at: Timestamp,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    team_id: Option<uuid::Uuid>,
}

fn boost_view_with_team(
    view: BoostView,
    team_id: Option<uuid::Uuid>,
) -> ApiResult<serde_json::Value> {
    let mut value = serde_json::to_value(view).map_err(|_| ApiError::internal_error())?;
    if let Some(team_id) = team_id
        && let Some(object) = value.as_object_mut()
    {
        object.insert(
            "team_id".to_owned(),
            serde_json::Value::String(team_id.to_string()),
        );
    }
    Ok(value)
}

/// Returns the budgets router merged by `build_router`.
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/budgets",
            get(get_budgets).put(put_budgets),
        )
        .route(
            "/api/v1/projects/{project_id}/budgets/status",
            get(get_budget_status),
        )
        .route(
            "/api/v1/projects/{project_id}/boosts",
            get(list_boosts).post(grant_boost),
        )
        .route(
            "/api/v1/projects/{project_id}/boosts/{boost_id}",
            get(get_boost),
        )
        .route(
            "/api/v1/projects/{project_id}/boosts/{boost_id}/revoke",
            post(revoke_boost),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn budget_actor_for(actor: &Actor<'_>, context: &RequestContext) -> BudgetActor {
    BudgetActor::user(
        actor.account_id,
        actor
            .principal
            .token_id
            .map(atrium_contracts::ids::PatId::as_uuid),
        Some(context),
    )
}

async fn get_budgets(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let _query: EmptyQuery = parse_query(&request)?;
    let service = BudgetLimitService::new(state.pool().clone());
    let record = service.get_limits(project_id).await?;
    let view = record.to_view()?;
    json_ok(&view, Some(record.revision))
}

async fn get_budget_status(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let query: BudgetStatusQuery = parse_query(&request)?;
    if let Some(task_id) = query.task_id {
        let exists: Option<i32> =
            sqlx::query_scalar("SELECT 1 FROM tasks WHERE id = $1 AND project_id = $2")
                .bind(task_id)
                .bind(project_id)
                .fetch_optional(state.pool())
                .await
                .map_err(|error| database_error(&error))?;
        if exists.is_none() {
            return Err(ApiError::not_found());
        }
    }
    let service = BudgetStatusService::new(state.pool().clone());
    let now = state.auth().now();
    let view = service.status(project_id, query.task_id, now).await?;
    json_ok(&view, None)
}

#[allow(clippy::too_many_lines)]
async fn put_budgets(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectBudgetManage,
        &["project:write"],
    )
    .await?;
    let if_match = parse_if_match(request.headers())?;
    let body: UpdateBudgetLimitsRequest = read_json_body(request).await?;
    validate_body(&body)?;

    if !body.task_limits.is_empty() {
        let mut issues = Vec::new();
        for (index, entry) in body.task_limits.iter().enumerate() {
            let exists: Option<i32> =
                sqlx::query_scalar("SELECT 1 FROM tasks WHERE id = $1 AND project_id = $2")
                    .bind(entry.task_id.as_uuid())
                    .bind(project_id)
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(|error| database_error(&error))?;
            if exists.is_none() {
                issues.push(ValidationIssue::body(
                    format!("/task_limits/{index}/task_id"),
                    "invalid_reference",
                    "Task must belong to the project.",
                ));
            }
        }
        if !issues.is_empty() {
            return Err(body_validation_failed(issues));
        }
    }

    let budget_actor = budget_actor_for(&actor, &context);
    let input = ReplaceBudgetLimitsInput {
        project_limit: BudgetLimit::new(body.project_limit_micros, body.project_limit_tokens),
        daily_limit: BudgetLimit::new(body.daily_limit_micros, body.daily_limit_tokens),
        task_limits: body
            .task_limits
            .iter()
            .map(|entry| TaskBudgetLimitRecord {
                task_id: entry.task_id.as_uuid(),
                limit: BudgetLimit::new(entry.limit_micros, entry.limit_tokens),
            })
            .collect(),
        expected_revision: body.expected_revision,
        if_match,
    };
    let now = state.auth().now();
    let record = replace_limits_in_tx(
        &mut tx,
        project_id,
        &input,
        now,
        Some(actor.account_id),
        &budget_actor,
    )
    .await?;
    reconcile_waits_in_tx(&mut tx, project_id, now, &budget_actor).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view = record.to_view()?;
    json_ok(&view, Some(record.revision))
}

async fn list_boosts(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let query: BoostListQuery = parse_query(&request)?;
    query.validate().map_err(query_validation_failed)?;
    let service = BoostService::new(state.pool().clone());
    let now = state.auth().now();
    let page = service.list_boosts(project_id, &query, now).await?;
    let mut value = serde_json::to_value(&page).map_err(|_| ApiError::internal_error())?;
    if let Some(items) = value
        .get_mut("items")
        .and_then(serde_json::Value::as_array_mut)
    {
        for item in items {
            if let Some(id) = item.get("id").and_then(serde_json::Value::as_str)
                && let Ok(boost_id) = uuid::Uuid::parse_str(id)
            {
                let team_id: Option<uuid::Uuid> = sqlx::query_scalar(
                    "SELECT team_id FROM temporary_boosts WHERE id = $1 AND project_id = $2",
                )
                .bind(boost_id)
                .bind(project_id)
                .fetch_optional(state.pool())
                .await
                .map_err(|error| database_error(&error))?
                .flatten();
                if let Some(team_id) = team_id
                    && let Some(object) = item.as_object_mut()
                {
                    object.insert(
                        "team_id".to_owned(),
                        serde_json::Value::String(team_id.to_string()),
                    );
                }
            }
        }
    }
    json_ok(&value, None)
}

async fn grant_boost(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectBudgetManage,
        &["project:write"],
    )
    .await?;
    let body: CreateBoostBody = read_json_body(request).await?;
    let request_body = CreateBoostRequest {
        kind: body.kind,
        slots: body.slots,
        starts_at: body.starts_at,
        expires_at: body.expires_at,
        reason: body.reason.clone(),
    };
    validate_body(&request_body)?;
    let team_id = crate::teams::validate_team_in_project_in_tx(
        &mut tx,
        project_id,
        body.team_id,
        true,
        "/team_id",
    )
    .await?;
    let now = state.auth().now();
    let budget_actor = budget_actor_for(&actor, &context);
    let input = GrantBoostInput::from_request(
        project_id,
        &request_body,
        Some(actor.account_id),
        now,
        budget_actor,
    )?;
    let record = grant_boost_for_team_in_tx(&mut tx, &input, team_id).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view = boost_view_with_team(record.to_view(now)?, record.team_id)?;
    json_ok(&view, None)
}

async fn get_boost(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, boost_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let boost_id = parse_path_uuid(&boost_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let _query: EmptyQuery = parse_query(&request)?;
    let service = BoostService::new(state.pool().clone());
    let now = state.auth().now();
    let record = service.get_boost(project_id, boost_id, now).await?;
    let view = boost_view_with_team(record.to_view(now)?, record.team_id)?;
    json_ok(&view, None)
}

async fn revoke_boost(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, boost_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let boost_id = parse_path_uuid(&boost_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectBudgetManage,
        &["project:write"],
    )
    .await?;
    let body: RevokeBoostRequest = read_json_body(request).await?;
    validate_body(&body)?;
    let now = state.auth().now();
    let budget_actor = budget_actor_for(&actor, &context);
    let input = RevokeBoostInput {
        project_id,
        boost_id,
        reason: body.reason,
        revoked_by: Some(actor.account_id),
        now,
        actor: budget_actor,
    };
    let outcome = revoke_boost_in_tx(&mut tx, &input).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view = boost_view_with_team(outcome.boost.to_view(now)?, outcome.boost.team_id)?;
    json_ok(&view, None)
}
