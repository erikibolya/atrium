//! Short-lived rendezvous for an owner session and a registered worker. Only the worker
//! talks to `OpenCode`. Codes stay out of Postgres, events, normal notifications and logs.
use crate::api::access::{record_audit_in_tx, require_actor};
use crate::api::http::{conflict_error, database_error, forbidden_error, parse_path_uuid};
use crate::audit::{AuditActor, AuditRecord};
use crate::auth::{Principal, RequestContext};
use crate::worker_api::http::{
    check_control_scope, ensure_bound_worker, json_response, malformed_body_error, read_json_body,
    require_bound_worker, require_protocol_header, worker_credential,
};
use crate::{ApiError, ApiResult, AppState};
use atrium_contracts::auth::GlobalRole;
use atrium_contracts::openai_signin::{Directive, Phase, Report, device_code};
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use serde_json::json;
use sqlx::{PgConnection, Postgres, Transaction};
use std::collections::HashMap;
use std::sync::Arc;
use time::{Duration, OffsetDateTime};
use tokio::sync::{Mutex, OwnedMutexGuard};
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

#[derive(Default, Clone)]
pub(crate) struct Contact {
    writes: Arc<Mutex<()>>,
    seen: Option<OffsetDateTime>,
    required: bool,
    attempt: Option<Attempt>,
}

#[derive(Clone)]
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
        self.seen
            .is_some_and(|seen| now - seen < Duration::seconds(40))
    }

    // Copy just this worker's committed state. An audit can block without
    // exposing a provisional code or holding up other workers and the list.
    async fn edit(state: &AppState, id: Uuid) -> (OwnedMutexGuard<()>, Self) {
        let writes = contacts(state).await.entry(id).or_default().writes.clone();
        let guard = writes.lock_owned().await;
        let snapshot = contacts(state).await[&id].clone();
        (guard, snapshot)
    }
}

