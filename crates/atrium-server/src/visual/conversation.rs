//! One private ordered thread per uploader and capture. Operations see only a command id.
use super::service::sanitize_text;
use crate::{
    AppState,
    api::{
        access::{
            Actor, authorize_project, authorize_project_conn, record_audit_in_tx, require_actor,
        },
        http::{
            body_validation_failed, conflict_error, database_error, json_ok,
            read_json_body_with_limit,
        },
    },
    audit::AuditRecord,
    auth::{Principal, RequestContext},
    authz::Capability,
    error::{ApiError, ApiResult},
    tokens::principal_has_scope,
};
use atrium_contracts::{
    auth::PrincipalKind,
    capture_chat::{
        ApprovedDraft, Ask, CaptureConversation, CaptureTurn, CaptureTurnCancelled,
        CaptureTurnStatus,
    },
    ids::{CaptureId, ProjectId},
    validation::ValidationIssue,
};
use axum::{
    extract::{Path, Request, State},
    response::Response,
};
use serde_json::json;
use sqlx::PgConnection;
use std::fmt::Write as _;
use uuid::Uuid;

fn invalid() -> ApiError {
    body_validation_failed(vec![ValidationIssue::body(
        "/conversation",
        "invalid_text",
        "Review the length, sensitive data and required fields.",
    )])
}
pub(crate) fn valid(text: &str, max: usize) -> bool {
    !text.trim().is_empty()
        && !text.contains('\0')
        && text.chars().count() <= max
        && sanitize_text(text, max) == text
}
async fn authorize(
    state: &AppState,
    actor: &Actor<'_>,
    project: Uuid,
    capture: Uuid,
    write: bool,
) -> ApiResult<()> {
    if !actor.allows_team(None) {
        return Err(ApiError::not_found());
    }
    authorize_project(
        state,
        actor,
        project,
        Capability::CaptureRead,
        &["capture:read"],
    )
    .await?;
    if write {
        authorize_project(
            state,
            actor,
            project,
            Capability::CaptureWrite,
            &["capture:write"],
        )
        .await?;
        authorize_project(
            state,
            actor,
            project,
            Capability::TaskWrite,
            &["task:write"],
        )
        .await?;
    }
    sqlx::query(
        "SELECT 1 FROM visual_captures WHERE id=$1 AND project_id=$2 AND created_by_account_id=$3",
    )
    .bind(capture)
    .bind(project)
    .bind(actor.account_id)
    .fetch_optional(state.pool())
    .await
    .map_err(|e| database_error(&e))?
    .ok_or_else(ApiError::not_found)?;
    Ok(())
}

async fn view(
    state: &AppState,
    project: Uuid,
    capture: Uuid,
    actor: &Actor<'_>,
) -> ApiResult<Response> {
    let account = actor.account_id;
    // Keep knowledge authorization metadata out of the serializable turn.
    let turns: Vec<(bool, sqlx::types::Json<CaptureTurn>)> = sqlx::query_as(
        "SELECT t.knowledge,jsonb_build_object('turn_id',t.command_id,'question',t.question,'answer',t.answer,'draft',t.draft,
        'documentation',t.documentation,'acceptance_criteria',t.acceptance_criteria,'status',CASE
        WHEN c.status='cancelled' THEN 'cancelled'
        WHEN t.failure IS NOT NULL THEN t.failure WHEN c.status='completed' THEN 'completed'
        WHEN c.status='queued' AND c.created_at > $4 - interval '3 minutes' THEN 'queued'
        WHEN c.status='running' AND command_lease_deadline(c.lease_expires_at,c.lease_renewed_at,$5) > $4
          THEN 'running' ELSE 'unavailable' END)
        FROM capture_conversations h JOIN capture_turns t ON h.id=t.conversation_id JOIN worker_commands c ON c.id=t.command_id
        WHERE h.project_id=$1 AND h.capture_id=$2 AND h.account_id=$3 ORDER BY t.ordinal")
        .bind(project)
        .bind(capture)
        .bind(account)
        .bind(state.auth().now())
        .bind(crate::queue::DEFAULT_LEASE_TTL)
        .fetch_all(state.pool())
        .await
        .map_err(|e| database_error(&e))?;
    if turns.iter().any(|(knowledge, _)| *knowledge) {
        authorize_project(
            state,
            actor,
            project,
            Capability::KnowledgeRead,
            &["knowledge:read"],
        )
        .await?;
    }
    let mut response = json_ok(
        &CaptureConversation {
            project_id: ProjectId::from_uuid(project),
            capture_id: CaptureId::from_uuid(capture),
            turns: turns.into_iter().map(|(_, turn)| turn.0).collect(),
        },
        None,
    )?;
    response.headers_mut().insert(
        "cache-control",
        axum::http::HeaderValue::from_static("private, no-store"),
    );
    Ok(response)
}
pub(super) async fn history(
    State(state): State<AppState>,
    principal: Principal,
    Path((project, capture)): Path<(Uuid, Uuid)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    authorize(&state, &actor, project, capture, false).await?;
    view(&state, project, capture, &actor).await
}

