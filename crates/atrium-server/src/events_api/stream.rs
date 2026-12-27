//! Persisted-event fetch, envelope mapping and stream access re-checks for the SSE endpoint.
//!
//! Events are read from the append-only `events` table through the P2-01 [`QueueService`] when a
//! single project (or unrestricted global view) is requested; multi-project non-admin views use a
//! scoped read over the same columns/mapper. Payloads are re-redacted defensively before framing.

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::common::{ActorKind, ActorRef};
use atrium_contracts::events::{
    EventEnvelope, EventResource, EventType, RawEventEnvelope, StreamId,
};
use atrium_contracts::ids::{EventId, ProjectId, RunId};
use atrium_core::redaction::RedactionConfig;
use sqlx::{Postgres, QueryBuilder};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::map_queue_error;
use crate::api::http::{database_error, timestamp_from_datetime};
use crate::auth::Principal;
use crate::error::{ApiError, ApiResult};
use crate::queue::rows::{EVENT_COLUMNS, map_event_row};
use crate::queue::{EventQuery, EventRecord, QueueService};

/// Resolved filter and visibility scope for one SSE connection.
#[derive(Debug, Clone)]
pub(crate) struct EventScope {
    /// Explicit/derived project filter.
    pub project_id: Option<Uuid>,
    /// Task filter.
    pub task_id: Option<Uuid>,
    /// Run filter.
    pub run_id: Option<Uuid>,
    /// Exact event type filter.
    pub event_type: Option<String>,
    /// Visible project ids (a singleton for scoped requests), checked before
    /// delivery and on idle streams. A changed set requires a new subscription.
    pub visible_project_ids: Vec<Uuid>,
    /// The caller's own account stream id (`account:<account_id>`) included on unfiltered streams.
    /// Other accounts' account-stream events are never delivered.
    pub account_stream_id: Option<String>,
}

fn append_scope_filters(builder: &mut QueryBuilder<Postgres>, scope: &EventScope) {
    if let Some(project_id) = scope.project_id {
        builder.push(" AND project_id = ").push_bind(project_id);
    }
    if let Some(task_id) = scope.task_id {
        builder.push(" AND task_id = ").push_bind(task_id);
    }
    if let Some(run_id) = scope.run_id {
        builder.push(" AND run_id = ").push_bind(run_id);
    }
    if let Some(event_type) = scope.event_type.as_deref() {
        builder
            .push(" AND type = ")
            .push_bind(event_type.to_owned());
    }
}

fn push_unfiltered_visibility(builder: &mut QueryBuilder<Postgres>, scope: &EventScope) {
    builder.push(" (project_id = ANY(");
    builder.push_bind(scope.visible_project_ids.clone());
    builder.push(")");
    if let Some(stream_id) = scope.account_stream_id.as_deref() {
        builder
            .push(" OR (stream_id = ")
            .push_bind(stream_id.to_owned())
            .push(" AND project_id IS NULL AND (payload->>'project_id' IS NULL OR payload->>'project_id'=ANY(")
            .push_bind(scope.visible_project_ids.iter().map(Uuid::to_string).collect::<Vec<_>>())
            .push(")))");
    }
    builder.push(")");
}

/// Fetches persisted events after `after_seq` in ascending `seq` order for the scope.
pub(crate) async fn fetch_events(
    state: &AppState,
    scope: &EventScope,
    after_seq: u64,
    limit: u32,
) -> ApiResult<Vec<EventRecord>> {
    if let Some(project_id) = scope.project_id {
        let service = QueueService::new(state.pool().clone());
        let events = service
            .fetch_events(&EventQuery {
                project_id: Some(project_id),
                task_id: scope.task_id,
                run_id: scope.run_id,
                worker_id: None,
                event_type: scope.event_type.clone(),
                after_seq: Some(after_seq),
                limit: Some(limit),
            })
            .await
            .map_err(map_queue_error)?;
        return Ok(events);
    }
    let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(EVENT_COLUMNS);
    builder.push(" FROM events WHERE seq > ");
    builder.push_bind(i64::try_from(after_seq).map_err(|_| ApiError::internal_error())?);
    builder.push(" AND ");
    push_unfiltered_visibility(&mut builder, scope);
    append_scope_filters(&mut builder, scope);
    builder
        .push(" ORDER BY seq ASC LIMIT ")
        .push_bind(i64::from(limit));
    let rows = builder
        .build()
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let mut events = Vec::with_capacity(rows.len());
    for row in &rows {
        events.push(map_event_row(row).map_err(map_queue_error)?);
    }
    Ok(events)
}

/// Returns the current head `seq` for the scope, or `None` when no event matches.
pub(crate) async fn fetch_head(state: &AppState, scope: &EventScope) -> ApiResult<Option<u64>> {
    if scope.project_id.is_none() {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT MAX(seq) FROM events WHERE ");
        push_unfiltered_visibility(&mut builder, scope);
        append_scope_filters(&mut builder, scope);
        let max: Option<i64> = builder
            .build_query_scalar()
            .fetch_one(state.pool())
            .await
            .map_err(|error| database_error(&error))?;
        return max
            .map(|value| u64::try_from(value).map_err(|_| ApiError::internal_error()))
            .transpose();
    }
    let service = QueueService::new(state.pool().clone());
    let max = service
        .latest_event_seq(scope.project_id, scope.task_id, scope.run_id)
        .await
        .map_err(map_queue_error)?;
    Ok(max)
}