async fn contacts(state: &AppState) -> tokio::sync::MutexGuard<'_, HashMap<Uuid, Contact>> {
    let mut map = state.openai_signins.lock().await;
    let now = state.auth().now();
    map.retain(|_, contact| {
        if contact.attempt.as_ref().is_some_and(|a| a.expires <= now) {
            contact.attempt = None;
        }
        // A writer or waiter keeps the same serialization lock across the
        // database transaction, including during initial registration.
        Arc::strong_count(&contact.writes) > 1
            || contact
                .seen
                .is_some_and(|seen| now - seen < Duration::hours(1))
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

async fn registered(conn: &mut PgConnection, id: Uuid) -> ApiResult<()> {
    sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM workers WHERE id=$1 AND revoked_at IS NULL FOR SHARE",
    )
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(|e| database_error(&e))?
    .map(|_| ())
    .ok_or_else(ApiError::not_found)
}

// A worker poll must never refresh the owner's session. Hold the session and
// account through commit and compare their deadline after the last lock wait.
async fn owner_deadline(
    state: &AppState,
    conn: &mut PgConnection,
    session: Uuid,
) -> ApiResult<Option<OffsetDateTime>> {
    sqlx::query_scalar(
        "SELECT LEAST(s.expires_at, s.last_seen_at + $2::interval)
           FROM sessions s JOIN accounts a ON a.id=s.account_id
          WHERE s.id=$1 AND s.revoked_at IS NULL AND a.status='active'
            AND a.global_role='owner' FOR SHARE OF s,a",
    )
    .bind(session)
    .bind(state.auth().config().session_idle_timeout)
    .fetch_optional(conn)
    .await
    .map_err(|e| database_error(&e))
}

async fn audit(
    tx: &mut Transaction<'_, Postgres>,
    context: &RequestContext,
    actor: AuditActor,
    worker: Uuid,
    action: &str,
) -> ApiResult<()> {
    record_audit_in_tx(
        tx,
        context,
        AuditRecord::custom(actor, action).with_target_ref("worker", worker),
    )
    .await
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
    let (_guard, mut contact) = Contact::edit(&state, worker).await;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    let offline = || conflict_error("This worker is not available for device sign-in.");
    if !contact.online(state.auth().now()) {
        registered(tx.as_mut(), worker).await?;
        return Err(offline());
    }
    if let Some(attempt) = &contact.attempt
        && attempt.pending()
        && let Some(end) = owner_deadline(&state, tx.as_mut(), attempt.session).await?
        && end.min(attempt.expires) > state.auth().now()
    {
        registered(tx.as_mut(), worker).await?;
        let now = state.auth().now();
        if end.min(attempt.expires) <= now || !contact.online(now) {
            return Err(offline());
        }
        return if attempt.session == session {
            Ok(attempt.view())
        } else {
            Err(conflict_error("A sign-in is already in progress."))
        };
    }
    audit(
        &mut tx,
        &context,
        require_actor(&principal)?.audit_actor(),
        worker,
        "worker.openai_requested",
    )
    .await?;
    registered(tx.as_mut(), worker).await?;
    let deadline = owner_deadline(&state, tx.as_mut(), session).await?;
    let now = state.auth().now();
    if deadline.is_none_or(|end| end <= now) {
        return Err(forbidden_error());
    }
    if !contact.online(now) {
        return Err(offline());
    }
    tx.commit().await.map_err(|e| database_error(&e))?;
    let attempt = Attempt {
        id: Uuid::now_v7(),
        session,
        expires: now + Duration::minutes(10),
        state: "starting",
        code: None,
    };
    let view = attempt.view();
    contact.attempt = Some(attempt);
    state.openai_signins.lock().await.insert(worker, contact);
    Ok(view)
}

async fn status(
    State(state): State<AppState>,
    principal: Principal,
    Path(worker): Path<String>,
) -> ApiResult<Response> {
    let session = owner(&principal)?;
    let worker = parse_path_uuid(&worker)?;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    registered(tx.as_mut(), worker).await?;
    let deadline = owner_deadline(&state, tx.as_mut(), session).await?;
    contacts(&state)
        .await
        .get(&worker)
        .and_then(|c| c.attempt.as_ref())
        .filter(|a| a.session == session && deadline.is_some_and(|end| end > state.auth().now()))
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
    let credential = worker_credential(&state, &principal, request.headers())?;
    let report: Report = read_json_body(request, 512).await?;
    ensure_bound_worker(bound, report.worker_id)?;
    let worker = bound.as_uuid();
    let polling = matches!(report.state, Phase::Idle | Phase::Required);
    if polling != report.request_id.is_none()
        || (report.state == Phase::Verifying) != report.code.is_some()
        || report.code.as_deref().is_some_and(|s| !device_code(s))
    {
        return Err(malformed_body_error());
    }
    let (_guard, mut contact) = Contact::edit(&state, worker).await;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    if polling {
        contact.required = report.state == Phase::Required;
    }
    let mut directive = Directive { request_id: None };
    let mut attempt_deadline = None;
    let required = contact.required;
    if let Some(attempt) = contact
        .attempt
        .as_mut()
        .filter(|a| a.pending() && (polling || report.request_id == Some(a.id)))
    {
        if let Some(success) = apply_report(attempt, report, polling)? {
            let action = if success {
                "worker.openai_connected"
            } else {
                "worker.openai_failed"
            };
            audit(
                &mut tx,
                &context,
                AuditActor::worker(worker),
                worker,
                action,
            )
            .await?;
            contact.required = !success;
        } else {
            directive.request_id = Some(attempt.id);
        }
        let owner = owner_deadline(&state, tx.as_mut(), attempt.session).await?;
        attempt_deadline =
            Some(owner.map_or_else(|| state.auth().now(), |end| end.min(attempt.expires)));
    }
    registered(tx.as_mut(), worker).await?;
    check_control_scope(tx.as_mut(), &credential, "worker:heartbeat").await?;
    let now = credential.now();
    if attempt_deadline.is_some_and(|end| end <= now) {
        tx.rollback().await.map_err(|e| database_error(&e))?;
        contact.attempt = None;
        contact.required = required;
        directive.request_id = None;
    } else {
        tx.commit().await.map_err(|e| database_error(&e))?;
    }
    contact.seen = Some(now);
    state.openai_signins.lock().await.insert(worker, contact);
    Ok(json_response(StatusCode::OK, &directive))
}

/// Returns the outcome for a terminal report. Changes remain private until the
/// audit and both sides of the rendezvous have been checked.
fn apply_report(attempt: &mut Attempt, report: Report, polling: bool) -> ApiResult<Option<bool>> {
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
            attempt.state = if success { "connected" } else { "failed" };
            attempt.code = None;
            return Ok(Some(success));
        }
    }
    Ok(None)
}
