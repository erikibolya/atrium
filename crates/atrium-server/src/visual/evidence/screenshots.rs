//! Resolve the original screenshots for Design. Only text and an opaque
//! media reference leave Capture. Traces are required files, never prompt text.

use super::{ALLOWED_IMAGE_MIMES, Checked, Read, SourceRound, repo, unavailable};
use crate::artifacts::ArtifactRecord;
use atrium_contracts::capture::{Annotation, CaptureKind, RoundArtifactKind, VisualRound};
use atrium_contracts::ids::ArtifactId;
use sqlx::PgConnection;
use uuid::Uuid;

pub(crate) struct Screenshot {
    pub artifact_id: ArtifactId,
    pub mime: String,
    pub summary: Option<String>,
    pub notes: Vec<String>,
}

struct Target {
    capture: Uuid,
    original: Uuid,
    copy: Option<Uuid>,
}

/// A task created from Capture has one fixed source. Both immutable records
/// must agree with the live link. Only a task with no record of such a
/// selection may use direct uploads, even after an incomplete restore.
async fn created_source(
    conn: &mut PgConnection,
    read: Read,
    project: Uuid,
    study: Uuid,
    task: Uuid,
) -> Checked<Option<Target>> {
    let links: Vec<(Uuid, Uuid, Option<Uuid>)> = sqlx::query_as(read.sql(
        "SELECT capture_id,round_id,created_by_account_id FROM visual_task_links
         WHERE task_id=$1 AND project_id=$2 AND kind='created_task' LIMIT 2",
        "FOR SHARE NOWAIT",
    ))
    .bind(task)
    .bind(project)
    .fetch_all(&mut *conn)
    .await?;
    let recorded: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE task_id=$1 AND project_id=$2 AND actor_type='user'
         AND type='visual.task_linked' AND payload->>'kind'='created_task'",
    )
    .bind(task)
    .bind(project)
    .fetch_one(&mut *conn)
    .await?;
    let audits: Vec<(Option<Uuid>, serde_json::Value)> = sqlx::query_as(
        "SELECT actor_account_id,metadata FROM audit_events WHERE target_id=$1 AND project_id=$2
         AND action='visual.task_created_from_capture' AND outcome='success'
         AND target_type='task' AND actor_type='user' LIMIT 2",
    )
    .bind(task)
    .bind(project)
    .fetch_all(&mut *conn)
    .await?;
    let ([(capture, copy, Some(author))], 1, [(Some(actor), audit)]) =
        (links.as_slice(), recorded, audits.as_slice())
    else {
        return if links.is_empty() && recorded == 0 && audits.is_empty() {
            Ok(None)
        } else {
            Err(unavailable())
        };
    };
    if actor != author
        || audit["capture_id"] != capture.to_string()
        || audit["round_id"] != copy.to_string()
        || audit["task_id"] != task.to_string()
        || audit["kind"] != "design_study"
        || audit["study_id"] != study.to_string()
    {
        return Err(unavailable());
    }
    let original = sqlx::query_scalar(read.sql(
        "SELECT round_id FROM visual_captures WHERE id=$1 AND project_id=$2",
        "FOR SHARE NOWAIT",
    ))
    .bind(capture)
    .bind(project)
    .fetch_optional(conn)
    .await?
    .ok_or_else(unavailable)?;
    Ok(Some(Target {
        capture: *capture,
        original,
        copy: Some(*copy),
    }))
}

