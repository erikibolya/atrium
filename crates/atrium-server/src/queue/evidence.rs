//! One admission and publication gate, with independent provenance for
//! approved Design variants and human Capture submissions. A task may have
//! both. A restore only removes the hold belonging to the restored source.

use super::rows::{RUN_COLUMNS, map_run_row};
use super::{
    NewEvent, QueueActor, QueueError, RunRecord, TaskRecord, append_event_in_tx, record_audit_in_tx,
};
use crate::artifacts::{ArtifactStore, VerifiedFiles};
use crate::design::handoff;
use crate::visual::evidence::{self as capture, Inputs, Read};
use atrium_core::prompt::VisualContext;
use atrium_core::redaction::RedactionConfig;
use atrium_core::visual_evidence::{VisualEvidenceLimits, to_prompt_visual_context};
use serde_json::json;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

const CHANGED: &str =
    "Capture inputs changed. Verify and review the implementation against the current submission.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Current,
    Restored,
    Missing,
    Changed,
}

pub(crate) struct Evidence {
    design: handoff::Evidence,
    capture: Option<Inputs>,
    state: State,
}

/// Locks protect rows during a decision. Physical files can still disappear
/// and retention can expire while an audit, prompt or ledger write waits.
#[derive(Default)]
pub(crate) struct Guard {
    design: Option<VerifiedFiles>,
    capture: Option<VerifiedFiles>,
}

/// Both sources can disappear during one receipt. Restore each independently.
#[derive(Clone, Copy)]
pub(super) struct Unavailable {
    design: bool,
    capture: bool,
}

impl Unavailable {
    pub(super) fn include(&mut self, other: Self) {
        self.design |= other.design;
        self.capture |= other.capture;
    }

    pub(super) fn reason(self) -> Option<&'static str> {
        if self.capture {
            Some(capture::UNAVAILABLE)
        } else {
            self.design.then_some(handoff::UNAVAILABLE)
        }
    }

    fn check(self) -> Result<(), QueueError> {
        self.reason()
            .map_or(Ok(()), |reason| Err(QueueError::Conflict(reason)))
    }

    pub(super) async fn suspend(
        self,
        tx: &mut Transaction<'_, Postgres>,
        task: &TaskRecord,
        now: OffsetDateTime,
    ) -> Result<&'static str, QueueError> {
        if self.design {
            handoff::hold(tx, task, now).await?;
        }
        if self.capture {
            set_hold(tx, task, true, now).await?;
        }
        self.reason()
            .ok_or(QueueError::Internal("missing evidence reason"))
    }
}

impl Guard {
    pub(crate) fn design(files: VerifiedFiles) -> Self {
        Self {
            design: Some(files),
            capture: None,
        }
    }

    /// Validate every funded admission in the same commit, including those
    /// processed early in a multi-command sweep. Read the clock after all IO.
    pub(crate) async fn all_available(
        guards: &[Self],
        current: impl FnOnce() -> OffsetDateTime,
    ) -> Result<bool, QueueError> {
        let mut deadline: Option<OffsetDateTime> = None;
        for guard in guards {
            if !guard.available().await? {
                return Ok(false);
            }
            if let Some(end) = guard.expires_at() {
                deadline = Some(deadline.map_or(end, |date| date.min(end)));
            }
        }
        Ok(deadline.is_none_or(|end| end > current()))
    }

    pub(crate) async fn available(&self) -> Result<bool, QueueError> {
        Ok(self.missing_files().await?.reason().is_none())
    }

    pub(crate) fn expires_at(&self) -> Option<OffsetDateTime> {
        [self.design.as_ref(), self.capture.as_ref()]
            .into_iter()
            .flatten()
            .filter_map(|files| files.expires_at)
            .min()
    }

    pub(super) async fn missing_files(&self) -> Result<Unavailable, QueueError> {
        async fn missing(files: Option<&VerifiedFiles>) -> Result<bool, QueueError> {
            match files {
                Some(files) => Ok(!files.available().await?),
                None => Ok(false),
            }
        }
        Ok(Unavailable {
            design: missing(self.design.as_ref()).await?,
            capture: missing(self.capture.as_ref()).await?,
        })
    }

    pub(super) fn expired(&self, now: OffsetDateTime) -> Unavailable {
        Unavailable {
            design: self.design.as_ref().is_some_and(|files| files.expired(now)),
            capture: self
                .capture
                .as_ref()
                .is_some_and(|files| files.expired(now)),
        }
    }

    pub async fn verify_files(&self) -> Result<(), QueueError> {
        self.missing_files().await?.check()
    }

    pub fn ensure_current(&self, now: OffsetDateTime) -> Result<(), QueueError> {
        self.expired(now).check()
    }
}

impl Evidence {
    pub fn empty() -> Self {
        Self {
            design: handoff::Evidence::Eligible(None),
            capture: None,
            state: State::Current,
        }
    }

