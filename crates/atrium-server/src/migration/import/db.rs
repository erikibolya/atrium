use super::{
    ApiError, ApiResult, AppState, Value, check, invalid,
    validate::{Batch, rows, text},
};
use crate::{
    api::http::conflict_error,
    artifacts::{service::lock_total_quota, storage::StoredBlobProbe},
};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;
type Tx<'a> = Transaction<'a, Postgres>;

// Annotations, design variants and decisions live inside their parent records.
// Only these collections have independent immutable history rows.
fn history_rows(payload: &Value) -> ApiResult<Vec<&Value>> {
    let mut records = Vec::new();
    for key in [
        "projects",
        "tasks",
        "runs",
        "run_events",
        "knowledge_documents",
        "design_studies",
        "artifacts",
        "captures",
        "rounds",
    ] {
        records.extend(rows(payload, key)?);
    }
    Ok(records)
}

fn conflict() -> ApiError {
    conflict_error("Legacy identity, mapping, project or stored artifact conflict.")
}

// Never interpolate SQLx diagnostics: constraint errors can include the
// entire failing row, even when the violation is unrelated to that column.
pub(super) fn db_error(e: sqlx::Error) -> ApiError {
    if let sqlx::Error::Database(db) = e {
        if db.is_unique_violation() || db.is_foreign_key_violation() {
            return conflict();
        }
        if db.is_check_violation() {
            return invalid();
        }
    }
    ApiError::internal_error()
}

pub(super) async fn preflight(
    tx: &mut Tx<'_>,
    state: &AppState,
    b: &Batch,
    hash: &str,
) -> ApiResult<bool> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('legacy-import-v1',0))")
        .execute(tx.as_mut())
        .await
        .map_err(db_error)?;
    let replay: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT FROM legacy_import_batches WHERE plan_sha256=$1)")
            .bind(hash)
            .fetch_one(tx.as_mut())
            .await
            .map_err(db_error)?;
    if replay {
        verify_replay(tx, b, hash).await?;
        verify_store(state, b)?;
        return Ok(true);
    }
    let p = &b.payload;
    let collision: bool = sqlx::query_scalar(
        "WITH ids AS (SELECT * FROM jsonb_to_recordset($1) i(atrium_id uuid)),
         targets AS (SELECT * FROM jsonb_to_recordset($2) p(id uuid,slug text))
         SELECT EXISTS(SELECT FROM legacy_id_map m JOIN ids i USING(atrium_id)
           UNION ALL SELECT FROM projects p JOIN targets x ON p.id=x.id OR lower(p.slug)=x.slug
           UNION ALL SELECT FROM tasks t JOIN ids i ON t.id=i.atrium_id
           UNION ALL SELECT FROM knowledge_documents d JOIN ids i ON d.id=i.atrium_id
           UNION ALL SELECT FROM artifacts a JOIN ids i ON a.id=i.atrium_id
           UNION ALL SELECT FROM visual_captures c JOIN ids i ON c.id=i.atrium_id
           UNION ALL SELECT FROM visual_rounds r JOIN ids i ON r.id=i.atrium_id)",
    )
    .bind(&b.plan["id_map"])
    .bind(&p["projects"])
    .fetch_one(tx.as_mut())
    .await
    .map_err(db_error)?;
    if collision {
        return Err(conflict());
    }
    // A verified upload must never silently deduplicate onto different bytes.
    // Recheck after publication under the store's per-hash locks.
    for (hash, (size, _)) in &b.blobs {
        let key = crate::artifacts::storage::storage_key_for(&hash[7..]);
        let store = state.artifact_store();
        match store.probe_stored_blob(&key).map_err(|_| conflict())? {
            StoredBlobProbe::Missing => {}
            StoredBlobProbe::Unsafe => return Err(conflict()),
            StoredBlobProbe::Present { .. } => {
                store
                    .verify_blob(&key, hash, Some(*size as u64))
                    .map_err(|_| conflict())?;
            }
        }
    }
    // Require each explicit mapping to resolve to an active account. Where
    // the export provides an email it must also match the same identity.
    let active:Vec<Uuid>=sqlx::query_scalar(
        "SELECT a.id FROM accounts a JOIN jsonb_to_recordset($1) m(mapped_account_id uuid,email text)
           ON a.id=m.mapped_account_id AND (m.email IS NULL OR lower(m.email)=lower(a.email))
         WHERE a.status='active' ORDER BY a.id FOR SHARE OF a")
        .bind(&p["accounts"]).fetch_all(tx.as_mut()).await.map_err(db_error)?;
    if b.plan["counts"]["import"]["accounts"]["mapped"] != active.len() {
        return Err(conflict());
    }
    let config = state.artifact_store().config();
    lock_total_quota(tx).await?;
    let (mut bytes,mut count):(i64,i64)=sqlx::query_as("SELECT coalesce(sum(size_bytes),0)::bigint,count(*) FROM artifacts WHERE purged_at IS NULL")
        .fetch_one(tx.as_mut()).await.map_err(db_error)?;
    let sizes:Vec<(i64,i64)>=sqlx::query_as("SELECT sum(size_bytes)::bigint,count(*) FROM jsonb_to_recordset($1) a(project_id uuid,size_bytes bigint) GROUP BY project_id")
        .bind(&p["artifacts"]).fetch_all(tx.as_mut()).await.map_err(db_error)?;
    let over = |n: i64, cap: Option<u64>| {
        cap.is_some_and(|max| u64::try_from(n).unwrap_or(u64::MAX) > max)
    };
    for (size, n) in sizes {
        bytes = bytes.saturating_add(size);
        count = count.saturating_add(n);
        if over(size, config.project_max_bytes)
            || over(n, config.project_max_count)
            || over(bytes, config.total_max_bytes)
            || over(count, config.total_max_count)
        {
            return Err(conflict_error("Artifact quota exceeded."));
        }
    }
    Ok(false)
}

