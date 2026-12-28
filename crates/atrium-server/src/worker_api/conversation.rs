//! Taskless worker commands: fixed deadline, no checkout, no automatic retry after lease loss.
use super::http::{
    ensure_bound_worker, json_ok_response, lease_lost_error, read_json_body, require_bound_worker,
    require_protocol_header,
};
use crate::tokens::grant::{Check, Credential, capture_execution};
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
    queue::{
        DEFAULT_LEASE_TTL, QueueError,
        claim::{ClaimAttempt, ClaimScan, ClaimTarget, WorkerSlot},
    },
    visual::{conversation::valid, repo},
};
use atrium_contracts::capture_chat::{Claim, Completion, Job, Reply};
use axum::{
    extract::{Request, State},
    response::Response,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sqlx::{Acquire, PgConnection, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

mod access;
use access::{Turn, authorized_turn};

fn projects(principal: &Principal) -> Vec<Uuid> {
    if !principal.team_ids.is_empty() {
        return Vec::new();
    }
    principal.project_ids.iter().map(|p| p.as_uuid()).collect()
}

pub(super) async fn still_permitted(
    conn: &mut PgConnection,
    project: Uuid,
    command: Uuid,
    credential: &Credential,
) -> Result<bool, QueueError> {
    let scopes = credential.scopes(conn, project, Check::Observe).await?;
    Ok(capture_execution(&scopes)
        && authorized_turn(conn, project, command, false)
            .await?
            .is_some())
}

struct Snapshot {
    image: String,
    context: Value,
    retention_until: Option<OffsetDateTime>,
}

async fn context(
    state: &AppState,
    conn: &mut PgConnection,
    project: Uuid,
    command: Uuid,
    turn: &Turn,
) -> Result<Option<Snapshot>, QueueError> {
    let capture = turn.capture;
    let Some(row) = sqlx::query(
        "SELECT a.storage_key,a.sha256,a.size_bytes,a.mime,a.retention_until,v.summary,p.name
           FROM visual_captures v JOIN projects p ON p.id=v.project_id
           JOIN artifacts a ON a.id=v.media_artifact_id AND a.project_id=v.project_id
          WHERE v.id=$1 AND v.project_id=$2 AND v.kind='screenshot'
            AND v.created_by_account_id=$3 AND a.uploaded_by=$3 AND a.kind='capture_media'
            AND a.mime IN ('image/png','image/jpeg','image/webp') AND a.size_bytes BETWEEN 1 AND 2097152
            AND a.deleted_at IS NULL AND a.purged_at IS NULL
            AND (a.retention_until IS NULL OR a.retention_until>$4) FOR SHARE OF a",
    )
    .bind(capture).bind(project).bind(turn.author).bind(state.auth().now())
    .fetch_optional(&mut *conn).await?
    else {
        return Ok(None);
    };
    let key: String = row.try_get("storage_key")?;
    let sha: String = row.try_get("sha256")?;
    let mime: String = row.try_get("mime")?;
    let size = u64::try_from(row.try_get::<i64, _>("size_bytes")?)
        .map_err(|_| QueueError::CorruptRow("capture size"))?;
    let name: &str = row.try_get("name")?;
    let summary: Option<&str> = row.try_get("summary")?;
    let store = state.artifact_store().clone();
    let image = tokio::task::spawn_blocking(move || {
        let bytes = store.read_blob_verified(&key, &sha, Some(size)).ok()?;
        (crate::artifacts::detect_mime(&bytes) == Some(mime.as_str()))
            .then(|| format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
    })
    .await
    .map_err(|_| QueueError::Internal("capture inspection interrupted"))?;
    let Some(image) = image else { return Ok(None) };
    let annotations = repo::load_annotations_for_capture(conn, capture).await?;
    // Include this question and its completed predecessors only. A cancelled
    // question must never be resubmitted as context for a later inference.
    let mut history:Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('question',t.question,'answer',t.answer)
         FROM capture_turns current_turn JOIN capture_turns t ON t.conversation_id=current_turn.conversation_id
         JOIN worker_commands c ON c.id=t.command_id AND c.project_id=$2 AND c.kind='capture.chat'
         WHERE current_turn.command_id=$1 AND (t.command_id=$1 OR
             (t.ordinal<current_turn.ordinal AND c.status='completed'))
         ORDER BY t.ordinal DESC LIMIT 6 FOR SHARE OF t")
        .bind(command)
        .bind(project)
        .fetch_all(&mut *conn)
        .await?;
    history.reverse();
    let sources: Vec<Value> = if turn.knowledge {
        sqlx::query_scalar("SELECT jsonb_build_object('id',id,'title',title,'excerpt',left(body,1500)) FROM knowledge_documents WHERE project_id=$1 AND status='active' AND scope='project' ORDER BY id DESC LIMIT 4 FOR SHARE")
        .bind(project)
        .fetch_all(&mut *conn)
        .await?
    } else {
        vec![]
    };
    let notes: Vec<_> = annotations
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
    let snapshot = json!({"project_id":project,"project":name,"capture_id":capture,"summary":summary,"annotations":notes,"knowledge":sources,"history":history});
    let snapshot = atrium_core::redaction::redact_json_value(&snapshot);
    if snapshot.to_string().len() > 256 * 1024 {
        return Ok(None);
    }
    Ok(Some(Snapshot {
        image,
        context: snapshot,
        retention_until: row.try_get("retention_until")?,
    }))
}

async fn reserve(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    id: Uuid,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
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

pub(super) async fn claim(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_protocol_header(request.headers())?;
    let credential = &super::http::worker_credential(&state, &principal, request.headers())?;
    let body: Claim = read_json_body(request, 1024).await?;
    ensure_bound_worker(require_bound_worker(&principal)?, body.worker_id)?;
    if !capture_execution(&principal.scopes) {
        return Err(super::http::insufficient_scope_error(
            "Capture inference requires claim, execute and result scopes.",
        ));
    }
    let allowed = &projects(&principal);
    let state = &state;
    let job = ClaimScan::run(allowed, |mut scan| async move {
        let result = claim_once(state, credential, allowed, &mut scan).await;
        (scan, result)
    })
    .await?;
    Ok(json_ok_response(&job, false))
}

async fn next_question(
    conn: &mut PgConnection,
    allowed: &[Uuid],
    now: OffsetDateTime,
    examined: &[Uuid],
) -> Result<Option<(Uuid, Uuid, OffsetDateTime)>, QueueError> {
    Ok(sqlx::query_as(
        "SELECT c.id,c.project_id,c.created_at FROM worker_commands c JOIN projects p ON p.id=c.project_id
        WHERE c.kind='capture.chat' AND c.status='queued' AND c.project_id=ANY($1) AND c.created_at>$2-interval '3 minutes' AND p.status='active' AND p.deleted_at IS NULL
        AND c.id <> ALL($3::uuid[])
        AND NOT EXISTS (SELECT FROM project_loops pl WHERE pl.project_id=p.id
                        AND (pl.state<>'active' OR pl.only_task_id IS NOT NULL
                            OR pl.only_generation_job_id IS NOT NULL OR pl.deadline_at <= $2))
        AND NOT EXISTS (SELECT FROM project_schedules ps WHERE ps.project_id=p.id AND ps.enabled
                        AND NOT atrium_schedule_open(ps.timezone,ps.windows,ps.manual_override_until,$2))
        ORDER BY c.created_at,c.id LIMIT 1 FOR UPDATE OF c SKIP LOCKED")
        .bind(allowed)
        .bind(now)
        .bind(examined)
        .fetch_optional(conn)
        .await?)
}

async fn claim_once(
    state: &AppState,
    credential: &Credential,
    allowed: &[Uuid],
    scan: &mut ClaimScan,
) -> Result<ClaimAttempt<Job>, QueueError> {
    let worker = credential.worker;
    let mut tx = state.pool().begin().await?;
    let Some(slot) = WorkerSlot::lock(
        &mut tx,
        worker,
        state.auth().now(),
        &crate::queue::QueueConfig::for_server(state),
    )
    .await?
    else {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Empty);
    };
    if allowed.is_empty()
        || slot.stale_build
        || crate::supervisor::deploy_draining_in_tx(&mut tx).await?
    {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Empty);
    }
    let next = next_question(tx.as_mut(), allowed, state.auth().now(), scan.examined()).await?;
    let Some((id, project, created_at)) = next else {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Empty);
    };
    scan.selected(&mut tx, id).await?;
    lock_project_budget_serialization_in_tx(&mut tx, project).await?;
    // Recheck the schedule, scope and both parties after any wait. A busy
    // project keeps its original question and has no reservation or attempt.
    let now = state.auth().now();
    if created_at + time::Duration::minutes(3) <= now
        || !crate::queue::tx::loop_permits_claim_in_tx(&mut tx, project, None, now).await?
        || !ClaimTarget::Capture
            .authorized(&mut tx, credential, project, Check::Observe)
            .await?
        || crate::supervisor::deploy_draining_in_tx(&mut tx).await?
    {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Stale);
    }
    let Some(turn) = authorized_turn(tx.as_mut(), project, id, true).await? else {
        return reject(tx, id, "unavailable", now).await;
    };
    let Some(snapshot) = context(state, tx.as_mut(), project, id, &turn).await? else {
        return reject(tx, id, "unsupported_image", now).await;
    };
    let now = state.auth().now();
    if !reserve(&mut tx, project, id, now).await? {
        return reject(tx, id, "budget", now).await;
    }
    let lease_id = Uuid::now_v7();
    let lease_token = generate_session_token()?;
    sqlx::query("UPDATE worker_commands SET worker_id=$2,lease_id=$3,lease_expires_at=$5,lease_token_hash=$6,claimed_at=$4,started_at=$4,updated_at=$4,status='running',attempt=1 WHERE id=$1")
        .bind(id)
        .bind(worker)
        .bind(lease_id)
        .bind(now)
        .bind(now+DEFAULT_LEASE_TTL)
        .bind(hash_secret(&lease_token))
        .execute(tx.as_mut())
        .await?;
    // Media IO and budget reconciliation can outlast an authorization or
    // overlap a deploy. Keep the claim and its hold invisible until both are
    // still valid. Lock the drain row last to avoid blocking the supervisor.
    let deadline = (now + DEFAULT_LEASE_TTL).min(created_at + time::Duration::minutes(3));
    if !ClaimTarget::Capture
        .permitted(
            &mut tx,
            &slot,
            Some(credential),
            project,
            now,
            snapshot
                .retention_until
                .map_or(deadline, |end| end.min(deadline)),
        )
        .await?
    {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Stale);
    }
    tx.commit().await?;
    Ok(ClaimAttempt::Claimed(Box::new(Job {
        command_id: id,
        lease_id,
        lease_token,
        lease_ttl_ms: super::lease_ttl_ms(),
        image: snapshot.image,
        context: snapshot.context,
        draft: turn.draft,
    })))
}

