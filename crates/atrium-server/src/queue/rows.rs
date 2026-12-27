//! SQL column lists and row mapping for the runtime schema.

use crate::queue::error::QueueError;
use crate::queue::model::{
    CommandKind, CommandStatus, EventRecord, ProjectLoopRecord, ProjectLoopState,
    ProjectLoopStopReason, ReviewDecisionRecord, ReviewDecisionSource, ReviewDecisionVerdict,
    RunRecord, TaskRecord, WorkerCommandRecord, WorkerRecord, WorkerStatus, parse_failure_class,
    parse_failure_reason, parse_run_status, parse_task_kind, parse_task_status,
};
use atrium_core::{FailureClass, FailureReason, RunStatus, TaskKind, TaskStatus};
use serde_json::Value;
use sqlx::Row;
use sqlx::postgres::PgRow;
use sqlx::types::Json;

pub(crate) const TASK_COLUMNS: &str = concat!(
    "id, project_id, parent_id, team_id, required_capabilities, title, description, kind, ",
    "status, priority, role_key, ",
    "acceptance_criteria, retry_guidance, attempts_used, max_attempts, infra_attempts, ",
    "max_infra_attempts, last_feedback_signature, same_signature_streak, ",
    "needs_attention_reason, branch_name, autonomy_session_id, autonomy_proposal_id, ",
    "autonomy_scope, queue_epoch, revision, created_by, pending_approver_id, design_handoff_id, updated_by, ",
    "created_at, updated_at"
);

/// Keep task columns unambiguous and retain system-created tasks in read views.
pub(crate) const TASK_AUTHOR_JOIN: &str = "LEFT JOIN (SELECT id AS author_id, display_name AS created_by_name FROM accounts) author \
     ON author.author_id = tasks.created_by";

pub(crate) const RUN_COLUMNS: &str = concat!(
    "id, task_id, attempt_number, worker_id, agent_id, temporary_agent_id, design_agent_released_at, status, ",
    "failure_class, failure_reason, ",
    "branch_name, base_branch, base_commit, head_commit, merge_commit, merge_evidence_held_at, verify_command, ",
    "verify_exit_code, verify_output, tokens_in, tokens_out, ",
    "cost_usd::double precision AS cost_usd, escalation_reason, escalation_failure_reason, ",
    "escalation_hypothesis, escalation_model, escalation_estimated_cost_micros, ",
    "escalation_trigger_run_id, agent_model, agent_model_source, agent_team_id, reviewer_model, ",
    "reviewer_model_source, reviewer_agent_id, reviewer_team_id, started_at, finished_at, revision, ",
    "created_at, updated_at"
);

pub(crate) const COMMAND_COLUMNS: &str = concat!(
    "id, project_id, task_id, run_id, kind, status, idempotency_key, payload, result, ",
    "priority, worker_id, lease_id, lease_expires_at, attempt, claimed_at, started_at, ",
    "finished_at, created_at, updated_at"
);

pub(crate) const EVENT_COLUMNS: &str = concat!(
    "seq, event_id, type, schema_version, project_id, task_id, run_id, worker_id, ",
    "command_id, worker_seq, stream_id, actor_type, actor_id, resource_kind, resource_id, ",
    "resource_revision, payload, dedupe_key, occurred_at, created_at"
);

pub(crate) const LOOP_COLUMNS: &str = concat!(
    "project_id, state, pause_reason, pause_detail, consecutive_configuration_failures, revision, updated_by, updated_at, stop_reason, stop_detail, ",
    "stopped_at, stopped_by, deadline_at, started_at, only_task_id, only_generation_job_id, generation_attempts_used"
);

pub(crate) const WORKER_COLUMNS: &str = concat!(
    "id, worker_key, name, version, build_commit, opencode_version, platform, arch, ",
    "protocol_version, capabilities, toolchains, capacity_slots, status, last_heartbeat_at, ",
    "registered_at, updated_at, revoked_at"
);

pub(crate) const REVIEW_COLUMNS: &str = concat!(
    "id, run_id, task_id, source, actor_account_id, verdict, feedback, feedback_signature, ",
    "findings, policy_snapshot, created_at"
);

fn message() -> &'static str {
    "stored queue row is malformed"
}

fn parse_task_kind_column(value: &str) -> Result<TaskKind, QueueError> {
    parse_task_kind(value).ok_or(QueueError::CorruptRow(message()))
}