async fn verify_replay(tx: &mut Tx<'_>, b: &Batch, hash: &str) -> ApiResult<()> {
    let valid: bool = sqlx::query_scalar(concat!(
        "WITH expected_history AS (",
        include_str!("db/history.sql"),
        "), expected_ids AS (
            SELECT * FROM jsonb_to_recordset($2)
                i(atrium_id uuid,source_system text,entity_kind text,legacy_id text)
         ), mapped AS (
            SELECT * FROM legacy_id_map WHERE plan_sha256=$3
         ), stored_history AS (
            SELECT h.* FROM mapped JOIN legacy_import_history h USING(atrium_id)
         )
         SELECT EXISTS(
            SELECT FROM legacy_import_batches
            WHERE plan_sha256=$3 AND source_system=$5 AND counts=$6)
         AND NOT EXISTS(
            SELECT FROM expected_ids i FULL JOIN mapped m USING(atrium_id)
            WHERE (i.source_system,i.entity_kind,i.legacy_id)
               IS DISTINCT FROM (m.source_system,m.entity_kind,m.legacy_id))
         AND NOT EXISTS(
            SELECT FROM expected_history e FULL JOIN stored_history h USING(atrium_id)
            WHERE (e.project_id,e.record) IS DISTINCT FROM (h.project_id,h.record))
         AND NOT EXISTS(SELECT FROM jsonb_to_recordset($4) x(id uuid,sha256 text,storage_key text,size_bytes bigint)
         LEFT JOIN artifacts a ON a.id=x.id AND a.sha256=x.sha256 AND a.storage_key=x.storage_key
           AND a.size_bytes=x.size_bytes AND a.purged_at IS NULL WHERE a.id IS NULL)
         AND NOT EXISTS(
            SELECT FROM jsonb_to_recordset($7) x(project_id uuid,account_id uuid,role text)
            LEFT JOIN project_memberships m USING(project_id,account_id)
            WHERE m.role IS DISTINCT FROM x.role)
         AND NOT EXISTS(
            SELECT FROM jsonb_to_recordset($8)
                x(id uuid,project_id uuid,task_id uuid,round_id uuid,created_at timestamptz)
            JOIN jsonb_to_recordset($9) y(id uuid,created_at timestamptz) ON y.id=x.round_id
            LEFT JOIN visual_captures c ON c.id=x.id AND c.project_id=x.project_id
                AND c.task_id=x.task_id AND c.round_id=y.id
            LEFT JOIN visual_rounds r ON r.id=y.id AND r.project_id=x.project_id
                AND r.task_id=x.task_id AND r.capture_id=x.id
            WHERE (c.created_at,c.submitted_at,r.created_at,r.submitted_at)
               IS DISTINCT FROM (x.created_at,y.created_at,y.created_at,y.created_at))"
    ))
    .bind(sqlx::types::Json(history_rows(&b.payload)?))
    .bind(&b.plan["id_map"])
    .bind(hash)
    .bind(&b.payload["artifacts"])
    .bind(text(&b.payload, "source_system")?)
    .bind(&b.plan["counts"]["import"])
    .bind(&b.payload["memberships"])
    .bind(&b.payload["captures"])
    .bind(&b.payload["rounds"])
    .fetch_one(tx.as_mut())
    .await
    .map_err(db_error)?;
    if !valid {
        return Err(conflict());
    }
    Ok(())
}