    pub fn reason(&self) -> Option<&'static str> {
        if self.state == State::Missing {
            return Some(capture::UNAVAILABLE);
        }
        self.design
            .reason()
            .or_else(|| (self.state == State::Changed).then_some(CHANGED))
    }

    pub fn restored(&self) -> bool {
        self.state == State::Restored || self.design.restored()
    }

    pub fn guard(&self) -> Option<Guard> {
        let design = match &self.design {
            handoff::Evidence::Changed(files) => Some(files.clone()),
            _ => self.design().map(|verified| verified.files.clone()),
        };
        let capture = self.capture.as_ref().map(|inputs| inputs.files.clone());
        (capture.is_some() || design.is_some()).then_some(Guard { design, capture })
    }

    pub fn expires_at(&self) -> Option<OffsetDateTime> {
        self.guard().and_then(|guard| guard.expires_at())
    }

    pub async fn verify_files(&self) -> Result<(), QueueError> {
        if let Some(guard) = self.guard() {
            guard.verify_files().await?;
        }
        Ok(())
    }

    pub fn ensure_current(&self, now: OffsetDateTime) -> Result<(), QueueError> {
        if let Some(guard) = self.guard() {
            guard.ensure_current(now)?;
        }
        Ok(())
    }

    pub fn design(&self) -> Option<&handoff::Verified> {
        match &self.design {
            handoff::Evidence::Eligible(verified) => verified.as_ref(),
            _ => None,
        }
    }

    pub fn capture_hash(&self) -> Option<&str> {
        self.capture.as_ref().map(|inputs| inputs.hash.as_str())
    }

    pub fn visual_context(&self) -> Vec<VisualContext> {
        self.capture.as_ref().map_or_else(Vec::new, |inputs| {
            to_prompt_visual_context(
                &inputs.captures,
                &VisualEvidenceLimits::default(),
                &RedactionConfig::default(),
            )
        })
    }

    pub async fn reconcile_review(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        task: &TaskRecord,
        run: Uuid,
        now: OffsetDateTime,
    ) -> Result<(), QueueError> {
        if let Some(reason @ (CHANGED | handoff::CHANGED)) = self.reason() {
            match handoff::invalidate_review(tx, task, run, reason, now).await {
                Err(QueueError::MergeStarted) => self.hold_merge_retry(tx, task, run, now).await?,
                result => result?,
            }
        }
        Ok(())
    }

    /// The caller has established that Git may already have advanced. A
    /// different or unknown fingerprint cannot justify a fresh builder, an
    /// approval, or replaying the merge. Release only the finished desk.
    pub(crate) async fn hold_merge_retry(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        task: &TaskRecord,
        run: Uuid,
        now: OffsetDateTime,
    ) -> Result<(), QueueError> {
        handoff::suspend(tx, task.id, now).await?;
        if matches!(self.reason(), Some(CHANGED | handoff::CHANGED)) {
            let _ = set_merge_hold(tx, task, run, true, now).await?;
        }
        Ok(())
    }
}

pub(super) async fn set_merge_hold(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    run: Uuid,
    held: bool,
    now: OffsetDateTime,
) -> Result<Option<RunRecord>, QueueError> {
    let update = format!(
        "UPDATE runs SET merge_evidence_held_at=$3, revision=revision+1, updated_at=$4 WHERE id=$1 AND task_id=$2
         AND status IN ('running','waiting_for_approval')
         AND (merge_evidence_held_at IS NULL)=($3::timestamptz IS NOT NULL)
         RETURNING {RUN_COLUMNS}",
    );
    let Some(row) = sqlx::query(sqlx::AssertSqlSafe(update))
        .bind(run)
        .bind(task.id)
        .bind(held.then_some(now))
        .bind(now)
        .fetch_optional(tx.as_mut())
        .await?
    else {
        return Ok(None);
    };
    let updated = map_run_row(&row)?;
    let (kind, next) = if held {
        (
            "merge.evidence_unverified",
            "Check the Git outcome and the inputs used by the approved run. The merge retry is on hold.",
        )
    } else {
        (
            "merge.evidence_verified",
            "The original inputs match the reviewed run. The same merge can resume.",
        )
    };
    let data = json!({"task_id":task.id, "run_id":run, "next_step":next});
    crate::runs::evidence::append_run_event_in_tx(
        tx,
        task.project_id,
        task.id,
        run,
        None,
        kind,
        data.clone(),
        QueueActor::System,
        now,
        Some(updated.revision),
    )
    .await?;
    record_audit_in_tx(
        tx,
        QueueActor::System,
        kind,
        Some(task.project_id),
        "run",
        run,
        data,
    )
    .await?;
    Ok(Some(updated))
}

/// User-initiated admissions must roll back together with their selection,
/// verification pin or idempotency key if the evidence disappears.
pub(crate) async fn require(
    tx: &mut Transaction<'_, Postgres>,
    store: &ArtifactStore,
    task: &TaskRecord,
    now: OffsetDateTime,
) -> Result<Guard, QueueError> {
    let evidence = check(tx, Some(store), task, None, now).await?;
    if let Some(reason) = evidence.reason() {
        return Err(QueueError::Conflict(reason));
    }
    Ok(evidence.guard().unwrap_or_default())
}

