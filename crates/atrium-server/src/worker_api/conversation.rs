//! Taskless worker commands: fixed deadline, no checkout, no automatic retry after lease loss.
use super::http::{
    ensure_bound_worker, internal_error, json_ok_response, lease_lost_error, read_json_body,
    require_bound_worker, require_protocol_header,
};
use crate::{
    AppState,
    api::http::database_error,
    auth::{Principal, generate_session_token, hash_secret, verify_hashed_secret},
    budgets::{
        gate::{
            GateRequest, gate_and_reserve_in_tx, lock_project_budget_serialization_in_tx,
            release_reservation_in_tx,
        },
        ledger::record_capture_usage_in_tx,
    },
    error::{ApiError, ApiResult},
    queue::DEFAULT_LEASE_TTL,
    visual::{conversation::valid, repo},
};
use atrium_contracts::capture_chat::{Claim, Completion, Job, Reply};
use axum::{
    extract::{Request, State},
    response::Response,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sqlx::{PgConnection, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

fn projects(principal: &Principal) -> Vec<Uuid> {
    if !principal.team_ids.is_empty() {
        return Vec::new();
    }
    principal.project_ids.iter().map(|p| p.as_uuid()).collect()
}

pub(super) fn may_execute(principal: &Principal) -> bool {
    ["worker:claim", "worker:execute", "worker:result"]
        .into_iter()
        .all(|scope| crate::tokens::principal_has_scope(principal, scope))
}

async fn context(
    state: &AppState,
    conn: &mut PgConnection,
    project: Uuid,
    capture: Uuid,
    command: Uuid,
    knowledge: bool,
) -> ApiResult<Option<(String, Value)>> {
    let row = repo::load_capture_row(conn, capture)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if row.project_id != project
        || row.media_size_bytes > 2 * 1024 * 1024
        || !matches!(
            row.media_mime.as_str(),
            "image/png" | "image/jpeg" | "image/webp"
        )
    {
        return Ok(None);
    }
    let Some(key):Option<String> = sqlx::query_scalar(
        "SELECT storage_key FROM artifacts WHERE id=$1 AND project_id=$2 AND deleted_at IS NULL AND purged_at IS NULL AND (retention_until IS NULL OR retention_until>$3)")
        .bind(row.media_artifact_id)
        .bind(project)
        .bind(state.auth().now())
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| database_error(&e))? else {return Ok(None)};
    let store = state.artifact_store().clone();
    let sha = row.media_sha256.clone();
    let size = row.media_size_bytes;
    let image = tokio::task::spawn_blocking(move || {
        store.verify_blob(&key, &sha, Some(size)).ok()?;
        let bytes = std::fs::read(store.open_blob_path(&key).ok()?).ok()?;
        Some(STANDARD.encode(bytes))
    })
    .await
    .map_err(|_| ApiError::internal_error())?;
    let Some(image) = image else { return Ok(None) };
    let view = repo::capture_view_from_row(conn, &row).await?;
    // Include this question and its completed predecessors only. A cancelled
    // question must never be resubmitted as context for a later inference.
    let mut history:Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('question',t.question,'answer',t.answer)
         FROM capture_turns current_turn JOIN capture_turns t ON t.conversation_id=current_turn.conversation_id
         JOIN worker_commands c ON c.id=t.command_id
         WHERE current_turn.command_id=$1 AND (t.command_id=$1 OR
             (t.ordinal<current_turn.ordinal AND c.status='completed'))
         ORDER BY t.ordinal DESC LIMIT 6")
        .bind(command)
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| database_error(&e))?;
    history.reverse();
    let sources: Vec<Value> = if knowledge {
        sqlx::query_scalar("SELECT jsonb_build_object('id',id,'title',title,'excerpt',left(body,1500)) FROM knowledge_documents WHERE project_id=$1 AND status='active' AND scope='project' ORDER BY id DESC LIMIT 4")
        .bind(project)
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| database_error(&e))?
    } else {
        vec![]
    };
    let notes: Vec<_> = view
        .capture
        .annotations
        .iter()
        .take(16)
        .map(|a| {
            let note: String = a
                .note
                .as_deref()
                .unwrap_or_default()
                .chars()
                .take(300)
                .collect();
            json!({"shape":a.shape,"note":note})
        })
        .collect();
    let name: String = sqlx::query_scalar("SELECT name FROM projects WHERE id=$1")
        .bind(project)
        .fetch_one(conn)
        .await
        .map_err(|e| database_error(&e))?;
    let snapshot = json!({"project_id":project,"project":name,"capture_id":capture,"summary":row.summary,"annotations":notes,"knowledge":sources,"history":history});
    let snapshot = atrium_core::redaction::redact_json_value(&snapshot);
    if snapshot.to_string().len() > 256 * 1024 {
        return Ok(None);
    }
    Ok(Some((
        format!("data:{};base64,{image}", row.media_mime),
        snapshot,
    )))
}

