//! Subscription quota is optional telemetry, outside the queue and budget ledgers.
use crate::{
    AppState,
    api::{
        access::{authorize_project, lock_and_authorize_project, require_actor},
        http::{
            body_validation_failed, conflict_error, database_error, json_ok, parse_path_uuid,
            read_json_body_with_limit,
        },
    },
    auth::Principal,
    authz::Capability,
    error::{ApiError, ApiResult},
    queue::delivery::EVENT_SCOPES,
    tokens::grant::Check,
    worker_api::http::{delivery_error_after, require_bound_worker, require_protocol_header},
};
use atrium_contracts::quota::{
    Boundary, Edge, Manual, Phase, Pool, Reading, Report, Role, Status, View, Window, summarize,
};
use atrium_contracts::validation::ValidationIssue;
use axum::{
    Router,
    extract::{Path, Request, State},
    response::Response,
    routing::{get, post},
};
use sqlx::types::Json;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/quota",
            get(view).post(manual),
        )
        .route("/api/v1/worker/commands/{command_id}/quota", post(report))
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn invalid() -> ApiError {
    body_validation_failed(vec![ValidationIssue::body(
        "/reading",
        "invalid_value",
        "Invalid subscription reading or phase.",
    )])
}

fn now_ms(state: &AppState) -> i64 {
    i64::try_from(state.auth().now().unix_timestamp_nanos() / 1_000_000).unwrap_or_default()
}

fn pool(model: Option<&str>) -> Pool {
    if model.is_some_and(|m| m.starts_with("opencode-go/")) {
        Pool::Go
    } else {
        Pool::Shared
    }
}

fn valid_report(b: &Boundary, edge: Edge, model: Option<&str>, now: i64) -> bool {
    if !(1..=now + 30_000).contains(&b.at_ms) {
        return false;
    }
    if b.status != Status::Available {
        return b.readings.is_empty() && (b.status != Status::Interrupted || edge == Edge::After);
    }
    let mut seen = BTreeSet::new();
    pool(model) == Pool::Go
        && !b.readings.is_empty()
        && b.readings.iter().all(|r| {
            seen.insert(r.window)
                && r.valid(now + 30_000)
                && r.reset_ms.is_some()
                && r.observed_ms.abs_diff(b.at_ms) <= 5_000
                && match edge {
                    Edge::Before => r.observed_ms <= b.at_ms,
                    Edge::After => r.observed_ms >= b.at_ms,
                }
        })
}

#[derive(sqlx::FromRow)]
struct StoredBoundary {
    after_phase: bool,
    orchestration: bool,
    model: Option<String>,
    boundary: Json<Boundary>,
}

async fn report(
    State(state): State<AppState>,
    principal: Principal,
    Path(id): Path<String>,
    req: Request,
) -> ApiResult<Response> {
    let worker = require_bound_worker(&principal)?;
    require_protocol_header(req.headers())?;
    let credential = crate::worker_api::http::worker_credential(&state, &principal, req.headers())?;
    let command = parse_path_uuid(&id)?;
    let input: Report = read_json_body_with_limit(req, 8192).await?;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    let scope = crate::visual_proof::service::load_and_validate_lease(
        &mut tx,
        worker.as_uuid(),
        command,
        input.lease_id,
        &input.lease_token,
        input.run_id,
        state.auth().now(),
    )
    .await?;
    if !principal
        .project_ids
        .iter()
        .any(|id| id.as_uuid() == scope.command.project_id)
    {
        return Err(ApiError::not_found());
    }
    let (orchestration, agent, reviewer): (bool, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT t.kind='implementation' AND lower(coalesce(t.role_key,''))='orchestrator',
                r.dispatched_model, r.dispatched_reviewer_model
         FROM runs r JOIN tasks t ON t.id=r.task_id
         WHERE r.id=$1 AND t.id=$2 AND t.project_id=$3 AND t.kind<>'audit'
           AND ($4::uuid[] IS NULL OR (t.team_id=ANY($4)
              AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id], NULL) <@ $4))",
    )
    .bind(input.run_id)
    .bind(scope.task_id)
    .bind(scope.command.project_id)
    .bind(principal.allowed_team_ids())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| database_error(&e))?
    .ok_or_else(invalid)?;
    scope
        .command
        .authorize_active(&mut tx, &credential, EVENT_SCOPES, Check::Observe)
        .await?;
    let model = if orchestration { agent } else { reviewer }
        .map(|m| crate::runs::evidence::redact_bounded(&m, 256));
    if !valid_report(
        &input.boundary,
        input.edge,
        model.as_deref(),
        now_ms(&state),
    ) {
        return Err(invalid());
    }
    let after = input.edge == Edge::After;
    // Both new and replayed readings can collide with a heartbeat during the
    // final grant check. Leave room for retries within the worker's 500 ms.
    let delivery_error = |error| delivery_error_after(error, 40);
    // Lease validation holds the command row lock through this insert. Compare only the
    // original report: supplementation in the other table must not invalidate a replay.
    let existing: Vec<StoredBoundary> = sqlx::query_as(
        "SELECT after_phase, orchestration, model, boundary FROM subscription_quota WHERE run_id=$1",
    )
    .bind(input.run_id)
    .fetch_all(&mut *tx).await.map_err(|e|database_error(&e))?;
    for stored in existing {
        let consistent = match (stored.after_phase, after) {
            (true, false) => stored.boundary.at_ms >= input.boundary.at_ms,
            (false, true) => stored.boundary.at_ms <= input.boundary.at_ms,
            _ => stored.boundary.0 == input.boundary,
        };
        if stored.orchestration != orchestration || stored.model != model || !consistent {
            return Err(conflict_error("Inconsistent phase boundary."));
        }
        if stored.after_phase == after {
            scope
                .command
                .authorize_active(&mut tx, &credential, EVENT_SCOPES, Check::Delivery)
                .await
                .map_err(delivery_error)?;
            return json_ok(&(), None);
        }
    }
    sqlx::query(
        "INSERT INTO subscription_quota (run_id,after_phase,orchestration,model,boundary)
         VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(input.run_id)
    .bind(after)
    .bind(orchestration)
    .bind(model)
    .bind(Json(input.boundary))
    .execute(&mut *tx)
    .await
    .map_err(|e| database_error(&e))?;
    scope
        .command
        .authorize_active(&mut tx, &credential, EVENT_SCOPES, Check::Delivery)
        .await
        .map_err(delivery_error)?;
    tx.commit().await.map_err(|e| database_error(&e))?;
    json_ok(&(), None)
}