async fn reject(
    mut tx: Transaction<'_, Postgres>,
    id: Uuid,
    reason: &'static str,
    now: OffsetDateTime,
) -> Result<ClaimAttempt<Job>, QueueError> {
    terminal(tx.as_mut(), id, None, Some(reason), now).await?;
    tx.commit().await?;
    Ok(ClaimAttempt::Stale)
}

async fn terminal(
    conn: &mut PgConnection,
    id: Uuid,
    reply: Option<&Reply>,
    failure: Option<&str>,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    sqlx::query("UPDATE capture_turns SET answer=$2,documentation=$3,acceptance_criteria=$4,failure=$5 WHERE command_id=$1")
        .bind(id)
        .bind(reply.map(|r|&r.answer))
        .bind(reply.and_then(|r|r.documentation.as_ref()))
        .bind(reply.and_then(|r|r.acceptance_criteria.as_ref()))
        .bind(failure)
        .execute(&mut *conn)
        .await?;
    sqlx::query("UPDATE worker_commands SET status=$2,finished_at=$3,updated_at=$3 WHERE id=$1")
        .bind(id)
        .bind(if failure.is_some() {
            "failed"
        } else {
            "completed"
        })
        .bind(now)
        .execute(conn)
        .await?;
    Ok(())
}

/// The result scope authorizes a receipt and its measured usage. An answer
/// additionally requires the full inference grant at publication time.
async fn may_publish(
    conn: &mut PgConnection,
    credential: &Credential,
    project: Uuid,
) -> ApiResult<bool> {
    let scopes = credential.scopes(conn, project, Check::Delivery).await?;
    if !crate::tokens::scopes_satisfy(&scopes, "worker:result") {
        return Err(lease_lost_error());
    }
    Ok(capture_execution(&scopes))
}

