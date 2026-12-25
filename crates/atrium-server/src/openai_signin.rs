//! Short-lived rendezvous for an owner session and a registered worker. Only the worker
//! talks to `OpenCode`. Codes stay out of Postgres, events, normal notifications and logs.
use crate::api::access::{record_audit_in_tx, require_actor};
use crate::api::http::{conflict_error, database_error, forbidden_error, parse_path_uuid};
use crate::audit::{AuditActor, AuditRecord};
use crate::auth::{Principal, RequestContext};
use crate::worker_api::http::{
    ensure_bound_worker, json_response, malformed_body_error, read_json_body, require_bound_worker,
    require_protocol_header,
};
use crate::{ApiError, ApiResult, AppState};
use atrium_contracts::auth::GlobalRole;
use atrium_contracts::openai_signin::{Directive, Phase, Report, device_code};
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use serde_json::json;
use std::collections::HashMap;
use time::{Duration, OffsetDateTime};
use tokio::sync::Mutex;
use uuid::Uuid;

pub(crate) fn router() -> axum::Router<AppState> {
    axum::Router::new()
        .route("/api/v1/me/worker-sign-ins", get(list))
        .route(
            "/api/v1/me/worker-sign-ins/{worker}/openai",
            get(status).post(start),
        )
        .route("/api/v1/worker/openai", post(exchange))
}

pub(crate) type SignIns = Mutex<HashMap<Uuid, Contact>>;

pub(crate) struct Contact {
    seen: OffsetDateTime,
    required: bool,
    attempt: Option<Attempt>,
}

struct Attempt {
    id: Uuid,
    session: Uuid,
    expires: OffsetDateTime,
    state: &'static str,
    code: Option<String>,
}

impl Attempt {
    fn pending(&self) -> bool {
        matches!(self.state, "starting" | "verifying")
    }

    fn view(&self) -> Response {
        json_response(
            StatusCode::OK,
            &json!({"state":self.state, "code":self.code}),
        )
    }
}

impl Contact {
    fn online(&self, now: OffsetDateTime) -> bool {
        now - self.seen < Duration::seconds(40)
    }
}

async fn contacts(state: &AppState) -> tokio::sync::MutexGuard<'_, HashMap<Uuid, Contact>> {
    let now = state.auth().now();
    let mut map = state.openai_signins.lock().await;
    map.retain(|_, contact| {
        if contact.attempt.as_ref().is_some_and(|a| a.expires <= now) {
            contact.attempt = None;
        }
        now - contact.seen < Duration::hours(1)
    });
    map
}

fn owner(principal: &Principal) -> ApiResult<Uuid> {
    if require_actor(principal)?.global_role != GlobalRole::Owner {
        return Err(forbidden_error());
    }
    principal
        .session
        .as_ref()
        .map(|s| s.session_id)
        .ok_or_else(forbidden_error)
}

// Include auth failures which predate this feature. Use the actual failed phase, so
// a builder's DeepSeek outage cannot request access to the reviewer's OpenAI account.
async fn list(State(state): State<AppState>, principal: Principal) -> ApiResult<Response> {
    owner(&principal)?;
    let rows: Vec<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT w.id, w.name, EXISTS (
           SELECT 1 FROM tasks t
           JOIN projects p ON p.id=t.project_id AND p.deleted_at IS NULL
           JOIN LATERAL (
             SELECT worker_id, status, failure_reason, finished_at, dispatched_reviewer_model,
                    reviewer_model, dispatched_model, agent_model FROM runs
             WHERE task_id=t.id ORDER BY created_at DESC,id DESC LIMIT 1
           ) r ON true
           WHERE t.deleted_at IS NULL AND t.status='blocked'
             AND t.needs_attention_reason='provider_auth_required'
             AND r.worker_id=w.id AND r.status='failed'
             AND (CASE WHEN r.failure_reason='reviewer_config_failed'
                       THEN COALESCE(r.dispatched_reviewer_model, r.reviewer_model)
                       ELSE COALESCE(r.dispatched_model, r.agent_model) END) LIKE 'openai/%'
             AND NOT EXISTS (SELECT 1 FROM audit_events a WHERE a.target_id=w.id
               AND a.action='worker.openai_connected' AND a.created_at >= r.finished_at)
         ) FROM workers w WHERE w.revoked_at IS NULL ORDER BY w.name,w.id",
    )
    .fetch_all(state.pool())
    .await
    .map_err(|e| database_error(&e))?;
    let now = state.auth().now();
    let map = contacts(&state).await;
    let items = rows
        .into_iter()
        .filter_map(|(id, name, blocked)| {
            let contact = map.get(&id);
            (blocked || contact.is_some_and(|c| c.required)).then(|| {
                json!({
                    "worker_id":id, "name":name, "online":contact.is_some_and(|c|c.online(now))
                })
            })
        })
        .collect::<Vec<_>>();
    Ok(json_response(StatusCode::OK, &json!({"items":items})))
}

