//! Static projections only. Never serialize whole domain rows or opaque JSON.
use std::collections::BTreeMap;

use atrium_contracts::capture::AnnotationShape;
use atrium_contracts::migration::export::{ExportFile, ExportManifest, ProjectExport};
use atrium_core::redaction::{REDACTED, redact_text};
use serde_json::Value;
use sqlx::PgConnection;
use tokio_stream::StreamExt;
use uuid::Uuid;

use super::{database, limit};
use crate::artifacts::storage::content_sha256;
use crate::error::{ApiError, ApiResult};

const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_LINE: usize = 262_144;
const MAX_RECORDS: usize = 100_000;

const TABLES: &[(&str, &str)] = &[
    ("projects", "SELECT id,name,description,status,created_by,created_at,updated_at,archived_at
        FROM projects WHERE id=$1 AND deleted_at IS NULL"),
    ("project_memberships", "SELECT project_id,account_id,role,created_at,updated_at
        FROM project_memberships WHERE project_id=$1 ORDER BY account_id"),
    ("roles", "SELECT id,project_id,key,name,status,system FROM roles WHERE project_id=$1 ORDER BY id"),
    ("tasks", "SELECT t.id,t.project_id,p.id AS parent_id,t.title,t.description,t.kind,t.status,
        t.priority,t.role_key,t.acceptance_criteria,t.attempts_used,t.revision,t.created_by,t.created_at,t.updated_at
        FROM visible t LEFT JOIN visible p ON p.id=t.parent_id ORDER BY t.id"),
    ("task_dependencies", "SELECT d.project_id,d.task_id,d.depends_on_task_id,d.created_at
        FROM task_dependencies d JOIN visible t ON t.id=d.task_id JOIN visible p ON p.id=d.depends_on_task_id
        WHERE d.project_id=$1 ORDER BY d.task_id,d.depends_on_task_id"),
    ("runs", "SELECT r.id,t.project_id,r.task_id,r.attempt_number,r.status,r.failure_class,r.failure_reason,
        r.verify_exit_code,r.tokens_in,r.tokens_out,r.cost_usd::text,r.started_at,r.finished_at,r.created_at
        FROM runs r JOIN visible t ON t.id=r.task_id ORDER BY r.id"),
    ("events", "SELECT e.seq,e.event_id,e.project_id,e.task_id,e.run_id,e.type,e.schema_version,e.occurred_at
        FROM events e WHERE e.project_id=$1 AND (e.task_id IS NULL OR e.task_id IN (SELECT id FROM visible))
        AND (e.run_id IS NULL OR EXISTS (SELECT FROM runs r JOIN visible t ON t.id=r.task_id
            WHERE r.id=e.run_id AND (e.task_id IS NULL OR e.task_id=t.id))) ORDER BY e.seq"),
    ("legacy_runs", "SELECT h.atrium_id AS id,h.project_id,t.id AS task_id,h.record->>'status' AS status,
        h.record->>'attempt' AS attempt,h.record->>'started_at' AS started_at,h.record->>'ended_at' AS ended_at,
        h.record->>'cost_usd' AS cost_usd,h.record->>'tokens' AS tokens,h.record->>'verify_exit_code' AS verify_exit_code
        FROM legacy_import_history h JOIN legacy_id_map m USING(atrium_id)
        JOIN visible t ON h.record->>'task_id'=t.id::text
        WHERE h.project_id=$1 AND m.entity_kind='run' ORDER BY h.atrium_id"),
    ("legacy_run_events", "SELECT h.atrium_id AS event_id,h.project_id,t.id AS task_id,r.atrium_id AS run_id,
        h.record->>'type' AS type,h.record->>'legacy_created_at' AS occurred_at
        FROM legacy_import_history h JOIN legacy_id_map m USING(atrium_id)
        JOIN visible t ON h.record->>'task_id'=t.id::text
        JOIN legacy_import_history r ON r.atrium_id::text=h.record->>'run_id' AND r.project_id=$1
            AND r.record->>'task_id'=t.id::text
        JOIN legacy_id_map rm ON rm.atrium_id=r.atrium_id AND rm.entity_kind='run'
        WHERE h.project_id=$1 AND m.entity_kind='run_event' ORDER BY h.atrium_id"),
    ("budget_limits", "SELECT id,project_id,task_id,scope,limit_micros,limit_tokens,revision
        FROM budget_limits WHERE project_id=$1 AND (task_id IS NULL OR task_id IN (SELECT id FROM visible)) ORDER BY id"),
    ("spend_ledger", "SELECT s.id,s.project_id,s.task_id,s.run_id,s.cost_micros,s.tokens_in,s.tokens_out
        FROM spend_ledger s JOIN visible t ON t.id=s.task_id WHERE s.project_id=$1
        AND (s.run_id IS NULL OR EXISTS (SELECT FROM runs WHERE id=s.run_id AND task_id=s.task_id)) ORDER BY s.id"),
    ("knowledge_documents", "SELECT id,project_id,scope,role_key,status,origin,title,summary,body,version,
        revision,created_by,approved_by,approved_at,created_at FROM knowledge_documents WHERE project_id=$1 ORDER BY id"),
    // Imported logs may name only the historical run. Resolve its task inside
    // this export, without creating a live run or exposing a deleted task.
    ("artifact_refs", "SELECT a.id AS artifact_id,a.project_id,coalesce(a.task_id,t.id) AS task_id,
        a.run_id,r.atrium_id AS legacy_run_id,a.created_at,
        CASE WHEN a.mime IN ('image/png','image/jpeg','image/webp','video/mp4','video/webm') THEN a.mime
             ELSE 'other' END AS declared_media_type
        FROM visible_artifacts a
        LEFT JOIN legacy_import_history h ON a.source='legacy_import' AND h.atrium_id=a.id AND h.record ? 'run_id'
        LEFT JOIN legacy_id_map m ON m.atrium_id=h.atrium_id AND m.entity_kind='artifact' AND m.source_system='agentatrium'
        LEFT JOIN legacy_import_history r ON r.atrium_id::text=h.record->>'run_id' AND r.project_id=$1
        LEFT JOIN legacy_id_map rm ON rm.atrium_id=r.atrium_id AND rm.entity_kind='run' AND rm.plan_sha256=m.plan_sha256
        LEFT JOIN visible t ON t.id::text=r.record->>'task_id'
        WHERE h.atrium_id IS NULL OR (h.project_id=$1 AND h.record->>'sha256'=a.sha256
            AND h.record->>'task_id' IS NOT DISTINCT FROM a.task_id::text
            AND a.run_id IS NULL AND rm.atrium_id IS NOT NULL AND t.id IS NOT NULL
            AND (a.task_id IS NULL OR a.task_id=t.id))
        ORDER BY a.id"),
    ("visual_captures", "SELECT id,project_id,task_id,run_id,round_id,kind,source,media_artifact_id,
        media_width,media_height,duration_ms,summary,submitted_at FROM captures ORDER BY id"),
    ("visual_rounds", "SELECT r.id,r.project_id,r.task_id,r.run_id,r.capture_id,r.kind,r.round_number,r.summary,r.submitted_at
        FROM rounds r ORDER BY r.id"),
    ("visual_annotations", "SELECT a.id,a.capture_id,a.round_id,a.ordinal,a.shape_type,a.time_at_ms,
        a.time_start_ms,a.time_end_ms,a.geometry,a.note,a.created_at FROM visual_annotations a
        JOIN rounds r ON r.id=a.round_id AND r.capture_id=a.capture_id ORDER BY a.capture_id,a.ordinal"),
    ("visual_round_artifacts", "SELECT l.round_id,l.ordinal,l.kind,l.artifact_id FROM visual_round_artifacts l
        JOIN rounds r ON r.id=l.round_id JOIN visible_artifacts a ON a.id=l.artifact_id
        ORDER BY l.round_id,l.ordinal"),
];

// Keep visual refs local even when importing older rows without composite FKs.
pub(super) const VISIBLE: &str = "
    WITH visible AS NOT MATERIALIZED (SELECT * FROM tasks WHERE project_id=$1 AND deleted_at IS NULL),
    visible_artifacts AS NOT MATERIALIZED (
        SELECT a.* FROM artifacts a WHERE a.project_id=$1 AND a.deleted_at IS NULL AND a.purged_at IS NULL
        AND (a.retention_until IS NULL OR a.retention_until>$2)
        AND (a.task_id IS NULL OR a.task_id IN (SELECT id FROM visible))
        AND (a.run_id IS NULL OR EXISTS (SELECT FROM runs r JOIN visible t ON t.id=r.task_id
            WHERE r.id=a.run_id AND (a.task_id IS NULL OR a.task_id=t.id)))
        AND a.source<>'visual' AND NOT EXISTS (SELECT FROM visual_derived_artifacts d WHERE d.artifact_id=a.id)),
    captures AS (SELECT c.* FROM visual_captures c JOIN visible_artifacts a ON a.id=c.media_artifact_id
        JOIN visual_rounds original ON original.id=c.round_id AND original.capture_id=c.id
        AND original.project_id=c.project_id AND original.task_id IS NOT DISTINCT FROM c.task_id
        AND original.run_id IS NOT DISTINCT FROM c.run_id
        WHERE c.project_id=$1
        AND (c.task_id IS NULL OR c.task_id IN (SELECT id FROM visible))
        AND (c.run_id IS NULL OR EXISTS (SELECT FROM runs WHERE id=c.run_id AND task_id=c.task_id))),
    rounds AS (SELECT r.* FROM visual_rounds r JOIN captures c ON c.id=r.capture_id
        WHERE r.project_id=$1 AND (r.task_id IS NULL OR r.task_id IN (SELECT id FROM visible))
        AND (r.run_id IS NULL OR EXISTS (SELECT FROM runs WHERE id=r.run_id AND task_id=r.task_id))) ";

// Drop the entire field when the shared scanner changes it. This also covers
// multiline secrets where only the first line contains a recognizable label.
fn scrub(row: &mut Value) -> ApiResult<()> {
    if let Some(geometry) = row.get_mut("geometry") {
        let shape: AnnotationShape = serde_json::from_value(geometry.take())
            .map_err(|_| crate::api::http::conflict_error("Invalid annotation geometry."))?;
        *geometry = serde_json::to_value(shape).map_err(|_| ApiError::internal_error())?;
    }
    let fields = row.as_object_mut().ok_or_else(ApiError::internal_error)?;
    // Preserve the exact v1 shape for references without an archived run.
    if fields.get("legacy_run_id") == Some(&Value::Null) {
        fields.remove("legacy_run_id");
    }
    for value in fields.values_mut() {
        let Value::String(text) = value else { continue };
        if text.len() == 36 && Uuid::parse_str(text).is_ok() {
            continue;
        }
        let lower = text.to_ascii_lowercase();
        if [
            "password",
            "passwd",
            "secret",
            "token",
            "authorization",
            "bearer ",
            "cookie",
            "api_key",
            "apikey",
            "api-key",
            "api key",
            "sessionid",
            "credential",
            "passphrase",
            "atr_",
            "rl_pat_",
            "rl_agt_",
            "rl_inv_",
            "rl_rst_",
            "pwd",
            "auth=",
            "sig=",
            "signature=",
            "key=",
            "basic ",
            "private_key",
            "private key",
            "-----begin",
            "smtp",
            "$argon",
            "$2a$",
            "$2b$",
            "$2y$",
            "://",
            "?",
            "ghp_",
            "gho_",
            "ghu_",
            "ghs_",
            "ghr_",
            "github_pat_",
            "akia",
            "eyj",
            "xoxb-",
            "/home/",
            "/mnt/",
            "/root/",
            "/users/",
            "/etc/",
            "/tmp/",
            "\\\\",
            ":\\",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
            || lower
                .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_'))
                .any(|part| {
                    part.starts_with("sk-")
                        || part.starts_with("sk_")
                        || (part.starts_with("asia") && part.len() == 20)
                })
            || text
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|part| part.len() >= 32)
            || redact_text(text) != *text
        {
            *text = REDACTED.into();
        }
    }
    Ok(())
}

pub(super) async fn snapshot(
    conn: &mut PgConnection,
    project: Uuid,
    now: time::OffsetDateTime,
) -> ApiResult<ProjectExport> {
    // row_to_json renders timestamptz in the current connection's time zone.
    sqlx::query("SET LOCAL TIME ZONE 'UTC'")
        .execute(&mut *conn)
        .await
        .map_err(database)?;
    let mut export = ProjectExport {
        manifest: ExportManifest {
            project_id: project, project_name: String::new(), schema_version: 1,
            atrium_version: env!("CARGO_PKG_VERSION").into(),
            generated_at: crate::api::http::timestamp_from_datetime(now)?.to_string(),
            counts: BTreeMap::new(), files: vec![], artifacts: vec![],
            exclusions: vec![
                "Only listed projections included; credentials, audit, settings, event payloads, logs, URLs, citations and style omitted. Suspect text fields redacted.".into(),
                "Only listed artifacts have verified bytes. Derived previews, traces, video, text, documents, active content, unsupported images and unlinked uploads are excluded. Review visible pixels before sharing.".into(),
            ],
        },
        files: BTreeMap::new(),
    };
    let mut remaining = MAX_BYTES;
    let mut records = MAX_RECORDS;
    for &(entity, projection) in TABLES {
        let sql = format!("{VISIBLE} SELECT CASE WHEN octet_length(line)<={MAX_LINE} THEN line END
            FROM (SELECT row_to_json(item)::text AS line FROM ({projection}) item LIMIT 100001) lines");
        let mut rows = sqlx::query_scalar::<_, Option<String>>(sqlx::AssertSqlSafe(sql))
            .bind(project)
            .bind(now)
            .fetch(&mut *conn);
        let mut file = String::new();
        let mut count = 0;
        while let Some(row) = rows.next().await {
            let line = row.map_err(database)?.ok_or_else(limit)?;
            records = records.checked_sub(1).ok_or_else(limit)?;
            let mut value: Value =
                serde_json::from_str(&line).map_err(|_| ApiError::internal_error())?;
            scrub(&mut value)?;
            if entity == "projects" {
                export.manifest.project_name = value["name"]
                    .as_str()
                    .ok_or_else(ApiError::internal_error)?
                    .into();
            }
            let output = value.to_string();
            if output.len() > MAX_LINE {
                return Err(limit());
            }
            remaining = remaining
                .checked_sub(line.len().max(output.len()) + 1)
                .ok_or_else(limit)?;
            file.push_str(&output);
            file.push('\n');
            count += 1;
        }
        if entity == "projects" && count != 1 {
            return Err(ApiError::not_found());
        }
        let path = format!("{entity}.jsonl");
        export.manifest.counts.insert(entity.into(), count);
        export.manifest.files.push(ExportFile {
            path: path.clone(),
            sha256: content_sha256(file.as_bytes()),
            size_bytes: file.len() as u64,
        });
        export.files.insert(path, file);
    }
    Ok(export)
}