fn parse_task_status_column(value: &str) -> Result<TaskStatus, QueueError> {
    parse_task_status(value).ok_or(QueueError::CorruptRow(message()))
}

fn parse_run_status_column(value: &str) -> Result<RunStatus, QueueError> {
    parse_run_status(value).ok_or(QueueError::CorruptRow(message()))
}

fn parse_failure_class_column(value: Option<String>) -> Result<Option<FailureClass>, QueueError> {
    value
        .map(|raw| parse_failure_class(&raw).ok_or(QueueError::CorruptRow(message())))
        .transpose()
}

fn parse_failure_reason_column(value: Option<String>) -> Result<Option<FailureReason>, QueueError> {
    value
        .map(|raw| parse_failure_reason(&raw).ok_or(QueueError::CorruptRow(message())))
        .transpose()
}

fn parse_count(value: i32, context: &'static str) -> Result<u32, QueueError> {
    u32::try_from(value).map_err(|_| QueueError::CorruptRow(context))
}

fn parse_revision(value: i64, context: &'static str) -> Result<u64, QueueError> {
    u64::try_from(value).map_err(|_| QueueError::CorruptRow(context))
}

/// Maps a task row selected with [`TASK_COLUMNS`].
pub(crate) fn map_task_row(row: &PgRow) -> Result<TaskRecord, QueueError> {
    let kind: String = row.try_get("kind")?;
    let status: String = row.try_get("status")?;
    Ok(TaskRecord {
        id: row.try_get("id")?,
        project_id: row.try_get("project_id")?,
        parent_id: row.try_get("parent_id")?,
        team_id: row.try_get("team_id")?,
        required_capabilities: row.try_get("required_capabilities")?,
        depends_on_task_ids: Vec::new(),
        title: row.try_get("title")?,
        description: row.try_get("description")?,
        kind: parse_task_kind_column(&kind)?,
        status: parse_task_status_column(&status)?,
        priority: row.try_get("priority")?,
        role_key: row.try_get("role_key")?,
        acceptance_criteria: row.try_get("acceptance_criteria")?,
        retry_guidance: row.try_get("retry_guidance")?,
        attempts_used: parse_count(row.try_get("attempts_used")?, "task attempts")?,
        max_attempts: parse_count(row.try_get("max_attempts")?, "task max attempts")?,
        infra_attempts: parse_count(row.try_get("infra_attempts")?, "task infra attempts")?,
        max_infra_attempts: parse_count(
            row.try_get("max_infra_attempts")?,
            "task max infra attempts",
        )?,
        last_feedback_signature: row.try_get("last_feedback_signature")?,
        same_signature_streak: parse_count(
            row.try_get("same_signature_streak")?,
            "task signature streak",
        )?,
        needs_attention_reason: row.try_get("needs_attention_reason")?,
        branch_name: row.try_get("branch_name")?,
        autonomy_session_id: row.try_get("autonomy_session_id")?,
        autonomy_proposal_id: row.try_get("autonomy_proposal_id")?,
        autonomy_scope: row.try_get("autonomy_scope")?,
        queue_epoch: row.try_get("queue_epoch")?,
        revision: parse_revision(row.try_get("revision")?, "task revision")?,
        created_by: row.try_get("created_by")?,
        pending_approver_id: row.try_get("pending_approver_id")?,
        design_handoff_id: row.try_get("design_handoff_id")?,
        updated_by: row.try_get("updated_by")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

/// Maps a run row selected with [`RUN_COLUMNS`].
pub(crate) fn map_run_row(row: &PgRow) -> Result<RunRecord, QueueError> {
    let status: String = row.try_get("status")?;
    Ok(RunRecord {
        id: row.try_get("id")?,
        task_id: row.try_get("task_id")?,
        attempt_number: parse_count(row.try_get("attempt_number")?, "run attempt")?,
        worker_id: row.try_get("worker_id")?,
        agent_id: row.try_get("agent_id")?,
        temporary_agent_id: row.try_get("temporary_agent_id")?,
        agent_released_at: row.try_get("design_agent_released_at")?,
        status: parse_run_status_column(&status)?,
        failure_class: parse_failure_class_column(row.try_get("failure_class")?)?,
        failure_reason: parse_failure_reason_column(row.try_get("failure_reason")?)?,
        branch_name: row.try_get("branch_name")?,
        base_branch: row.try_get("base_branch")?,
        base_commit: row.try_get("base_commit")?,
        head_commit: row.try_get("head_commit")?,
        merge_commit: row.try_get("merge_commit")?,
        merge_evidence_held_at: row.try_get("merge_evidence_held_at")?,
        verify_command: row.try_get("verify_command")?,
        verify_exit_code: row.try_get("verify_exit_code")?,
        verify_output: row.try_get("verify_output")?,
        tokens_in: row.try_get("tokens_in")?,
        tokens_out: row.try_get("tokens_out")?,
        cost_usd: row.try_get("cost_usd")?,
        escalation_reason: row.try_get("escalation_reason")?,
        escalation_failure_reason: parse_failure_reason_column(
            row.try_get("escalation_failure_reason")?,
        )?,
        escalation_hypothesis: row.try_get("escalation_hypothesis")?,
        escalation_model: row.try_get("escalation_model")?,
        escalation_estimated_cost_micros: row
            .try_get::<Option<i64>, _>("escalation_estimated_cost_micros")?
            .map(|value| {
                u64::try_from(value).map_err(|_| QueueError::CorruptRow("run escalation cost"))
            })
            .transpose()?,
        escalation_trigger_run_id: row.try_get("escalation_trigger_run_id")?,
        agent_model: row.try_get("agent_model")?,
        agent_model_source: row.try_get("agent_model_source")?,
        agent_team_id: row.try_get("agent_team_id")?,
        reviewer_model: row.try_get("reviewer_model")?,
        reviewer_model_source: row.try_get("reviewer_model_source")?,
        reviewer_agent_id: row.try_get("reviewer_agent_id")?,
        reviewer_team_id: row.try_get("reviewer_team_id")?,
        started_at: row.try_get("started_at")?,
        finished_at: row.try_get("finished_at")?,
        revision: parse_revision(row.try_get("revision")?, "run revision")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

/// Maps a worker command row selected with [`COMMAND_COLUMNS`].
pub(crate) fn map_command_row(row: &PgRow) -> Result<WorkerCommandRecord, QueueError> {
    let kind: String = row.try_get("kind")?;
    let status: String = row.try_get("status")?;
    let payload: Json<Value> = row.try_get("payload")?;
    let result: Option<Json<Value>> = row.try_get("result")?;
    Ok(WorkerCommandRecord {
        id: row.try_get("id")?,
        project_id: row.try_get("project_id")?,
        task_id: row.try_get("task_id")?,
        run_id: row.try_get("run_id")?,
        kind: CommandKind::parse(&kind).ok_or(QueueError::CorruptRow(message()))?,
        status: CommandStatus::parse(&status).ok_or(QueueError::CorruptRow(message()))?,
        idempotency_key: row.try_get("idempotency_key")?,
        payload: payload.0,
        result: result.map(|value| value.0),
        priority: row.try_get("priority")?,
        worker_id: row.try_get("worker_id")?,
        lease_id: row.try_get("lease_id")?,
        lease_expires_at: row.try_get("lease_expires_at")?,
        attempt: parse_count(row.try_get("attempt")?, "command attempt")?,
        claimed_at: row.try_get("claimed_at")?,
        started_at: row.try_get("started_at")?,
        finished_at: row.try_get("finished_at")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

/// Maps an event row selected with [`EVENT_COLUMNS`].
pub(crate) fn map_event_row(row: &PgRow) -> Result<EventRecord, QueueError> {
    let payload: Json<Value> = row.try_get("payload")?;
    let worker_seq: Option<i64> = row.try_get("worker_seq")?;
    let resource_revision: Option<i64> = row.try_get("resource_revision")?;
    Ok(EventRecord {
        seq: parse_revision(row.try_get("seq")?, "event seq")?,
        event_id: row.try_get("event_id")?,
        event_type: row.try_get("type")?,
        schema_version: parse_count(row.try_get("schema_version")?, "event schema version")?,
        project_id: row.try_get("project_id")?,
        task_id: row.try_get("task_id")?,
        run_id: row.try_get("run_id")?,
        worker_id: row.try_get("worker_id")?,
        command_id: row.try_get("command_id")?,
        worker_seq: worker_seq
            .map(|value| u64::try_from(value).map_err(|_| QueueError::CorruptRow(message())))
            .transpose()?,
        stream_id: row.try_get("stream_id")?,
        actor_type: row.try_get("actor_type")?,
        actor_id: row.try_get("actor_id")?,
        resource_kind: row.try_get("resource_kind")?,
        resource_id: row.try_get("resource_id")?,
        resource_revision: resource_revision
            .map(|value| u64::try_from(value).map_err(|_| QueueError::CorruptRow(message())))
            .transpose()?,
        payload: payload.0,
        dedupe_key: row.try_get("dedupe_key")?,
        occurred_at: row.try_get("occurred_at")?,
        created_at: row.try_get("created_at")?,
    })
}

/// Maps a project loop row selected with [`LOOP_COLUMNS`].
pub(crate) fn map_loop_row(row: &PgRow) -> Result<ProjectLoopRecord, QueueError> {
    let state: String = row.try_get("state")?;
    let stop_reason_raw: Option<String> = row.try_get("stop_reason")?;
    let stop_reason = stop_reason_raw
        .as_deref()
        .map(|raw| ProjectLoopStopReason::parse(raw).ok_or(QueueError::CorruptRow(message())))
        .transpose()?;
    Ok(ProjectLoopRecord {
        project_id: row.try_get("project_id")?,
        only_task_id: row.try_get("only_task_id")?,
        only_generation_job_id: row.try_get("only_generation_job_id")?,
        generation_attempts_used: row.try_get("generation_attempts_used")?,
        state: ProjectLoopState::parse(&state).ok_or(QueueError::CorruptRow(message()))?,
        pause_reason: row.try_get("pause_reason")?,
        pause_detail: row.try_get("pause_detail")?,
        consecutive_configuration_failures: parse_count(
            row.try_get("consecutive_configuration_failures")?,
            "loop configuration failures",
        )?,
        revision: parse_revision(row.try_get("revision")?, "loop revision")?,
        updated_by: row.try_get("updated_by")?,
        updated_at: row.try_get("updated_at")?,
        stop_reason,
        stop_detail: row.try_get("stop_detail")?,
        stopped_at: row.try_get("stopped_at")?,
        stopped_by: row.try_get("stopped_by")?,
        deadline_at: row.try_get("deadline_at")?,
        started_at: row.try_get("started_at")?,
    })
}

/// Maps a worker row selected with [`WORKER_COLUMNS`].
pub(crate) fn map_worker_row(row: &PgRow) -> Result<WorkerRecord, QueueError> {
    let status: String = row.try_get("status")?;
    let capabilities: Json<Value> = row.try_get("capabilities")?;
    let toolchains: Json<Value> = row.try_get("toolchains")?;
    Ok(WorkerRecord {
        id: row.try_get("id")?,
        worker_key: row.try_get("worker_key")?,
        name: row.try_get("name")?,
        version: row.try_get("version")?,
        build_commit: row.try_get("build_commit")?,
        opencode_version: row.try_get("opencode_version")?,
        platform: row.try_get("platform")?,
        arch: row.try_get("arch")?,
        protocol_version: row.try_get("protocol_version")?,
        capabilities: capabilities.0,
        toolchains: toolchains.0,
        capacity_slots: row.try_get("capacity_slots")?,
        status: WorkerStatus::parse(&status).ok_or(QueueError::CorruptRow(message()))?,
        last_heartbeat_at: row.try_get("last_heartbeat_at")?,
        registered_at: row.try_get("registered_at")?,
        updated_at: row.try_get("updated_at")?,
        revoked_at: row.try_get("revoked_at")?,
    })
}

/// Maps a review decision row selected with [`REVIEW_COLUMNS`].
pub(crate) fn map_review_row(row: &PgRow) -> Result<ReviewDecisionRecord, QueueError> {
    let source: String = row.try_get("source")?;
    let verdict: String = row.try_get("verdict")?;
    let findings: Json<Value> = row.try_get("findings")?;
    let policy_snapshot: Json<Value> = row.try_get("policy_snapshot")?;
    Ok(ReviewDecisionRecord {
        id: row.try_get("id")?,
        run_id: row.try_get("run_id")?,
        task_id: row.try_get("task_id")?,
        source: ReviewDecisionSource::parse(&source).ok_or(QueueError::CorruptRow(message()))?,
        actor_account_id: row.try_get("actor_account_id")?,
        verdict: ReviewDecisionVerdict::parse(&verdict).ok_or(QueueError::CorruptRow(message()))?,
        feedback: row.try_get("feedback")?,
        feedback_signature: row.try_get("feedback_signature")?,
        findings: findings.0,
        policy_snapshot: policy_snapshot.0,
        created_at: row.try_get("created_at")?,
    })
}