async fn registered(state: &AppState, id: Uuid) -> ApiResult<()> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM workers WHERE id=$1 AND revoked_at IS NULL")
        .bind(id)
        .fetch_optional(state.pool())
        .await
        .map_err(|e| database_error(&e))?
        .map(|_| ())
        .ok_or_else(ApiError::not_found)
}

async fn audit(
    state: &AppState,
    context: &RequestContext,
    actor: AuditActor,
    worker: Uuid,
    action: &str,
) -> ApiResult<()> {
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    record_audit_in_tx(
        &mut tx,
        context,
        AuditRecord::custom(actor, action).with_target_ref("worker", worker),
    )
    .await?;
    tx.commit().await.map_err(|e| database_error(&e))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {}

async fn start(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(worker): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let session = owner(&principal)?;
    let _: Start = read_json_body(request, 128).await?;
    let worker = parse_path_uuid(&worker)?;
    registered(&state, worker).await?;
    let now = state.auth().now();
    let mut map = contacts(&state).await;
    let contact = map
        .get_mut(&worker)
        .filter(|c| c.online(now))
        .ok_or_else(|| conflict_error("This worker is not available for device sign-in."))?;
    if let Some(attempt) = &contact.attempt
        && attempt.pending()
    {
        return if attempt.session == session {
            Ok(attempt.view())
        } else {
            Err(conflict_error("A sign-in is already in progress."))
        };
    }
    audit(
        &state,
        &context,
        require_actor(&principal)?.audit_actor(),
        worker,
        "worker.openai_requested",
    )
    .await?;
    let attempt = Attempt {
        id: Uuid::now_v7(),
        session,
        expires: now + Duration::minutes(10),
        state: "starting",
        code: None,
    };
    let view = attempt.view();
    contact.attempt = Some(attempt);
    Ok(view)
}

async fn status(
    State(state): State<AppState>,
    principal: Principal,
    Path(worker): Path<String>,
) -> ApiResult<Response> {
    let session = owner(&principal)?;
    let worker = parse_path_uuid(&worker)?;
    registered(&state, worker).await?;
    contacts(&state)
        .await
        .get(&worker)
        .and_then(|c| c.attempt.as_ref())
        .filter(|a| a.session == session)
        .map(Attempt::view)
        .ok_or_else(ApiError::not_found)
}

async fn exchange(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let bound = require_bound_worker(&principal)?;
    require_protocol_header(request.headers())?;
    let report: Report = read_json_body(request, 512).await?;
    ensure_bound_worker(bound, report.worker_id)?;
    let worker = bound.as_uuid();
    registered(&state, worker).await?;
    let polling = matches!(report.state, Phase::Idle | Phase::Required);
    if polling != report.request_id.is_none()
        || (report.state == Phase::Verifying) != report.code.is_some()
        || report.code.as_deref().is_some_and(|s| !device_code(s))
    {
        return Err(malformed_body_error());
    }
    let now = state.auth().now();
    let mut map = contacts(&state).await;
    let contact = map.entry(worker).or_insert(Contact {
        seen: now,
        required: false,
        attempt: None,
    });
    contact.seen = now;
    if polling {
        contact.required = report.state == Phase::Required;
    }
    let reply = |request_id| json_response(StatusCode::OK, &Directive { request_id });
    let Some(attempt) = contact
        .attempt
        .as_mut()
        .filter(|a| a.pending() && (polling || report.request_id == Some(a.id)))
    else {
        return Ok(reply(None));
    };
    // The worker serializes its requests. An ordinary poll after it sent a
    // code means it restarted and no longer owns that device callback.
    let phase = if polling && attempt.code.is_some() {
        Phase::Failed
    } else {
        report.state
    };
    match phase {
        Phase::Idle | Phase::Required => {}
        Phase::Verifying => {
            if attempt.code.is_some() && attempt.code != report.code {
                return Err(conflict_error("Device code changed during verification."));
            }
            attempt.state = "verifying";
            attempt.code = report.code;
        }
        Phase::Connected | Phase::Failed => {
            let success = phase == Phase::Connected;
            if success && attempt.code.is_none() {
                return Err(conflict_error("Device verification was not started."));
            }
            let action = if success {
                "worker.openai_connected"
            } else {
                "worker.openai_failed"
            };
            audit(&state, &context, AuditActor::worker(worker), worker, action).await?;
            contact.required = !success;
            attempt.state = if success { "connected" } else { "failed" };
            attempt.code = None;
            return Ok(reply(None));
        }
    }
    Ok(reply(Some(attempt.id)))
}