async fn manual(
    State(state): State<AppState>,
    principal: Principal,
    Path(id): Path<String>,
    req: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project = parse_path_uuid(&id)?;
    let input: Manual = read_json_body_with_limit(req, 2048).await?;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    lock_and_authorize_project(
        &mut tx,
        &actor,
        project,
        Capability::ProjectBudgetManage,
        &["project:write"],
    )
    .await?;
    let after = input.edge == Edge::After;
    let boundary: Json<Boundary> = sqlx::query_scalar(
        "SELECT q.boundary FROM subscription_quota q
         JOIN runs r ON r.id=q.run_id JOIN tasks t ON t.id=r.task_id
         WHERE q.run_id=$1 AND q.after_phase=$2 AND t.project_id=$3
           AND ($4::uuid[] IS NULL OR (t.team_id=ANY($4)
             AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id], NULL) <@ $4))
         FOR UPDATE OF q FOR SHARE OF t, r",
    )
    .bind(input.run_id)
    .bind(after)
    .bind(project)
    .bind(actor.allowed_team_ids())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| database_error(&e))?
    .ok_or_else(ApiError::not_found)?;
    if !input.reading.valid(now_ms(&state))
        || matches!(boundary.status, Status::Available | Status::Interrupted)
    {
        return Err(invalid());
    }
    let key = match input.reading.window {
        Window::Rolling => "rolling",
        Window::Weekly => "weekly",
        Window::Monthly => "monthly",
    };
    let result = sqlx::query(
        "INSERT INTO subscription_quota_manual (run_id,after_phase,window_key,reading,recorded_by)
         VALUES ($1,$2,$3,$4,$5) ON CONFLICT (run_id,after_phase,window_key)
         DO UPDATE SET reading=excluded.reading WHERE subscription_quota_manual.reading=excluded.reading",
    )
    .bind(input.run_id)
    .bind(after)
    .bind(key)
    .bind(Json(input.reading))
    .bind(actor.account_id)
    .execute(&mut *tx).await.map_err(|e|database_error(&e))?;
    if result.rows_affected() == 0 {
        return Err(conflict_error("A different reading is already recorded."));
    }
    tx.commit().await.map_err(|e| database_error(&e))?;
    json_ok(&(), None)
}

#[derive(sqlx::FromRow)]
struct Row {
    run_id: Uuid,
    task_id: Uuid,
    orchestration: bool,
    model: Option<String>,
    after_phase: bool,
    boundary: Json<Boundary>,
    manual: Json<Vec<Reading>>,
    created_ms: i64,
    finished_ms: Option<i64>,
}

async fn view(
    State(state): State<AppState>,
    principal: Principal,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project = parse_path_uuid(&id)?;
    authorize_project(
        &state,
        &actor,
        project,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let rows = sqlx::query_as::<_, Row>(
        "SELECT q.*, t.id task_id, (extract(epoch from r.created_at)*1000)::bigint created_ms,
                (extract(epoch from r.finished_at)*1000)::bigint finished_ms,
                COALESCE((SELECT jsonb_agg(m.reading ORDER BY m.window_key)
                          FROM subscription_quota_manual m
                          WHERE (m.run_id,m.after_phase)=(q.run_id,q.after_phase)), '[]') manual
         FROM subscription_quota q JOIN runs r ON r.id=q.run_id JOIN tasks t ON t.id=r.task_id
         WHERE t.project_id=$1 AND ($2::uuid[] IS NULL OR (t.team_id=ANY($2)
            AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id], NULL) <@ $2))",
    )
    .bind(project)
    .bind(actor.allowed_team_ids())
    .fetch_all(state.pool())
    .await
    .map_err(|e| database_error(&e))?;
    let mut grouped = BTreeMap::new();
    // Restrict phases before computing snapshots, overlaps and sample counts.
    for row in rows {
        let p = grouped.entry(row.run_id).or_insert_with(|| Phase {
            project_id: project,
            run_id: row.run_id,
            task_id: row.task_id,
            role: if row.orchestration {
                Role::Orchestration
            } else {
                Role::Review
            },
            pool: pool(row.model.as_deref()),
            model: row.model,
            before: None,
            after: None,
            created_ms: row.created_ms,
            finished_ms: row.finished_ms,
        });
        let mut b = row.boundary.0;
        b.readings.extend(row.manual.0);
        if row.after_phase {
            p.after = Some(b);
        } else {
            p.before = Some(b);
        }
    }
    let phases: Vec<_> = grouped.into_values().rev().collect();
    json_ok(
        &View {
            windows: summarize(&phases, now_ms(&state)),
            phases,
        },
        None,
    )
}