pub(super) fn verify_store(state: &AppState, b: &Batch) -> ApiResult<()> {
    for (hash, (size, _)) in &b.blobs {
        let key = crate::artifacts::storage::storage_key_for(&hash[7..]);
        state
            .artifact_store()
            .verify_blob(&key, hash, Some(*size as u64))
            .map_err(|_| conflict())?;
    }
    Ok(())
}

pub(super) async fn insert(
    tx: &mut Tx<'_>,
    b: &Batch,
    actor: Uuid,
    hash: &str,
    inspection: &Value,
    retention: Option<time::OffsetDateTime>,
) -> ApiResult<()> {
    let p = &b.payload;
    sqlx::query("INSERT INTO legacy_import_batches(plan_sha256,source_system,imported_by,counts) VALUES ($1,$2,$3,$4)")
        .bind(hash).bind(text(p,"source_system")?).bind(actor).bind(&b.plan["counts"]["import"]).execute(tx.as_mut()).await.map_err(db_error)?;
    sqlx::query("INSERT INTO legacy_id_map(source_system,entity_kind,legacy_id,atrium_id,plan_sha256)
        SELECT source_system,entity_kind,legacy_id,atrium_id,$2 FROM jsonb_to_recordset($1) x(source_system text,entity_kind text,legacy_id text,atrium_id uuid)")
        .bind(&b.plan["id_map"]).bind(hash).execute(tx.as_mut()).await.map_err(db_error)?;
    sqlx::query(
        "INSERT INTO projects(id,name,slug,description,status,archived_at,review_policy,created_by)
        SELECT id,name,slug,coalesce(description,''),'archived',now(),'human_approval',$2
        FROM jsonb_to_recordset($1) p(id uuid,name text,slug text,description text)",
    )
    .bind(&p["projects"])
    .bind(actor)
    .execute(tx.as_mut())
    .await
    .map_err(db_error)?;
    // Project insert triggers seed an active loop and default roster.
    // Stop scheduling and disable configurable agents before publication.
    // The system orchestrator must stay present and active (migration 0049).
    sqlx::query(
        "UPDATE project_loops SET state='stopped',stop_reason='stopped_by_human',
          stopped_at=now(),stopped_by=$2,updated_by=$2 WHERE project_id IN
          (SELECT id FROM jsonb_to_recordset($1) p(id uuid))",
    )
    .bind(&p["projects"])
    .bind(actor)
    .execute(tx.as_mut())
    .await
    .map_err(db_error)?;
    sqlx::query(
        "UPDATE agent_instances SET status='disabled' WHERE NOT system_managed AND project_id IN
        (SELECT id FROM jsonb_to_recordset($1) p(id uuid))",
    )
    .bind(&p["projects"])
    .execute(tx.as_mut())
    .await
    .map_err(db_error)?;
    sqlx::query("INSERT INTO project_memberships(project_id,account_id,role,created_by)
        SELECT project_id,account_id,role,$2 FROM jsonb_to_recordset($1) m(project_id uuid,account_id uuid,role text)")
        .bind(&p["memberships"]).bind(actor).execute(tx.as_mut()).await.map_err(db_error)?;
    sqlx::query("INSERT INTO tasks(id,project_id,parent_id,title,description,kind,status,priority,acceptance_criteria,created_by)
        SELECT id,project_id,parent_task_id,title,coalesce(description,''),kind,
         CASE WHEN status='review' THEN 'backlog' ELSE status END,priority,acceptance_criteria,$2
        FROM jsonb_to_recordset($1) t(id uuid,project_id uuid,parent_task_id uuid,title text,description text,
            kind text,status text,priority integer,acceptance_criteria text)")
        .bind(&p["tasks"]).bind(actor).execute(tx.as_mut()).await.map_err(db_error)?;
    sqlx::query(
        "INSERT INTO task_dependencies(task_id,project_id,depends_on_task_id)
        SELECT id,project_id,unnest(depends_on_task_ids) FROM jsonb_to_recordset($1)
        t(id uuid,project_id uuid,depends_on_task_ids uuid[])",
    )
    .bind(&p["tasks"])
    .execute(tx.as_mut())
    .await
    .map_err(db_error)?;
    sqlx::query("INSERT INTO knowledge_documents(id,project_id,scope,role_key,status,title,summary,body,citations,content_hash,content_bytes,created_by)
        SELECT id,project_id,scope,role_key,'proposed',title,summary,body,citations,content_hash,content_bytes,$2
        FROM jsonb_to_recordset($1) d(id uuid,project_id uuid,scope text,role_key text,title text,summary text,body text,
          citations jsonb,content_hash text,content_bytes int)")
        .bind(sqlx::types::Json(&b.documents)).bind(actor).execute(tx.as_mut()).await.map_err(db_error)?;
    let history_ids: Vec<_> = b.documents.iter().map(|_| Uuid::now_v7()).collect();
    sqlx::query("INSERT INTO knowledge_document_history(id,document_id,project_id,action,status_after,version,actor_type,actor_id,actor_account_id)
        SELECT ($3::uuid[])[n], (d->>'id')::uuid,(d->>'project_id')::uuid,'proposed','proposed',1,'user',$2::uuid::text,$2
        FROM jsonb_array_elements($1) WITH ORDINALITY AS docs(d,n)")
        .bind(sqlx::types::Json(&b.documents)).bind(actor).bind(history_ids).execute(tx.as_mut()).await.map_err(db_error)?;
    sqlx::query("INSERT INTO artifacts(id,project_id,task_id,uploaded_by,filename,mime,size_bytes,sha256,storage_key,kind,
        source,retention_until,active_content,security_flags,metadata)
        SELECT id,project_id,task_id,$2,filename,mime,size_bytes,sha256,storage_key,kind,'legacy_import',$4,false,
          jsonb_build_object('active_content',false,'secret_scanned',$3::jsonb->sha256->'scanned'),$3::jsonb->sha256->'metadata'
        FROM jsonb_to_recordset($1) a(id uuid,project_id uuid,task_id uuid,filename text,mime text,size_bytes bigint,
           sha256 text,storage_key text,kind text)")
        .bind(&p["artifacts"]).bind(actor).bind(inspection).bind(retention).execute(tx.as_mut()).await.map_err(db_error)?;
    visual(tx, p, inspection).await?;
    let history = history_rows(p)?;
    let inserted = sqlx::query(concat!(
        "INSERT INTO legacy_import_history(atrium_id,project_id,record) ",
        include_str!("db/history.sql")
    ))
    .bind(sqlx::types::Json(&history))
    .execute(tx.as_mut())
    .await
    .map_err(db_error)?;
    check(inserted.rows_affected() == history.len() as u64)?;
    sqlx::query("SET CONSTRAINTS ALL IMMEDIATE")
        .execute(tx.as_mut())
        .await
        .map_err(db_error)?;
    Ok(())
}

async fn visual(tx: &mut Tx<'_>, p: &Value, inspection: &Value) -> ApiResult<()> {
    if rows(p, "captures")?.is_empty() {
        return Ok(());
    }
    sqlx::query("INSERT INTO visual_captures(id,project_id,task_id,round_id,kind,source,url,page_title,viewport_width,viewport_height,
        device_scale_factor,scroll_x,scroll_y,media_artifact_id,media_width,media_height,duration_ms,fps,trace_artifact_id,
        summary,source_client,created_by_kind,created_by_id,created_by_account_id,created_at,submitted_at)
        SELECT c.id,project_id,task_id,round_id,kind,'extension',url,page_title,(media->>'width')::int,(media->>'height')::int,
        1,0,0,(media->>'artifact_id')::uuid,
        coalesce(($2::jsonb->(media->>'sha256')->'metadata'->'media'->>'width')::int,(media->>'width')::int),
        coalesce(($2::jsonb->(media->>'sha256')->'metadata'->'media'->>'height')::int,(media->>'height')::int),
        (media->>'duration_ms')::bigint,
        (media->>'fps')::float8,trace_artifact_id,summary,'legacy-import',created_by->>'kind',created_by->>'id',
        CASE WHEN created_by->>'kind'='user' THEN (created_by->>'id')::uuid END,c.created_at,r.created_at
        FROM jsonb_to_recordset($1) c(id uuid,project_id uuid,task_id uuid,round_id uuid,kind text,url text,page_title text,
        media jsonb,trace_artifact_id uuid,summary text,created_by jsonb,created_at timestamptz)
        JOIN jsonb_to_recordset($3) r(id uuid,created_at timestamptz) ON r.id=c.round_id")
        .bind(&p["captures"]).bind(inspection).bind(&p["rounds"]).execute(tx.as_mut()).await.map_err(db_error)?;
    sqlx::query("INSERT INTO visual_rounds(id,project_id,task_id,capture_id,kind,round_number,summary,source_client,created_by_kind,
        created_by_id,created_by_account_id,created_at,submitted_at)
        SELECT id,project_id,task_id,capture_id,'intake',1,summary,'legacy-import',created_by->>'kind',created_by->>'id',
        CASE WHEN created_by->>'kind'='user' THEN (created_by->>'id')::uuid END,created_at,created_at
        FROM jsonb_to_recordset($1) r(id uuid,project_id uuid,task_id uuid,capture_id uuid,summary text,created_by jsonb,created_at timestamptz)")
        .bind(&p["rounds"]).execute(tx.as_mut()).await.map_err(db_error)?;
    sqlx::query("INSERT INTO visual_round_artifacts(round_id,ordinal,kind,artifact_id)
        SELECT id,n-1,a->>'kind',(a->>'artifact_id')::uuid FROM jsonb_to_recordset($1) r(id uuid,artifacts jsonb)
        CROSS JOIN LATERAL jsonb_array_elements(artifacts) WITH ORDINALITY AS refs(a,n)")
        .bind(&p["rounds"]).execute(tx.as_mut()).await.map_err(db_error)?;
    sqlx::query("INSERT INTO visual_annotations(id,capture_id,round_id,ordinal,shape_type,geometry,style,time_at_ms,time_start_ms,time_end_ms,
        note,author_kind,author_id,created_at)
        SELECT (a->>'id')::uuid,id,round_id,n-1,a->>'type',a-ARRAY['id','legacy_id','dedupe_key','style','time','note'],a->'style',
        (a->'time'->>'at_ms')::bigint,(a->'time'->>'start_ms')::bigint,(a->'time'->>'end_ms')::bigint,a->>'note',
        created_by->>'kind',created_by->>'id',created_at
        FROM jsonb_to_recordset($1) c(id uuid,round_id uuid,annotations jsonb,created_by jsonb,created_at timestamptz)
        CROSS JOIN LATERAL jsonb_array_elements(annotations) WITH ORDINALITY AS ann(a,n)")
        .bind(&p["captures"]).execute(tx.as_mut()).await.map_err(db_error)?;
    Ok(())
}
