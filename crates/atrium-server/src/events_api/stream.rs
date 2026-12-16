//! Persisted-event fetch, envelope mapping and stream access re-checks for the SSE endpoint.
//!
//! Events are read from the append-only `events` table through the P2-01 [`QueueService`] when a
//! single project (or unrestricted global view) is requested; multi-project non-admin views use a
//! scoped read over the same columns/mapper. Payloads are re-redacted defensively before framing.

use std::collections::BTreeSet;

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
    /// Visible non-deleted project ids for an unfiltered (non-project-scoped) stream. Membership,
    /// PAT allowlists and soft-deleted project exclusion are already applied.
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
            .push(" AND project_id IS NULL)");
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

/// Computes accessible non-deleted project ids for an unfiltered stream.
///
/// Global admins receive every visible (non-deleted) project; members receive their membership
/// projects; PATs are additionally restricted by their project allowlist. Account-stream events
/// are never part of this list; callers include only the caller's own account stream separately.
pub(crate) async fn accessible_project_ids(
    state: &AppState,
    principal: &Principal,
) -> ApiResult<Vec<Uuid>> {
    let account = principal.account().ok_or_else(|| {
        ApiError::new(
            crate::error::ErrorCode::InsufficientScope,
            "Account authentication is required.",
        )
    })?;
    let global_admin = crate::authz::AccessPolicy::is_global_admin(account.global_role);
    let allowlist: Option<BTreeSet<Uuid>> = if principal.kind == PrincipalKind::Pat {
        Some(
            principal
                .project_ids
                .iter()
                .map(|id| id.as_uuid())
                .collect(),
        )
    } else {
        None
    };
    if global_admin && allowlist.is_none() {
        let mut visible: Vec<Uuid> =
            sqlx::query_scalar("SELECT id FROM projects WHERE deleted_at IS NULL")
                .fetch_all(state.pool())
                .await
                .map_err(|error| database_error(&error))?;
        visible.sort_unstable();
        visible.dedup();
        return Ok(visible);
    }
    let memberships: Vec<Uuid> = sqlx::query_scalar(
        "SELECT pm.project_id FROM project_memberships pm \
         JOIN projects p ON p.id = pm.project_id \
         WHERE pm.account_id = $1 AND p.deleted_at IS NULL",
    )
    .bind(account.id)
    .fetch_all(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    if let Some(allowlist) = allowlist {
        if global_admin {
            let allowlisted: Vec<Uuid> = allowlist.into_iter().collect();
            let mut visible: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM projects WHERE id = ANY($1) AND deleted_at IS NULL",
            )
            .bind(&allowlisted)
            .fetch_all(state.pool())
            .await
            .map_err(|error| database_error(&error))?;
            visible.sort_unstable();
            visible.dedup();
            return Ok(visible);
        }
        let mut visible = memberships
            .into_iter()
            .filter(|id| allowlist.contains(id))
            .collect::<Vec<_>>();
        visible.sort_unstable();
        visible.dedup();
        return Ok(visible);
    }
    let mut visible = memberships;
    visible.sort_unstable();
    visible.dedup();
    Ok(visible)
}

/// Re-checks session/PAT validity (and explicit project membership) while a stream is open.
pub(crate) async fn stream_access_still_valid(
    state: &AppState,
    principal: &Principal,
    scope: &EventScope,
) -> bool {
    let now: OffsetDateTime = state.auth().now();
    let valid = match principal.kind {
        PrincipalKind::Session => {
            let Some(session_id) = principal.session_id() else {
                return false;
            };
            let exists: Result<bool, sqlx::Error> = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM sessions s JOIN accounts a ON a.id = s.account_id \
                 WHERE s.id = $1 AND s.revoked_at IS NULL AND s.expires_at > $2 \
                   AND a.status = 'active')",
            )
            .bind(session_id)
            .bind(now)
            .fetch_one(state.pool())
            .await;
            matches!(exists, Ok(true))
        }
        PrincipalKind::Pat => {
            let Some(token_id) = principal.token_id else {
                return false;
            };
            let exists: Result<bool, sqlx::Error> = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM personal_access_tokens t \
                 JOIN accounts a ON a.id = t.account_id \
                 WHERE t.id = $1 AND t.revoked_at IS NULL \
                   AND (t.expires_at IS NULL OR t.expires_at > $2) \
                   AND a.status = 'active')",
            )
            .bind(token_id.as_uuid())
            .bind(now)
            .fetch_one(state.pool())
            .await;
            matches!(exists, Ok(true))
        }
        PrincipalKind::AgentToken => false,
    };
    if !valid {
        return false;
    }
    let Some(project_id) = scope.project_id else {
        return true;
    };
    let Some(account) = principal.account() else {
        return false;
    };
    let exists_result: Result<bool, sqlx::Error> =
        if crate::authz::AccessPolicy::is_global_admin(account.global_role) {
            sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM projects WHERE id = $1 AND deleted_at IS NULL)",
            )
            .bind(project_id)
            .fetch_one(state.pool())
            .await
        } else {
            sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM project_memberships m \
                 JOIN projects p ON p.id = m.project_id \
                 WHERE m.project_id = $1 AND m.account_id = $2 AND p.deleted_at IS NULL)",
            )
            .bind(project_id)
            .bind(account.id)
            .fetch_one(state.pool())
            .await
        };
    matches!(exists_result, Ok(true))
}

/// Fetches one channel capacity constant used by the SSE stream.
pub(crate) const SSE_CHANNEL_CAPACITY: usize = 64;