fn actor_ref(actor_type: &str, actor_id: &str) -> ActorRef {
    let kind = match actor_type {
        "user" => ActorKind::User,
        "agent" => ActorKind::Agent,
        "worker" => ActorKind::Worker,
        _ => ActorKind::System,
    };
    ActorRef::new(kind, actor_id)
}

/// Maps a persisted event row to the contract realtime envelope with defensive redaction.
pub(crate) fn envelope_from_record(
    record: &EventRecord,
    fallback_stream_id: StreamId,
) -> ApiResult<RawEventEnvelope> {
    let stream_id = record
        .stream_id
        .as_deref()
        .and_then(|raw| StreamId::parse(raw).ok())
        .or_else(|| {
            record
                .project_id
                .map(|id| StreamId::project(ProjectId::from_uuid(id)))
        })
        .or_else(|| record.run_id.map(|id| StreamId::run(RunId::from_uuid(id))))
        .unwrap_or(fallback_stream_id);
    let event_type =
        EventType::parse(&record.event_type).map_err(|_| ApiError::internal_error())?;
    let payload = RedactionConfig::default().redact_json_value(&record.payload);
    let resource = match (&record.resource_kind, &record.resource_id) {
        (Some(kind), Some(id)) => Some(EventResource {
            kind: kind.clone(),
            id: id.clone(),
            revision: record.resource_revision,
        }),
        _ => None,
    };
    Ok(EventEnvelope {
        id: EventId::from_uuid(record.event_id),
        seq: record.seq,
        stream_id,
        event_type,
        version: record.schema_version,
        project_id: record.project_id.map(ProjectId::from_uuid),
        occurred_at: timestamp_from_datetime(record.occurred_at)?,
        actor: actor_ref(&record.actor_type, &record.actor_id),
        resource,
        payload,
    })
}

/// Resolve the original credential, all grants and visible projects in one
/// read-only snapshot. An open connection must never extend its own idle time.
pub(crate) async fn accessible_project_ids(
    state: &AppState,
    principal: &Principal,
    digest: &str,
    project: Option<Uuid>,
) -> ApiResult<Vec<Uuid>> {
    type Access = (String, Option<OffsetDateTime>, String, Vec<Uuid>);
    let account = principal.account().ok_or_else(ApiError::not_found)?;
    let mut sql = QueryBuilder::<Postgres>::new("WITH credential AS (");
    match principal.kind {
        PrincipalKind::Session => {
            sql.push("SELECT account_id,token_hash,LEAST(expires_at,last_seen_at+")
                .push_bind(state.auth().config().session_idle_timeout)
                .push(
                    "::interval) AS deadline,NULL::uuid[] AS grants
                     FROM sessions WHERE revoked_at IS NULL AND id=",
                )
                .push_bind(
                    principal
                        .session_id()
                        .ok_or_else(crate::auth::session_expired_error)?,
                );
        }
        PrincipalKind::Pat if principal.team_ids.is_empty() => {
            let grants: Vec<_> = principal
                .project_ids
                .iter()
                .map(|id| id.as_uuid())
                .collect();
            let scopes: Vec<_> = principal
                .scopes
                .iter()
                .map(atrium_contracts::Scope::as_str)
                .collect();
            sql.push("SELECT account_id,token_hash,expires_at AS deadline,")
                .push_bind(grants.clone())
                .push("::uuid[] AS grants FROM personal_access_tokens t WHERE revoked_at IS NULL AND id=")
                .push_bind(principal.token_id.ok_or_else(crate::auth::invalid_token_error)?.as_uuid())
                .push(" AND read_only=").push_bind(principal.read_only)
                .push(" AND scopes=").push_bind(scopes)
                .push(" AND NOT EXISTS(SELECT FROM personal_access_token_teams WHERE token_id=t.id)
                    AND ARRAY(SELECT project_id FROM personal_access_token_projects
                              WHERE token_id=t.id ORDER BY project_id)=").push_bind(grants);
        }
        _ => return Err(ApiError::not_found()),
    }
    sql.push(") SELECT c.token_hash,c.deadline,a.global_role,
             ARRAY(SELECT p.id FROM projects p WHERE p.deleted_at IS NULL AND (")
        .push_bind(crate::authz::AccessPolicy::is_global_admin(account.global_role))
        .push(" OR EXISTS(SELECT FROM project_memberships m WHERE m.project_id=p.id AND m.account_id=a.id))
               AND (c.grants IS NULL OR p.id=ANY(c.grants))");
    if let Some(project) = project {
        sql.push(" AND p.id=").push_bind(project);
    }
    sql.push(
        " ORDER BY p.id) FROM credential c JOIN accounts a ON a.id=c.account_id
              WHERE a.status='active' AND a.id=",
    )
    .push_bind(account.id);
    let (stored, deadline, role, visible) = sql
        .build_query_as::<Access>()
        .fetch_optional(state.pool())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(ApiError::not_found)?;
    if !crate::tokens::constant_time_equals(stored.as_bytes(), digest.as_bytes())
        || deadline.is_some_and(|end| end <= state.auth().now())
        || crate::projects::parse_global_role(&role) != Some(account.global_role)
        || (project.is_some() && visible.is_empty())
    {
        return Err(ApiError::not_found());
    }
    Ok(visible)
}

pub(crate) async fn stream_access_still_valid(
    state: &AppState,
    principal: &Principal,
    digest: &str,
    scope: &EventScope,
) -> bool {
    accessible_project_ids(state, principal, digest, scope.project_id)
        .await
        .is_ok_and(|visible| visible == scope.visible_project_ids)
}

/// Fetches one channel capacity constant used by the SSE stream.
pub(crate) const SSE_CHANNEL_CAPACITY: usize = 64;
