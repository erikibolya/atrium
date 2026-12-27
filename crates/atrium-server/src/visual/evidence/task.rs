//! Task inputs are the human submissions, including a proof only when a
//! human selected it as the source of a new intake. Worker output on its
//! own must neither authorize a run nor change the inputs of a running job.

use super::{Checked, Read, SourceRound, repo, unavailable, upload_fingerprint};
use crate::artifacts::{ArtifactRecord, ArtifactStore, VerifiedFiles, sha256_hex};
use crate::queue::QueueError;
use crate::visual_proof::service::{annotations_to_evidence, capture_kind_label};
use atrium_contracts::capture::TraceDocument;
use atrium_contracts::validation::Validate;
use atrium_core::redaction::RedactionConfig;
use atrium_core::visual_evidence::{
    VisualEvidenceCapture, VisualEvidenceLimits, select_trace_excerpts,
};
use sqlx::{PgConnection, Row};
use std::collections::{BTreeMap, BTreeSet};
use time::OffsetDateTime;
use uuid::Uuid;

pub(crate) struct Inputs {
    pub hash: String,
    pub files: VerifiedFiles,
    pub captures: Vec<VisualEvidenceCapture>,
}

fn read_files(
    store: &ArtifactStore,
    records: &BTreeMap<Uuid, ArtifactRecord>,
    mut items: Vec<(Uuid, VisualEvidenceCapture)>,
    limits: &VisualEvidenceLimits,
) -> Checked<(VerifiedFiles, Vec<VisualEvidenceCapture>)> {
    let redaction = RedactionConfig::default();
    let mut files = VerifiedFiles::new(store);
    for file in records.values() {
        if file.kind.as_deref() == Some("capture_trace") {
            if file.size_bytes > crate::visual::visual_config().caps.max_trace_bytes {
                return Err(unavailable());
            }
            let bytes = store
                .read_blob_verified(&file.storage_key, &file.sha256, Some(file.size_bytes))
                .map_err(|_| unavailable())?;
            let document: TraceDocument =
                serde_json::from_slice(&bytes).map_err(|_| unavailable())?;
            document.validate().map_err(|_| unavailable())?;
            let value = serde_json::to_value(document).map_err(|_| unavailable())?;
            for (_, capture) in items.iter_mut().filter(|(id, _)| *id == file.id) {
                capture.trace_entries = select_trace_excerpts(&value, limits, &redaction).entries;
            }
        } else {
            store
                .verify_blob(&file.storage_key, &file.sha256, Some(file.size_bytes))
                .map_err(|_| unavailable())?;
        }
        files.include(file);
    }
    Ok((
        files,
        items.into_iter().map(|(_, capture)| capture).collect(),
    ))
}

pub(crate) async fn required(conn: &mut PgConnection, task: Uuid) -> Checked<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS(SELECT FROM task_capture_inputs WHERE task_id=$1)")
            .bind(task)
            .fetch_one(conn)
            .await?,
    )
}

/// Verify both directions. Starting from the remaining rows alone would
/// silently authorize a task after its last round and link disappeared.
async fn rounds(
    conn: &mut PgConnection,
    project: Uuid,
    task: Uuid,
) -> Checked<Vec<repo::RoundRow>> {
    let rows = sqlx::query(
        "WITH submitted AS (
             SELECT * FROM visual_rounds WHERE task_id=$1 AND kind IN ('intake','revision')
         ), recorded AS (
             SELECT * FROM events WHERE task_id=$1 AND type='round.created' AND actor_type='user'
                AND payload->>'kind' IN ('intake','revision')
         )
         SELECT r.*, (r.project_id=$2 AND e.project_id=$2 AND r.created_by_kind='user'
             AND e.actor_id=r.created_by_id AND e.resource_kind='round'
             AND e.run_id IS NOT DISTINCT FROM r.run_id
             AND e.payload @> jsonb_build_object('task_id',r.task_id,'capture_id',r.capture_id,
                 'round_id',r.id,'kind',r.kind,'round_number',r.round_number,'run_id',r.run_id)
             ) IS TRUE AS matches
         FROM submitted r FULL JOIN recorded e ON e.resource_id=r.id::text
         ORDER BY r.round_number, r.id",
    )
    .bind(task)
    .bind(project)
    .fetch_all(conn)
    .await?;
    let mut ids = BTreeSet::new();
    rows.iter()
        .map(|row| {
            if !row.try_get::<bool, _>("matches")? || !ids.insert(row.try_get::<Uuid, _>("id")?) {
                return Err(unavailable());
            }
            repo::map_round_row(row).map_err(|_| unavailable())
        })
        .collect()
}