// The upsert serializes request replay and ordinal allocation for one uploader.
async fn lock_thread(
    conn: &mut PgConnection,
    project: Uuid,
    capture: Uuid,
    account: Uuid,
    knowledge: bool,
) -> ApiResult<Uuid> {
    let chat: Uuid = sqlx::query_scalar(
        "INSERT INTO capture_conversations(id,project_id,capture_id,account_id) VALUES($1,$2,$3,$4)
        ON CONFLICT(capture_id,account_id) DO UPDATE SET capture_id=excluded.capture_id RETURNING id")
        .bind(Uuid::now_v7())
        .bind(project)
        .bind(capture)
        .bind(account)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| database_error(&e))?;
    if !knowledge
        && sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM capture_turns WHERE conversation_id=$1 AND knowledge)",
        )
        .bind(chat)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| database_error(&e))?
    {
        return Err(crate::api::http::insufficient_scope_error(
            "Discussion requires knowledge:read.",
        ));
    }
    Ok(chat)
}

pub(super) async fn ask(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project, capture)): Path<(Uuid, Uuid)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    authorize(&state, &actor, project, capture, true).await?;
    let body: Ask = read_json_body_with_limit(request, 32768).await?;
    if !valid(&body.question, 4000) || body.request_id.is_nil() {
        return Err(invalid());
    }
    let knowledge =
        principal.kind != PrincipalKind::Pat || principal_has_scope(&principal, "knowledge:read");
    if knowledge {
        authorize_project(
            &state,
            &actor,
            project,
            Capability::KnowledgeRead,
            &["knowledge:read"],
        )
        .await?;
    }
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    let chat = lock_thread(tx.as_mut(), project, capture, actor.account_id, knowledge).await?;
    let prior: Option<(String, bool)> = sqlx::query_as(
        "SELECT question,draft FROM capture_turns WHERE conversation_id=$1 AND request_id=$2",
    )
    .bind(chat)
    .bind(body.request_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|e| database_error(&e))?;
    if let Some((question, draft)) = prior {
        if question != body.question || draft != body.draft {
            return Err(conflict_error(
                "This request id was used for another question.",
            ));
        }
    } else {
        let now = state.auth().now();
        let (ordinal, busy): (i32, bool) = sqlx::query_as(
            "SELECT coalesce(max(t.ordinal),0)+1,coalesce(bool_or(
                (c.status='queued' AND c.created_at>$2-interval '3 minutes')
                OR (c.status='running' AND command_lease_deadline(c.lease_expires_at,c.lease_renewed_at,$3)>$2)),false)
            FROM capture_turns t JOIN worker_commands c ON c.id=t.command_id WHERE t.conversation_id=$1")
            .bind(chat)
            .bind(now)
            .bind(crate::queue::DEFAULT_LEASE_TTL)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|e| database_error(&e))?;
        if busy || ordinal > 64 {
            return Err(conflict_error(
                "Wait for the current response or start a new capture after 64 messages.",
            ));
        }
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO worker_commands(id,project_id,kind,idempotency_key,created_at,updated_at) VALUES($1,$2,'capture.chat',$3,$4,$4)")
            .bind(id)
            .bind(project)
            .bind(format!("capture.chat:{id}"))
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(|e| database_error(&e))?;
        sqlx::query("INSERT INTO capture_turns(command_id,conversation_id,ordinal,request_id,question,draft,knowledge) VALUES($1,$2,$3,$4,$5,$6,$7)")
            .bind(id)
            .bind(chat)
            .bind(ordinal)
            .bind(body.request_id)
            .bind(body.question)
            .bind(body.draft)
            .bind(knowledge)
            .execute(tx.as_mut())
            .await
            .map_err(|e| database_error(&e))?;
        record_audit_in_tx(
            &mut tx,
            &context,
            AuditRecord::custom(actor.audit_actor(), "visual.conversation.queued")
                .with_project_id(project)
                .with_target_ref("capture", capture)
                .with_metadata(json!({"turn_id":id,"draft":body.draft})),
        )
        .await?;
    }
    tx.commit().await.map_err(|e| database_error(&e))?;
    view(&state, project, capture, &actor).await
}