async fn reserve(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<bool> {
    lock_project_budget_serialization_in_tx(tx, project).await?;
    // Unknown price or a zero estimate cannot authorize another prompt once
    // either shared scope is exhausted. An estimate that fits exactly is valid.
    let current =
        crate::budgets::gate::evaluate_gate_in_tx(tx, &GateRequest::new(project, now)).await?;
    let left = current.evaluation.remaining;
    if [
        left.project_micros,
        left.project_tokens,
        left.daily_micros,
        left.daily_tokens,
    ]
    .contains(&Some(0))
    {
        return Ok(false);
    }
    let config = crate::budgets::ai::load_ai_budget_config_in_tx(tx, project).await?;
    let estimate = atrium_core::budget::estimate_model_call(
        atrium_core::budget::ModelCallPhase::Agent,
        config.agent_tokens,
        config.price,
    );
    let mut request =
        GateRequest::new(project, now).with_call_estimate(&estimate, Some(format!("capture:{id}")));
    request.capture_command_id = Some(id);
    request.reservation_phase = "capture";
    request.reservation_ttl = DEFAULT_LEASE_TTL;
    let gate = gate_and_reserve_in_tx(tx, &request).await?;
    Ok(gate.evaluation.is_allowed() && gate.reservation_id.is_some())
}

// Serialize with task and Design claims on the same worker before counting
// its leases. Separate statements see any claim committed while waiting.
async fn has_free_slot(
    conn: &mut PgConnection,
    worker: Uuid,
    now: OffsetDateTime,
) -> ApiResult<bool> {
    let capacity: i32 = sqlx::query_scalar(
        "SELECT least(capacity_slots,capacity_override) FROM workers
         WHERE id=$1 AND revoked_at IS NULL FOR UPDATE",
    )
    .bind(worker)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|e| database_error(&e))?
    .ok_or_else(lease_lost_error)?;
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE worker_id=$1 AND status IN ('claimed','running')
          AND command_lease_deadline(lease_expires_at,lease_renewed_at,$3)>$2",
    )
    .bind(worker)
    .bind(now)
    .bind(DEFAULT_LEASE_TTL)
    .fetch_one(conn)
    .await
    .map_err(|e| database_error(&e))?;
    Ok(active < i64::from(capacity))
}