/// Walk every input even when prompt caps omit some of them. The digest
/// covers the full set and the precise order, independently of prompt limits.
pub(crate) async fn inspect(
    conn: &mut PgConnection,
    store: Option<&ArtifactStore>,
    project: Uuid,
    task: Uuid,
    read: Read,
    now: OffsetDateTime,
    limits: &VisualEvidenceLimits,
) -> Checked<Option<Inputs>> {
    let targets = rounds(conn, project, task).await?;
    if targets.is_empty() {
        return Ok(None);
    }
    let store = store.ok_or_else(unavailable)?;
    let mut snapshots = Vec::new();
    let mut files = BTreeMap::new();
    let mut items: Vec<(Uuid, VisualEvidenceCapture)> = Vec::new();
    let mut seen = BTreeSet::new();
    for target in targets {
        let row = repo::load_capture_row(conn, target.capture_id)
            .await?
            .filter(|c| c.project_id == project)
            .ok_or_else(unavailable)?;
        let mut original = Box::pin(SourceRound::original(conn, read, &row)).await?;
        let selection = Box::pin(original.selection(conn, task, target.id)).await?;
        let capture = original.original_upload.take().ok_or_else(unavailable)?;
        let digest = upload_fingerprint(&capture, &original.round)?;
        let bytes = serde_json::to_vec(&(
            target.id,
            target.round_number,
            target.kind,
            &target.summary,
            &target.created_by_id,
            digest,
            selection.source,
            &selection.proof,
        ))
        .map_err(|_| unavailable())?;
        snapshots.push(sha256_hex(&bytes));
        for file in original.files {
            if file.is_retention_expired(now) {
                return Err(unavailable());
            }
            files.insert(file.id, file);
        }
        if items.len() >= limits.max_captures || !seen.insert((row.id, selection.source)) {
            continue;
        }
        let mut notes = capture.annotations;
        let mut summary = target.summary.or(row.summary);
        if let Some((proof, details)) = selection.proof {
            notes.extend(details);
            if let Some(text) = proof.summary {
                summary = Some(format!(
                    "{}\nSelected proof: {text}",
                    summary.unwrap_or_default()
                ));
            }
        }
        items.push((
            row.trace_artifact_id.unwrap_or(Uuid::nil()),
            VisualEvidenceCapture {
                capture_id: row.id.to_string(),
                round_id: Some(target.id.to_string()),
                kind: capture_kind_label(row.kind).to_owned(),
                url: row.url,
                page_title: row.page_title,
                summary,
                viewport: None,
                media_width: Some(row.media_width),
                media_height: Some(row.media_height),
                media_duration_ms: row.duration_ms,
                annotations: annotations_to_evidence(&notes).map_err(|_| unavailable())?,
                trace_entries: Vec::new(),
            },
        ));
    }
    let store = store.clone();
    let limits = limits.clone();
    let (files, captures) =
        tokio::task::spawn_blocking(move || read_files(&store, &files, items, &limits))
            .await
            .map_err(|_| QueueError::Internal("capture inputs"))??;
    let hash = sha256_hex(snapshots.concat().as_bytes());
    Ok(Some(Inputs {
        hash,
        files,
        captures,
    }))
}
