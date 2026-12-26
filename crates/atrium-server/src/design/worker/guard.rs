//! Validate the same locked command, job and study before a render lease,
//! after a worker result and during lease recovery. A preview rebuild owns
//! its own state; it must never move a study back to brief approval.

use super::{CommandLeaseRow, Failure, fail_job_in_tx};
use crate::design::model::{RenderJobRecord, StudyRecord};
use crate::design::service::checked_render_plan;
use crate::preview::rebuild::{
    PreviewRebuildRecord, lock_preview_rebuild_for_design_job, record_rebuild_failure_in_tx,
};
use crate::queue::{CommandStatus, QueueError};
use atrium_contracts::preview::PreviewRebuildState;
use atrium_contracts::worker::DesignRenderCommandPayload;
use atrium_core::design::{DesignRenderJobState, DesignStudyState};
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;

pub(super) enum Target {
    Manual,
    Rebuild(Box<PreviewRebuildRecord>),
    /// The job is settled. The caller still owns the command and its receipt.
    Rejected(CommandStatus),
}

pub(in crate::design) async fn manual_current(
    tx: &mut Transaction<'_, Postgres>,
    job: &RenderJobRecord,
    study: &StudyRecord,
) -> Result<bool, QueueError> {
    if job.auto_generated
        || job.project_id != study.project_id
        || job.study_id != study.id
        || job.task_id != study.task_id
        || study.state != DesignStudyState::Rendering
        || study.active_round_id != Some(job.round_id)
        || study.brief_approved_at.is_none()
        || study.brief_approved_by.is_none()
        || job.revision_after_failures().and_then(|n| n.checked_add(1)) != Some(study.revision)
    {
        return Ok(false);
    }
    let matches: Option<bool> = sqlx::query_scalar(
        "SELECT state IN ('render_requested','rendering') AND brief_snapshot IS NOT DISTINCT FROM $3
         FROM design_rounds WHERE id=$1 AND study_id=$2 FOR UPDATE",
    )
    .bind(job.round_id)
    .bind(study.id)
    .bind(study.brief.as_deref())
    .fetch_optional(tx.as_mut())
    .await?;
    Ok(matches == Some(true))
}

async fn rebuild_current(
    tx: &mut Transaction<'_, Postgres>,
    job: &RenderJobRecord,
    study: &StudyRecord,
    rebuild: &PreviewRebuildRecord,
) -> Result<bool, QueueError> {
    if job.auto_generated
        || job.project_id != study.project_id
        || job.study_id != study.id
        || job.task_id != study.task_id
        || job.study_revision != study.revision
        || study.active_round_id != Some(job.round_id)
        || !matches!(
            study.state,
            DesignStudyState::VariantsReady | DesignStudyState::Approved
        )
        || rebuild.project_id != job.project_id
        || rebuild.study_id != job.study_id
        || rebuild.round_id != Some(job.round_id)
        || rebuild.command_id != job.command_id
        || !matches!(
            rebuild.state,
            PreviewRebuildState::Queued | PreviewRebuildState::Running
        )
    {
        return Ok(false);
    }
    let eligible: Option<bool> = sqlx::query_scalar(
        "SELECT v.state IN ('ready','approved') AND j.variants->0->>'id'=v.variant_key
         FROM design_variants v JOIN design_render_jobs j
           ON j.round_id=v.round_id AND j.study_id=v.study_id
         WHERE v.id=$1 AND j.id=$2 FOR UPDATE OF v",
    )
    .bind(rebuild.variant_id)
    .bind(job.id)
    .fetch_optional(tx.as_mut())
    .await?;
    Ok(eligible == Some(true))
}

fn matches_command(
    row: &CommandLeaseRow,
    text: &str,
    job: &RenderJobRecord,
    rebuild: Option<&PreviewRebuildRecord>,
) -> bool {
    let Some(plan) = checked_render_plan(job) else {
        return false;
    };
    let expected_key = if let Some(rebuild) = rebuild {
        if rebuild.source_ref != job.source_ref
            || rebuild.source_commit != job.source_commit
            || rebuild.adapter != job.adapter
            || plan.variants.len() != 1
        {
            return false;
        }
        format!("preview.rebuild:{}:attempt:{}", rebuild.id, rebuild.attempt)
    } else {
        let next = job
            .infrastructure_attempts
            .saturating_add(job.task_attempts)
            .saturating_add(1);
        format!("design.render:{}:attempt:{next}", job.id)
    };
    row.project_id == job.project_id
        && row.task_id == job.task_id
        && row.idempotency_key == expected_key
        && text.len() <= crate::queue::model::MAX_PAYLOAD_BYTES
        && serde_json::from_str::<DesignRenderCommandPayload>(text)
            .is_ok_and(|payload| &payload == plan)
}

pub(super) async fn validate(
    tx: &mut Transaction<'_, Postgres>,
    row: &CommandLeaseRow,
    text: &str,
    job: &RenderJobRecord,
    study: &StudyRecord,
    now: OffsetDateTime,
) -> Result<Target, QueueError> {
    if job.command_id != Some(row.id)
        || !matches!(
            job.state,
            DesignRenderJobState::Queued | DesignRenderJobState::Running
        )
    {
        return Ok(Target::Rejected(CommandStatus::Cancelled));
    }
    let rebuild = lock_preview_rebuild_for_design_job(tx, job.id).await?;
    let current = if let Some(rebuild) = &rebuild {
        rebuild_current(tx, job, study, rebuild).await?
    } else {
        manual_current(tx, job, study).await?
    };
    let valid = current
        && (row.status == "queued") == (job.state == DesignRenderJobState::Queued)
        && matches_command(row, text, job, rebuild.as_ref());
    if valid && crate::design::generation::capture_available(tx, study, now).await? {
        return Ok(rebuild.map_or(Target::Manual, |job| Target::Rebuild(Box::new(job))));
    }
    let (code, message, status, failure) = if valid {
        (
            "capture_unavailable",
            "The source screenshot is no longer available. Start a new study with an available capture or text only.",
            CommandStatus::Failed,
            Failure::InvalidPlan,
        )
    } else if current {
        (
            "config_invalid",
            "The saved render plan or command is invalid. Request a new render.",
            CommandStatus::Failed,
            Failure::InvalidPlan,
        )
    } else {
        (
            "cancelled",
            "The study or round has changed since this render was requested.",
            CommandStatus::Cancelled,
            Failure::Superseded,
        )
    };
    if let Some(rebuild) = rebuild {
        record_rebuild_failure_in_tx(
            tx,
            job,
            &rebuild,
            code,
            Some("configuration"),
            false,
            message,
            !current,
            None,
            now,
        )
        .await?;
    } else {
        fail_job_in_tx(
            tx,
            job,
            study,
            code,
            Some("configuration"),
            false,
            message,
            failure,
            None,
            now,
        )
        .await?;
    }
    Ok(Target::Rejected(status))
}