pub(super) async fn claim(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_protocol_header(request.headers())?;
    let body: Claim = read_json_body(request, 1024).await?;
    ensure_bound_worker(require_bound_worker(&principal)?, body.worker_id)?;
    if !may_execute(&principal) {
        return Err(super::http::insufficient_scope_error(
            "Capture inference requires claim, execute and result scopes.",
        ));
    }
    let worker = body.worker_id.as_uuid();
    let now = state.auth().now();
    let idle = || json_ok_response(&Value::Null, false);
    if crate::supervisor::deploy_drain_active(state.pool())
        .await
        .map_err(|e| internal_error("capture drain", &e))?
    {
        return Ok(idle());
    }
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    if !has_free_slot(tx.as_mut(), worker, now).await? {
        return Ok(idle());
    }
    let allowed = projects(&principal);
    let next:Option<(Uuid,Uuid,Uuid,bool,bool)> = sqlx::query_as(
        "SELECT c.id,c.project_id,h.capture_id,t.draft,t.knowledge FROM worker_commands c JOIN capture_turns t ON c.id=t.command_id
        JOIN capture_conversations h ON h.id=t.conversation_id AND h.project_id=c.project_id JOIN projects p ON p.id=c.project_id
        WHERE c.kind='capture.chat' AND c.status='queued' AND c.project_id=ANY($1) AND c.created_at>$2-interval '3 minutes' AND p.status='active' AND p.deleted_at IS NULL
        AND NOT EXISTS (SELECT FROM project_loops pl WHERE pl.project_id=p.id
                        AND (pl.state<>'active' OR pl.only_task_id IS NOT NULL
                            OR pl.only_generation_job_id IS NOT NULL OR pl.deadline_at <= $2))
        AND NOT EXISTS (SELECT FROM project_schedules ps WHERE ps.project_id=p.id AND ps.enabled
                        AND NOT atrium_schedule_open(ps.timezone,ps.windows,ps.manual_override_until,$2))
        ORDER BY c.created_at,c.id LIMIT 1 FOR UPDATE OF c SKIP LOCKED")
        .bind(allowed)
        .bind(now)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|e| database_error(&e))?;
    let Some((id, project, capture, draft, knowledge)) = next else {
        tx.commit().await.map_err(|e| database_error(&e))?;
        return Ok(idle());
    };
    // A concurrent scope change must win before reading the screenshot or reserving funds.
    if !crate::queue::tx::loop_permits_claim_in_tx(&mut tx, project, None, now).await?
        || crate::schedule::schedule_closed_at(tx.as_mut(), project, now).await?
    {
        tx.rollback().await.map_err(|e| database_error(&e))?;
        return Ok(idle());
    }
    let snapshot = context(&state, tx.as_mut(), project, capture, id, knowledge).await?;
    let failure = if snapshot.is_none() {
        Some("unsupported_image")
    } else if reserve(&mut tx, project, id, now).await? {
        None
    } else {
        Some("budget")
    };
    if let Some(reason) = failure {
        terminal(tx.as_mut(), id, None, Some(reason), now).await?;
        tx.commit().await.map_err(|e| database_error(&e))?;
        return Ok(idle());
    }
    let (image, context) = snapshot.ok_or_else(ApiError::internal_error)?;
    let lease_id = Uuid::now_v7();
    let lease_token = generate_session_token().map_err(|_| ApiError::internal_error())?;
    sqlx::query("UPDATE worker_commands SET worker_id=$2,lease_id=$3,lease_expires_at=$5,lease_token_hash=$6,claimed_at=$4,started_at=$4,updated_at=$4,status='running',attempt=1 WHERE id=$1")
        .bind(id)
        .bind(worker)
        .bind(lease_id)
        .bind(now)
        .bind(now+DEFAULT_LEASE_TTL)
        .bind(hash_secret(&lease_token))
        .execute(tx.as_mut())
        .await
        .map_err(|e| database_error(&e))?;
    tx.commit().await.map_err(|e| database_error(&e))?;
    Ok(json_ok_response(
        &Job {
            command_id: id,
            lease_id,
            lease_token,
            lease_ttl_ms: super::lease_ttl_ms(),
            image,
            context,
            draft,
        },
        false,
    ))
}

async fn terminal(
    conn: &mut PgConnection,
    id: Uuid,
    reply: Option<&Reply>,
    failure: Option<&str>,
    now: OffsetDateTime,
) -> ApiResult<()> {
    sqlx::query("UPDATE capture_turns SET answer=$2,documentation=$3,acceptance_criteria=$4,failure=$5 WHERE command_id=$1")
        .bind(id)
        .bind(reply.map(|r|&r.answer))
        .bind(reply.and_then(|r|r.documentation.as_ref()))
        .bind(reply.and_then(|r|r.acceptance_criteria.as_ref()))
        .bind(failure)
        .execute(&mut *conn)
        .await
        .map_err(|e| database_error(&e))?;
    sqlx::query("UPDATE worker_commands SET status=$2,finished_at=$3,updated_at=$3 WHERE id=$1")
        .bind(id)
        .bind(if failure.is_some() {
            "failed"
        } else {
            "completed"
        })
        .bind(now)
        .execute(conn)
        .await
        .map_err(|e| database_error(&e))?;
    Ok(())
}