/// Recheck the author's access even for a replay of an earlier intake. A PAT
/// with fewer scopes must not inherit the original session's access.
pub(super) async fn authorize_draft(
    conn: &mut PgConnection,
    capture: Uuid,
    actor: &Actor<'_>,
    draft: &ApprovedDraft,
) -> ApiResult<()> {
    if !actor.allows_team(None) {
        return Err(ApiError::not_found());
    }
    let id = Uuid::parse_str(&draft.turn_id).map_err(|_| invalid())?;
    if !valid(&draft.documentation, 10000) || !valid(&draft.acceptance_criteria, 4000) {
        return Err(invalid());
    }
    let (project, knowledge): (Uuid, bool) = sqlx::query_as(
        "SELECT h.project_id, EXISTS(SELECT 1 FROM capture_turns s WHERE s.conversation_id=h.id AND s.knowledge)
         FROM capture_conversations h JOIN capture_turns t ON h.id=t.conversation_id
         JOIN worker_commands c ON c.id=t.command_id AND c.project_id=h.project_id
         JOIN visual_captures v ON v.id=h.capture_id AND v.project_id=h.project_id AND v.created_by_account_id=h.account_id
         WHERE h.capture_id=$1 AND h.account_id=$2 AND t.command_id=$3
           AND t.draft AND t.documentation IS NOT NULL AND c.status='completed' FOR SHARE OF t")
        .bind(capture)
        .bind(actor.account_id)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| database_error(&e))?.ok_or_else(ApiError::not_found)?;
    authorize_project_conn(
        conn,
        actor,
        project,
        Capability::CaptureRead,
        &["capture:read"],
    )
    .await?;
    if knowledge {
        authorize_project_conn(
            conn,
            actor,
            project,
            Capability::KnowledgeRead,
            &["knowledge:read"],
        )
        .await?;
    }
    Ok(())
}

pub(super) fn append_review(draft: &ApprovedDraft, description: &mut String) -> ApiResult<()> {
    let id = Uuid::parse_str(&draft.turn_id).map_err(|_| invalid())?;
    let _ = write!(
        description,
        "\nApproved capture documentation (turn {id}):\n{}",
        draft.documentation
    );
    if description.chars().count() > atrium_contracts::tasks::MAX_TASK_TEXT_CHARS {
        return Err(invalid());
    }
    Ok(())
}

/// Stop publication and release capacity. The original lease may still report
/// billed usage, but cannot publish content or enqueue another inference.
pub(super) async fn cancel(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project, capture, turn)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    authorize(&state, &actor, project, capture, true).await?;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    let (status,knowledge):(String,bool)=sqlx::query_as(
        "SELECT c.status,t.knowledge FROM worker_commands c JOIN capture_turns t ON c.id=t.command_id
         JOIN capture_conversations h ON h.id=t.conversation_id WHERE c.id=$1 AND c.project_id=$2
         AND h.capture_id=$3 AND h.account_id=$4 AND c.kind='capture.chat' FOR UPDATE OF c")
        .bind(turn).bind(project).bind(capture).bind(actor.account_id).fetch_optional(tx.as_mut()).await
        .map_err(|e|database_error(&e))?.ok_or_else(ApiError::not_found)?;
    if knowledge {
        crate::api::access::authorize_project_conn(
            tx.as_mut(),
            &actor,
            project,
            Capability::KnowledgeRead,
            &["knowledge:read"],
        )
        .await?;
    }
    if matches!(status.as_str(), "queued" | "running") {
        let now = state.auth().now();
        crate::budgets::gate::lock_project_budget_serialization_in_tx(&mut tx, project).await?;
        crate::budgets::gate::release_reservation_in_tx(
            &mut tx,
            &format!("capture:{turn}"),
            "cancelled",
            now,
        )
        .await?;
        sqlx::query("UPDATE worker_commands SET status='cancelled',finished_at=$2,updated_at=$2 WHERE id=$1")
            .bind(turn).bind(now).execute(tx.as_mut()).await.map_err(|e|database_error(&e))?;
        record_audit_in_tx(
            &mut tx,
            &context,
            AuditRecord::custom(actor.audit_actor(), "visual.conversation.cancelled")
                .with_project_id(project)
                .with_target_ref("capture", capture)
                .with_metadata(json!({"turn_id":turn})),
        )
        .await?;
    } else if status != "cancelled" {
        return Err(conflict_error("Turn has already finished."));
    }
    tx.commit().await.map_err(|e| database_error(&e))?;
    json_ok(
        &CaptureTurnCancelled {
            turn_id: turn,
            status: CaptureTurnStatus::Cancelled,
        },
        None,
    )
}
