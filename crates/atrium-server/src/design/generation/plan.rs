//! Validate the stored plan and the final command before reserving model capacity.
use super::{
    DesignGenerateCommandPayload, GenerationJobRecord, NewEvent, OffsetDateTime, Postgres,
    QueueActor, QueueError, StudyRecord, Transaction, Validate, append_event_in_tx,
    fail_generation_job_in_tx, json, record_queue_audit_in_tx,
};

pub(super) enum Problem {
    Unreadable,
    Invalid,
    TooLarge,
    Occupied,
    CaptureUnavailable,
    ModelChanged,
}

impl Problem {
    fn reason(&self) -> (&'static str, &'static str) {
        match self {
            Self::Unreadable => (
                "generation_plan_unreadable",
                "The saved generation plan could not be read. The study brief is still available.",
            ),
            Self::Invalid => (
                "generation_plan_invalid",
                "The generation plan is invalid. Check the brief and project settings before starting a new generation.",
            ),
            Self::TooLarge => (
                "generation_payload_too_large",
                "The brief, context and Designer model exceed the 64 KiB command limit.",
            ),
            Self::Occupied => (
                "config_invalid",
                "This attempt already has a command. Check its history before starting a new generation.",
            ),
            Self::CaptureUnavailable => (
                "capture_unavailable",
                "Screenshot context changed or expired. Start a new study with an available capture or text only.",
            ),
            Self::ModelChanged => (
                "config_invalid",
                "Designer model settings changed. Check the selection and start a new generation.",
            ),
        }
    }

    pub(super) async fn reject(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        job: &GenerationJobRecord,
        now: OffsetDateTime,
    ) -> Result<(), QueueError> {
        let (code, message) = self.reason();
        fail_generation_job_in_tx(
            tx,
            job,
            code,
            Some("configuration"),
            false,
            message,
            false,
            None,
            now,
        )
        .await
    }
}

/// Generation accepts a variant count. The server owns every public label,
/// route and output path; a self-consistent historical hash cannot establish
/// that these strings belong to this round.
fn matches_template(job: &GenerationJobRecord, plan: &DesignGenerateCommandPayload) -> bool {
    plan.variants == super::default_generation_variants(job.variant_count as usize)
        && plan.output_prefix == format!("design/{}/{}/generation", job.study_id, job.round_id)
}

/// Keep the failure diagnostic when the damaged private context can be
/// omitted. Never synthesize missing variants.
pub(super) fn for_view(job: &GenerationJobRecord) -> Option<&DesignGenerateCommandPayload> {
    let plan = job.payload.as_ref()?;
    if !job.command_bound || !matches_template(job, plan) {
        return None;
    }
    if checked(job).is_ok() {
        return Some(plan);
    }
    (job.state == super::CoreJobState::Failed
        && job.failure_code.as_deref() == Some("generation_plan_invalid")
        && crate::design::service::render_limits_within_caps(
            &plan.limits,
            atrium_contracts::worker::MAX_AGENT_TIMEOUT_MS,
        )
        .is_empty())
    .then_some(plan)
}

pub(super) fn checked(job: &GenerationJobRecord) -> Result<&DesignGenerateCommandPayload, Problem> {
    let plan = job.payload.as_ref().ok_or(Problem::Unreadable)?;
    if !job.command_bound
        || !job.payload_hash_matches
        || plan.job_id.as_uuid() != job.id
        || plan.study_id.as_uuid() != job.study_id
        || plan.round_id.as_uuid() != job.round_id
        || plan.request_id.as_uuid() != job.request_id
        || plan.model.is_some()
        || !matches_template(job, plan)
        || !crate::design::service::render_limits_within_caps(
            &plan.limits,
            atrium_contracts::worker::MAX_AGENT_TIMEOUT_MS,
        )
        .is_empty()
        || plan.validate().is_err()
    {
        return Err(Problem::Invalid);
    }
    Ok(plan)
}

/// Do not just cancel a bad plan for the current revision. A study left in
/// `generating` without an active job would be picked up by automatic recovery.
pub(super) fn for_study(job: &GenerationJobRecord, study: &StudyRecord) -> Result<(), Problem> {
    checked(job)?;
    super::generation_job_matches_study(job, study)
        .then_some(())
        .ok_or(Problem::Invalid)
}

/// Only the model snapshot may be added at dispatch. A legacy repository URL
/// may already be safely projected, or still match the original exactly.
pub(super) fn command(
    job: &GenerationJobRecord,
    row: &super::CommandLeaseRow,
) -> Result<DesignGenerateCommandPayload, Problem> {
    let plan = checked(job)?;
    let attempt = match (job.state, row.status) {
        (super::CoreJobState::Queued, super::CommandStatus::Queued) => {
            job.attempt.checked_add(1).ok_or(Problem::Invalid)?
        }
        (super::CoreJobState::Running, status) if status.is_active() => job.attempt,
        _ => return Err(Problem::Invalid),
    };
    if job.command_id != Some(row.id)
        || row.project_id != job.project_id
        || row.task_id != job.task_id
        || !row.matches_design_attempt(attempt)
        || row.idempotency_key != super::generation_key(job.id, attempt)
        || row.payload_text.len() > crate::queue::model::MAX_PAYLOAD_BYTES
    {
        return Err(Problem::Invalid);
    }
    let mut payload: DesignGenerateCommandPayload =
        serde_json::from_str(&row.payload_text).map_err(|_| Problem::Invalid)?;
    let pin = payload.model.take();
    let safe_url = crate::projects::command_repository_url(plan.repository_url.as_deref());
    if payload.repository_url == safe_url {
        payload.repository_url.clone_from(&plan.repository_url);
    }
    if &payload != plan {
        return Err(Problem::Invalid);
    }
    payload.model = pin;
    payload.repository_url = safe_url;
    payload.validate().map_err(|_| Problem::Invalid)?;
    Ok(payload)
}

/// Recovery has no job to fail. Record one visible terminal state on the
/// locked study. A storage or audit failure still aborts the transaction.
pub(in crate::design) async fn reject_recovery(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let (code, message) = Problem::Invalid.reason();
    let revision: i64 = sqlx::query_scalar(
        "UPDATE design_studies SET state='generation_failed', status='failed', \
         generation_job_id=NULL, generation_state='failed', generation_failure_class='configuration', \
         generation_failure_code=$2, generation_failure_message=$3, generation_retryable=false, \
         updated_at=$4, revision=revision+1 WHERE id=$1 AND state='generating' RETURNING revision",
    )
    .bind(study.id)
    .bind(code)
    .bind(message)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await?;
    let event = NewEvent::new(
        "design.study_updated",
        Some(study.project_id),
        QueueActor::System,
        json!({
            "study_id": study.id, "status": "failed", "state": "generation_failed",
            "revision": revision, "generation_failure_code": code,
        }),
        now,
    )
    .with_resource(
        "design_study",
        study.id.to_string(),
        u64::try_from(revision).ok(),
    );
    append_event_in_tx(tx, &event).await?;
    record_queue_audit_in_tx(
        tx,
        QueueActor::System,
        "design.generate.recovery_failed",
        Some(study.project_id),
        "design_study",
        study.id,
        json!({"revision":revision, "failure_code":code}),
    )
    .await
}