pub(super) async fn finish(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_protocol_header(request.headers())?;
    let body: Completion = read_json_body(request, 128 * 1024).await?;
    ensure_bound_worker(require_bound_worker(&principal)?, body.worker_id)?;
    let id = body.command_id;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    let (draft,status,project,hash,expiry,prior): (bool,String,Uuid,String,OffsetDateTime,Option<String>)=sqlx::query_as(
        "SELECT t.draft,c.status,c.project_id,c.lease_token_hash,
                command_lease_deadline(c.lease_expires_at,c.lease_renewed_at,$5),c.result->>'receipt'
         FROM capture_turns t JOIN worker_commands c ON c.id=t.command_id JOIN workers w ON w.id=c.worker_id
         WHERE c.id=$1 AND c.worker_id=$2 AND c.lease_id=$3 AND c.project_id=ANY($4)
           AND w.revoked_at IS NULL AND c.kind='capture.chat' AND c.lease_token_hash IS NOT NULL FOR UPDATE OF c")
        .bind(id).bind(body.worker_id.as_uuid()).bind(body.lease_id).bind(projects(&principal))
        .bind(DEFAULT_LEASE_TTL)
        .fetch_optional(tx.as_mut()).await.map_err(|e| database_error(&e))?.ok_or_else(lease_lost_error)?;
    if !verify_hashed_secret(&body.lease_token, &hash) {
        return Err(lease_lost_error());
    }
    // A replay must match the authenticated original, including partial counters.
    // Keep only a digest in the operator-visible queue.
    let receipt =
        hash_secret(&serde_json::to_string(&body).map_err(|_| ApiError::internal_error())?);
    if let Some(prior) = prior {
        if prior != receipt {
            return Err(crate::api::http::conflict_error(
                "Conflicting capture result.",
            ));
        }
        return Ok(json_ok_response(&true, true));
    }
    lock_project_budget_serialization_in_tx(&mut tx, project).await?;
    let now = state.auth().now();
    let live = status == "running" && expiry > now;
    if !live {
        let reason = if status == "cancelled" {
            "cancelled"
        } else {
            "expired"
        };
        release_reservation_in_tx(&mut tx, &format!("capture:{id}"), reason, now).await?;
        if status == "running" {
            terminal(tx.as_mut(), id, None, Some("unavailable"), now).await?;
        }
    }
    record_capture_usage_in_tx(&mut tx, project, id, body.usage.as_ref(), now).await?;
    sqlx::query(
        "UPDATE worker_commands SET result=jsonb_build_object('receipt',$2::text) WHERE id=$1",
    )
    .bind(id)
    .bind(receipt)
    .execute(tx.as_mut())
    .await
    .map_err(|e| database_error(&e))?;
    if !live {
        tx.commit().await.map_err(|e| database_error(&e))?;
        return Ok(json_ok_response(&true, false));
    }
    // The result scope authorizes billing even if the worker has lost the right
    // to run inference since its last heartbeat. Never publish that answer.
    if !may_execute(&principal) {
        terminal(tx.as_mut(), id, None, Some("unavailable"), now).await?;
        tx.commit().await.map_err(|e| database_error(&e))?;
        return Ok(json_ok_response(&true, false));
    }
    let reply = body.reply.as_ref().filter(|r| {
        valid(&r.answer, 4000)
            && match (&r.documentation, &r.acceptance_criteria) {
                (Some(doc), Some(criteria)) => draft && valid(doc, 10000) && valid(criteria, 4000),
                (None, None) => !draft,
                _ => false,
            }
    });
    let failure = if reply.is_some() {
        None
    } else if body.unsupported_image {
        Some("unsupported_image")
    } else if body.reply.is_some() {
        Some("invalid_reply")
    } else {
        Some("unavailable")
    };
    terminal(tx.as_mut(), id, reply, failure, now).await?;
    tx.commit().await.map_err(|e| database_error(&e))?;
    Ok(json_ok_response(&true, false))
}