async fn task_sources(
    conn: &mut PgConnection,
    read: Read,
    project: Uuid,
    study: Uuid,
    task: Uuid,
) -> Checked<Vec<Target>> {
    sqlx::query(read.sql(
        "SELECT id FROM tasks WHERE id=$1 AND project_id=$2 AND deleted_at IS NULL",
        "FOR SHARE NOWAIT",
    ))
    .bind(task)
    .bind(project)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(unavailable)?;
    if let Some(target) = created_source(conn, read, project, study, task).await? {
        return Ok(vec![target]);
    }

    // Older task studies can use direct uploads. Select by the immutable
    // submission, before testing availability: an expired or missing image
    // must not silently promote the seventeenth screenshot into the plan.
    let rows: Vec<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT c.id,c.round_id FROM events e
         LEFT JOIN visual_captures c ON e.resource_id=c.id::text AND c.project_id=e.project_id
           AND c.task_id=e.task_id AND c.kind='screenshot' AND c.created_by_id=e.actor_id
           AND e.payload->>'round_id'=c.round_id::text AND e.payload->>'capture_id'=c.id::text
         WHERE e.project_id=$1 AND e.task_id=$2 AND e.type='capture.created'
           AND e.actor_type='user' AND e.resource_kind='capture' AND e.payload->>'kind'='screenshot'
         ORDER BY e.occurred_at DESC,e.resource_id DESC LIMIT 16",
    )
    .bind(project)
    .bind(task)
    .fetch_all(&mut *conn)
    .await?;
    let current: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT id,round_id FROM visual_captures WHERE project_id=$1 AND task_id=$2
         AND kind='screenshot' ORDER BY created_at DESC,id DESC LIMIT 16",
    )
    .bind(project)
    .bind(task)
    .fetch_all(conn)
    .await?;
    if !rows
        .into_iter()
        .eq(current.iter().map(|&(id, round)| (Some(id), Some(round))))
    {
        return Err(unavailable());
    }
    Ok(current
        .into_iter()
        .map(|(capture, original)| Target {
            capture,
            original,
            copy: None,
        })
        .collect())
}

/// Notes belong to the selected round as a whole. Emit them once even if
/// the proof contains screenshots of multiple viewports. Its other files
/// still have to be present, including the original that anchors the chain.
fn proof_screenshots(
    proof: VisualRound,
    annotations: Vec<Annotation>,
    files: &[ArtifactRecord],
) -> Checked<Vec<Screenshot>> {
    let mut summary = proof.summary;
    let mut notes = annotations.into_iter().filter_map(|row| row.note).collect();
    proof
        .artifacts
        .into_iter()
        .filter(|item| item.kind == RoundArtifactKind::Screenshot)
        .map(|item| {
            let file = files
                .iter()
                .find(|f| {
                    f.id == item.artifact_id.as_uuid()
                        && ALLOWED_IMAGE_MIMES.contains(&f.mime.as_str())
                })
                .ok_or_else(unavailable)?;
            Ok(Screenshot {
                artifact_id: item.artifact_id,
                mime: file.mime.clone(),
                summary: summary.take(),
                notes: std::mem::take(&mut notes),
            })
        })
        .collect()
}

pub(crate) async fn screenshots(
    conn: &mut PgConnection,
    read: Read,
    project: Uuid,
    study: Uuid,
    task: Option<Uuid>,
    selected: Option<(Uuid, Uuid)>,
) -> Checked<(Vec<Screenshot>, Vec<ArtifactRecord>)> {
    let targets = match (task, selected) {
        (Some(task), None) => task_sources(conn, read, project, study, task).await?,
        (None, Some((capture, original))) => vec![Target {
            capture,
            original,
            copy: None,
        }],
        (None, None) => Vec::new(),
        (Some(_), Some(_)) => return Err(unavailable()),
    };
    let mut items = Vec::with_capacity(targets.len());
    let mut files = Vec::new();
    for target in targets {
        let row = repo::load_capture_row(conn, target.capture)
            .await?
            .filter(|row| {
                row.project_id == project
                    && row.round_id == target.original
                    && (target.copy.is_some() || row.kind == CaptureKind::Screenshot)
            })
            .ok_or_else(unavailable)?;
        let mut original = Box::pin(SourceRound::original(conn, read, &row)).await?;
        if target.copy == Some(target.original) {
            return Err(unavailable());
        }
        // `original` already checked the capture's own human upload. A
        // screenshot submitted as a revision is also an original upload.
        let proof = if let Some(task) = task {
            let round = target.copy.unwrap_or(target.original);
            Box::pin(original.selection(conn, task, round)).await?.proof
        } else {
            None
        };
        if row.kind == CaptureKind::Screenshot
            && let Some((round, notes)) = proof
        {
            items.extend(proof_screenshots(round, notes, &original.files)?);
            files.extend(original.files);
            continue;
        }
        files.extend(original.files);
        // A linked video or trace is still required evidence. Never add its
        // content to Designer or choose a more recent screenshot instead.
        if row.kind != CaptureKind::Screenshot {
            continue;
        }
        let upload = original.original_upload.ok_or_else(unavailable)?;
        items.push(Screenshot {
            artifact_id: upload.media.artifact_id,
            mime: upload.media.mime,
            summary: upload.summary,
            notes: upload
                .annotations
                .into_iter()
                .filter_map(|row| row.note)
                .collect(),
        });
    }
    Ok((items, files))
}