fn answer(body: &Completion, draft: bool) -> (Option<&Reply>, Option<&'static str>) {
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
    (reply, failure)
}

pub(super) async fn finish(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_protocol_header(request.headers())?;
    let credential = super::http::worker_credential(&state, &principal, request.headers())?;
    let body: Completion = read_json_body(request, 128 * 1024).await?;
    ensure_bound_worker(require_bound_worker(&principal)?, body.worker_id)?;
    let id = body.command_id;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    // The transcript can be removed before the paid worker returns. The
    // original command and lease remain the authority for measured usage.
    let (status,project,hash,expiry,prior): (String,Uuid,String,OffsetDateTime,Option<String>)=sqlx::query_as(
        "SELECT c.status,c.project_id,c.lease_token_hash,
                command_lease_deadline(c.lease_expires_at,c.lease_renewed_at,$5),c.result->>'receipt'
         FROM workers w JOIN worker_commands c ON c.worker_id=w.id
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
        may_publish(tx.as_mut(), &credential, project).await?;
        if prior != receipt {
            return Err(crate::api::http::conflict_error(
                "Conflicting capture result.",
            ));
        }
        return Ok(json_ok_response(&true, true));
    }
    lock_project_budget_serialization_in_tx(&mut tx, project).await?;
    let turn = if status == "running"
        && expiry > state.auth().now()
        && capture_execution(&principal.scopes)
    {
        authorized_turn(tx.as_mut(), project, id, true).await?
    } else {
        None
    };
    sqlx::query(
        "UPDATE worker_commands SET result=jsonb_build_object('receipt',$2::text) WHERE id=$1",
    )
    .bind(id)
    .bind(receipt)
    .execute(tx.as_mut())
    .await
    .map_err(|e| database_error(&e))?;
    // Both the ledger and the private transcript can wait on another writer.
    // On expiry undo the provisional consumption before recording late usage
    // against the released hold. A lost reporting grant rolls back everything.
    let now = credential.now();
    if let Some(turn) = turn.filter(|_| expiry > now) {
        let mut work = tx.begin().await.map_err(|e| database_error(&e))?;
        let (reply, failure) = answer(&body, turn.draft);
        terminal(work.as_mut(), id, reply, failure, now).await?;
        record_capture_usage_in_tx(&mut work, project, id, body.usage.as_ref(), now).await?;
        if may_publish(work.as_mut(), &credential, project).await? && expiry > credential.now() {
            work.commit().await.map_err(|e| database_error(&e))?;
            tx.commit().await.map_err(|e| database_error(&e))?;
            return Ok(json_ok_response(&true, false));
        }
        work.rollback().await.map_err(|e| database_error(&e))?;
    }
    if status == "running" {
        terminal(tx.as_mut(), id, None, Some("unavailable"), credential.now()).await?;
    }
    let now = credential.now();
    if status != "running" || expiry <= now {
        let reason = if status == "cancelled" {
            "cancelled"
        } else {
            "expired"
        };
        release_reservation_in_tx(&mut tx, &format!("capture:{id}"), reason, now).await?;
    }
    record_capture_usage_in_tx(&mut tx, project, id, body.usage.as_ref(), now).await?;
    may_publish(tx.as_mut(), &credential, project).await?;
    tx.commit().await.map_err(|e| database_error(&e))?;
    Ok(json_ok_response(&true, false))
}