/// Resolve the precise reason so a failed submission or receipt never tells
/// the owner to rebuild a Design preview for a missing screenshot or trace.
pub(crate) async fn held(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
) -> Result<Option<&'static str>, QueueError> {
    if sqlx::query_scalar("SELECT EXISTS(SELECT FROM capture_evidence_holds WHERE task_id=$1)")
        .bind(task.id)
        .fetch_one(tx.as_mut())
        .await?
    {
        return Ok(Some(capture::UNAVAILABLE));
    }
    Ok(handoff::held(tx, task)
        .await?
        .then_some(handoff::UNAVAILABLE))
}

async fn set_hold(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    missing: bool,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
    let updated = if missing {
        handoff::suspend(tx, task.id, now).await?;
        sqlx::query("INSERT INTO capture_evidence_holds(task_id,observed_at) VALUES($1,$2) ON CONFLICT DO NOTHING")
            .bind(task.id).bind(now).execute(tx.as_mut()).await?
    } else {
        sqlx::query("DELETE FROM capture_evidence_holds WHERE task_id=$1")
            .bind(task.id)
            .execute(tx.as_mut())
            .await?
    };
    if updated.rows_affected() == 0 {
        return Ok(false);
    }
    if !missing {
        sqlx::query(
            "WITH renewed AS (
               UPDATE goal_acceptance_plans a SET requested_at=$2,requested_revision=t.revision+1
               FROM tasks t WHERE a.task_id=$1 AND t.id=$1 AND t.status='blocked'
                 AND a.accepted_at IS NULL AND a.requested_at IS NOT NULL RETURNING a.task_id
             )
             UPDATE tasks SET revision=revision+1,updated_at=$2 WHERE id IN (SELECT task_id FROM renewed)"
        ).bind(task.id).bind(now).execute(tx.as_mut()).await?;
    }
    let kind = if missing {
        "capture.evidence_missing"
    } else {
        "capture.evidence_restored"
    };
    let data = json!({"task_id":task.id, "missing":missing});
    let event = NewEvent::new(
        kind,
        Some(task.project_id),
        QueueActor::System,
        data.clone(),
        now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), None);
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        QueueActor::System,
        kind,
        Some(task.project_id),
        "task",
        task.id,
        data,
    )
    .await?;
    Ok(true)
}

async fn inspect(
    tx: &mut Transaction<'_, Postgres>,
    store: Option<&ArtifactStore>,
    project: Uuid,
    task: Uuid,
    read: Read,
    now: OffsetDateTime,
) -> Result<Result<Inputs, ()>, QueueError> {
    match Box::pin(capture::inspect(
        tx.as_mut(),
        store,
        project,
        task,
        read,
        now,
        &VisualEvidenceLimits::default(),
    ))
    .await
    {
        Ok(Some(inputs)) => Ok(Ok(inputs)),
        Ok(None)
        | Err(
            QueueError::NotFound(_)
            | QueueError::CorruptRow(_)
            | QueueError::Conflict(capture::UNAVAILABLE),
        ) => Ok(Err(())),
        // Preserve the actual PostgreSQL lock error for ClaimScan/Candidate.
        Err(error) => Err(error),
    }
}

pub(crate) async fn capture_waiting(
    tx: &mut Transaction<'_, Postgres>,
    store: Option<&ArtifactStore>,
    project: Uuid,
    task: Uuid,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
    if !capture::required(tx.as_mut(), task).await? {
        return Ok(false);
    }
    Ok(inspect(tx, store, project, task, Read::Snapshot, now)
        .await?
        .is_err())
}

/// The caller owns the task lock. Missing inputs suspend future admissions;
/// a complete but newer intake instead supersedes the old work.
pub(crate) async fn check(
    tx: &mut Transaction<'_, Postgres>,
    store: Option<&ArtifactStore>,
    task: &TaskRecord,
    run: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<Evidence, QueueError> {
    let design = Box::pin(handoff::check(tx, store, task, run, now)).await?;
    let mut result = Evidence {
        design,
        capture: None,
        state: State::Current,
    };
    if !capture::required(tx.as_mut(), task.id).await? {
        return Ok(result);
    }
    let Ok(input) = Box::pin(inspect(
        tx,
        store,
        task.project_id,
        task.id,
        Read::Locked,
        now,
    ))
    .await?
    else {
        set_hold(tx, task, true, now).await?;
        result.state = State::Missing;
        return Ok(result);
    };
    if set_hold(tx, task, false, now).await? {
        result.state = State::Restored;
    }
    if let Some(run) = run {
        let claimed: Option<String> =
            sqlx::query_scalar("SELECT capture_review_sha256 FROM runs WHERE id=$1 AND task_id=$2")
                .bind(run)
                .bind(task.id)
                .fetch_one(tx.as_mut())
                .await?;
        if claimed.as_ref() != Some(&input.hash) {
            result.state = State::Changed;
        }
    }
    result.capture = Some(input);
    Ok(result)
}
