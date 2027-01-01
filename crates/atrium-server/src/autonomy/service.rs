#![allow(clippy::all, clippy::pedantic)]
//! Deterministic autonomy scheduler, session finalization, reports and proposal approval.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use atrium_contracts::validation::ValidationIssue;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool, Postgres, Row, Transaction};
use time::{Date, Duration, OffsetDateTime, PrimitiveDateTime, Time};
use uuid::Uuid;

use crate::api::http::{
    CursorPosition, body_validation_failed, conflict_error, database_error, datetime_from_micros,
    datetime_from_timestamp, datetime_micros, decode_cursor, encode_cursor,
    timestamp_from_datetime,
};
use crate::audit::redact_log_message;
use crate::autonomy::model::{
    AutonomyCadence, AutonomyFeatureDecisionView, AutonomyFeatureView, AutonomyProposalRow,
    AutonomyProposalView, AutonomyReportRow, AutonomyReportView, AutonomyScheduleRow,
    AutonomyScheduleState, AutonomyScheduleView, AutonomySessionRow, AutonomySessionView,
    CreateAutonomyScheduleRequest, FeatureDecision, FeatureDecisionRequest,
    FeatureDecisionResponse, FeaturePage, HUMAN_REVIEW_REQUIRED_MESSAGE, MAX_CONSECUTIVE_SKIPPED,
    MAX_DURATION_MINUTES, MAX_INTERVAL_MINUTES, MAX_PROPOSALS, MAX_SESSION_BUDGET_MICROS,
    MIN_DURATION_MINUTES, MIN_INTERVAL_MINUTES, UpdateAutonomyScheduleRequest,
};
use crate::autonomy::proposals::{
    MAX_OPEN_PROPOSALS_PER_PROJECT, MIN_PROPOSAL_PASS_BUDGET_MICROS, ProposalDraft,
    select_proposal_drafts,
};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::rows::{RUN_COLUMNS, TASK_COLUMNS, map_run_row};
use crate::queue::service::TaskWrite;
use crate::queue::tx::insert_review_decision_in_tx;
use crate::queue::tx::{NewEvent, append_event_in_tx, create_task_in_tx, record_audit_in_tx};
use crate::queue::{CreateTaskInput, ProjectLoopState, QueueActor};
use crate::queue::{
    InsertReviewDecisionInput, ReviewDecisionSource, ReviewDecisionVerdict, RunTransitionInput,
    TaskTransitionInput, transition_run_in_tx, transition_task_in_tx,
};
use crate::review::{ReviewService, review_decision_view};
use crate::supervisor::gates::failure_streak_in_tx;
use atrium_contracts::reviews::{
    ReviewDecisionVerdict as WireReviewDecisionVerdict, ReviewSubmitRequest,
};
use atrium_core::{FailureReason, RunStatus, TaskStatus};

/// Fixed advisory transaction lock key for deterministic autonomy scheduler ticks.
const AUTONOMY_ADVISORY_LOCK_KEY: i64 = 7_301_041_091_702;
/// Maximum consecutive task-attributable failures inside one session before it stops.
const MAX_SESSION_CONSECUTIVE_FAILURES: u32 = 3;

const SCHEDULE_COLUMNS: &str = concat!(
    "id, project_id, name, state, cadence, timezone, starts_at, local_time, days_of_week, ",
    "interval_minutes, duration_minutes, budget_cap_micros, max_proposals, ends_at, ",
    "max_occurrences, occurrence_count, consecutive_skipped, next_occurrence_at, revision, ",
    "created_by, updated_by, created_at, updated_at"
);

const SESSION_COLUMNS: &str = concat!(
    "id, schedule_id, project_id, occurrence_at, occurrence_at_local, timezone, dst_adjustment, ",
    "idempotency_key, state, stop_reason, stop_detail, started_at, ends_at, ended_at, ",
    "finalized_at, budget_cap_micros, spend_micros, proposal_spend_micros, ",
    "loop_started_by_session, loop_status_at_start, loop_status_at_end, report_version, ",
    "report_generated_at, report_error, created_at, updated_at"
);

const PROPOSAL_COLUMNS: &str = concat!(
    "id, session_id, project_id, title, description, acceptance_criteria, rationale, role_key, ",
    "priority, estimated_budget_micros, state, ordinal, task_id, feedback, decided_by, ",
    "decided_at, created_at, updated_at"
);

const REPORT_COLUMNS: &str = concat!(
    "id, session_id, project_id, version, schema_version, trigger, report, content_hash, ",
    "generated_at, reviewed_at, reviewed_by, review_note"
);

fn row_i64_to_u64(value: i64) -> ApiResult<u64> {
    u64::try_from(value).map_err(|_| ApiError::internal_error())
}

fn map_schedule_row(row: &sqlx::postgres::PgRow) -> ApiResult<AutonomyScheduleRow> {
    let state_raw: String = row
        .try_get("state")
        .map_err(|_| ApiError::internal_error())?;
    let cadence_raw: String = row
        .try_get("cadence")
        .map_err(|_| ApiError::internal_error())?;
    let days_json: Value = row
        .try_get("days_of_week")
        .map_err(|_| ApiError::internal_error())?;
    let days = days_json
        .as_array()
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_u64)
                .filter_map(|value| u8::try_from(value).ok())
                .collect()
        })
        .unwrap_or_default();
    let interval: Option<i32> = row
        .try_get("interval_minutes")
        .map_err(|_| ApiError::internal_error())?;
    let max_proposals: i32 = row
        .try_get("max_proposals")
        .map_err(|_| ApiError::internal_error())?;
    let max_occurrences: Option<i32> = row
        .try_get("max_occurrences")
        .map_err(|_| ApiError::internal_error())?;
    let occurrence_count: i32 = row
        .try_get("occurrence_count")
        .map_err(|_| ApiError::internal_error())?;
    let consecutive_skipped: i32 = row
        .try_get("consecutive_skipped")
        .map_err(|_| ApiError::internal_error())?;
    let duration: i32 = row
        .try_get("duration_minutes")
        .map_err(|_| ApiError::internal_error())?;
    let budget: i64 = row
        .try_get("budget_cap_micros")
        .map_err(|_| ApiError::internal_error())?;
    let revision: i64 = row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    Ok(AutonomyScheduleRow {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        name: row
            .try_get("name")
            .map_err(|_| ApiError::internal_error())?,
        state: AutonomyScheduleState::parse(&state_raw).ok_or_else(ApiError::internal_error)?,
        cadence: AutonomyCadence::parse(&cadence_raw).ok_or_else(ApiError::internal_error)?,
        timezone: row
            .try_get("timezone")
            .map_err(|_| ApiError::internal_error())?,
        starts_at: row
            .try_get("starts_at")
            .map_err(|_| ApiError::internal_error())?,
        local_time: row
            .try_get("local_time")
            .map_err(|_| ApiError::internal_error())?,
        days_of_week: days,
        interval_minutes: interval.and_then(|value| u32::try_from(value).ok()),
        duration_minutes: u32::try_from(duration).map_err(|_| ApiError::internal_error())?,
        budget_cap_micros: row_i64_to_u64(budget)?,
        max_proposals: u32::try_from(max_proposals).map_err(|_| ApiError::internal_error())?,
        ends_at: row
            .try_get("ends_at")
            .map_err(|_| ApiError::internal_error())?,
        max_occurrences: max_occurrences.and_then(|value| u32::try_from(value).ok()),
        occurrence_count: u32::try_from(occurrence_count)
            .map_err(|_| ApiError::internal_error())?,
        consecutive_skipped: u32::try_from(consecutive_skipped)
            .map_err(|_| ApiError::internal_error())?,
        next_occurrence_at: row
            .try_get("next_occurrence_at")
            .map_err(|_| ApiError::internal_error())?,
        revision: row_i64_to_u64(revision)?,
        created_by: row
            .try_get("created_by")
            .map_err(|_| ApiError::internal_error())?,
        updated_by: row
            .try_get("updated_by")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

fn map_session_row(row: &sqlx::postgres::PgRow) -> ApiResult<AutonomySessionRow> {
    let budget: i64 = row
        .try_get("budget_cap_micros")
        .map_err(|_| ApiError::internal_error())?;
    let spend: i64 = row
        .try_get("spend_micros")
        .map_err(|_| ApiError::internal_error())?;
    let proposal_spend: i64 = row
        .try_get("proposal_spend_micros")
        .map_err(|_| ApiError::internal_error())?;
    let report_version: Option<i32> = row
        .try_get("report_version")
        .map_err(|_| ApiError::internal_error())?;
    Ok(AutonomySessionRow {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        schedule_id: row
            .try_get("schedule_id")
            .map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        occurrence_at: row
            .try_get("occurrence_at")
            .map_err(|_| ApiError::internal_error())?,
        occurrence_at_local: row
            .try_get("occurrence_at_local")
            .map_err(|_| ApiError::internal_error())?,
        timezone: row
            .try_get("timezone")
            .map_err(|_| ApiError::internal_error())?,
        dst_adjustment: row
            .try_get("dst_adjustment")
            .map_err(|_| ApiError::internal_error())?,
        idempotency_key: row
            .try_get("idempotency_key")
            .map_err(|_| ApiError::internal_error())?,
        state: row
            .try_get("state")
            .map_err(|_| ApiError::internal_error())?,
        stop_reason: row
            .try_get("stop_reason")
            .map_err(|_| ApiError::internal_error())?,
        stop_detail: row
            .try_get("stop_detail")
            .map_err(|_| ApiError::internal_error())?,
        started_at: row
            .try_get("started_at")
            .map_err(|_| ApiError::internal_error())?,
        ends_at: row
            .try_get("ends_at")
            .map_err(|_| ApiError::internal_error())?,
        ended_at: row
            .try_get("ended_at")
            .map_err(|_| ApiError::internal_error())?,
        finalized_at: row
            .try_get("finalized_at")
            .map_err(|_| ApiError::internal_error())?,
        budget_cap_micros: row_i64_to_u64(budget)?,
        spend_micros: row_i64_to_u64(spend)?,
        proposal_spend_micros: row_i64_to_u64(proposal_spend)?,
        loop_started_by_session: row
            .try_get("loop_started_by_session")
            .map_err(|_| ApiError::internal_error())?,
        loop_status_at_start: row
            .try_get("loop_status_at_start")
            .map_err(|_| ApiError::internal_error())?,
        loop_status_at_end: row
            .try_get("loop_status_at_end")
            .map_err(|_| ApiError::internal_error())?,
        report_version: report_version.and_then(|value| u32::try_from(value).ok()),
        report_generated_at: row
            .try_get("report_generated_at")
            .map_err(|_| ApiError::internal_error())?,
        report_error: row
            .try_get("report_error")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

fn map_proposal_row(row: &sqlx::postgres::PgRow) -> ApiResult<AutonomyProposalRow> {
    let priority: i32 = row
        .try_get("priority")
        .map_err(|_| ApiError::internal_error())?;
    let budget: i64 = row
        .try_get("estimated_budget_micros")
        .map_err(|_| ApiError::internal_error())?;
    let ordinal: i32 = row
        .try_get("ordinal")
        .map_err(|_| ApiError::internal_error())?;
    Ok(AutonomyProposalRow {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        session_id: row
            .try_get("session_id")
            .map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        title: row
            .try_get("title")
            .map_err(|_| ApiError::internal_error())?,
        description: row
            .try_get("description")
            .map_err(|_| ApiError::internal_error())?,
        acceptance_criteria: row
            .try_get("acceptance_criteria")
            .map_err(|_| ApiError::internal_error())?,
        rationale: row
            .try_get("rationale")
            .map_err(|_| ApiError::internal_error())?,
        role_key: row
            .try_get("role_key")
            .map_err(|_| ApiError::internal_error())?,
        priority: u32::try_from(priority).map_err(|_| ApiError::internal_error())?,
        estimated_budget_micros: row_i64_to_u64(budget)?,
        state: row
            .try_get("state")
            .map_err(|_| ApiError::internal_error())?,
        ordinal: u32::try_from(ordinal).map_err(|_| ApiError::internal_error())?,
        task_id: row
            .try_get("task_id")
            .map_err(|_| ApiError::internal_error())?,
        feedback: row
            .try_get("feedback")
            .map_err(|_| ApiError::internal_error())?,
        decided_by: row
            .try_get("decided_by")
            .map_err(|_| ApiError::internal_error())?,
        decided_at: row
            .try_get("decided_at")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

fn map_report_row(row: &sqlx::postgres::PgRow) -> ApiResult<AutonomyReportRow> {
    let version: i32 = row
        .try_get("version")
        .map_err(|_| ApiError::internal_error())?;
    Ok(AutonomyReportRow {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        session_id: row
            .try_get("session_id")
            .map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        version: u32::try_from(version).map_err(|_| ApiError::internal_error())?,
        schema_version: row
            .try_get("schema_version")
            .map_err(|_| ApiError::internal_error())?,
        trigger: row
            .try_get("trigger")
            .map_err(|_| ApiError::internal_error())?,
        report: row
            .try_get("report")
            .map_err(|_| ApiError::internal_error())?,
        content_hash: row
            .try_get("content_hash")
            .map_err(|_| ApiError::internal_error())?,
        generated_at: row
            .try_get("generated_at")
            .map_err(|_| ApiError::internal_error())?,
        reviewed_at: row
            .try_get("reviewed_at")
            .map_err(|_| ApiError::internal_error())?,
        reviewed_by: row
            .try_get("reviewed_by")
            .map_err(|_| ApiError::internal_error())?,
        review_note: row
            .try_get("review_note")
            .map_err(|_| ApiError::internal_error())?,
    })
}

/// Converts a schedule row to its wire view.
pub fn schedule_view(row: &AutonomyScheduleRow) -> ApiResult<AutonomyScheduleView> {
    Ok(AutonomyScheduleView {
        id: row.id,
        project_id: row.project_id,
        name: row.name.clone(),
        state: row.state,
        cadence: row.cadence,
        timezone: row.timezone.clone(),
        starts_at: timestamp_from_datetime(row.starts_at)?,
        local_time: row.local_time.clone(),
        days_of_week: row.days_of_week.clone(),
        interval_minutes: row.interval_minutes,
        duration_minutes: row.duration_minutes,
        budget_cap_micros: row.budget_cap_micros,
        max_proposals: row.max_proposals,
        ends_at: row.ends_at.map(timestamp_from_datetime).transpose()?,
        max_occurrences: row.max_occurrences,
        occurrence_count: row.occurrence_count,
        consecutive_skipped: row.consecutive_skipped,
        next_occurrence_at: row
            .next_occurrence_at
            .map(timestamp_from_datetime)
            .transpose()?,
        revision: row.revision,
        created_by: row.created_by,
        updated_by: row.updated_by.clone(),
        created_at: timestamp_from_datetime(row.created_at)?,
        updated_at: timestamp_from_datetime(row.updated_at)?,
    })
}

/// Converts a session row to its wire view.
pub fn session_view(row: &AutonomySessionRow) -> ApiResult<AutonomySessionView> {
    Ok(AutonomySessionView {
        id: row.id,
        schedule_id: row.schedule_id,
        project_id: row.project_id,
        occurrence_at: timestamp_from_datetime(row.occurrence_at)?,
        occurrence_at_local: row.occurrence_at_local.clone(),
        timezone: row.timezone.clone(),
        dst_adjustment: row.dst_adjustment.clone(),
        state: row.state.clone(),
        stop_reason: row.stop_reason.clone(),
        stop_detail: row.stop_detail.clone(),
        started_at: row.started_at.map(timestamp_from_datetime).transpose()?,
        ends_at: row.ends_at.map(timestamp_from_datetime).transpose()?,
        ended_at: row.ended_at.map(timestamp_from_datetime).transpose()?,
        finalized_at: row.finalized_at.map(timestamp_from_datetime).transpose()?,
        budget_cap_micros: row.budget_cap_micros,
        spend_micros: row.spend_micros,
        proposal_spend_micros: row.proposal_spend_micros,
        loop_started_by_session: row.loop_started_by_session,
        loop_status_at_start: row.loop_status_at_start.clone(),
        loop_status_at_end: row.loop_status_at_end.clone(),
        report_version: row.report_version,
        report_generated_at: row
            .report_generated_at
            .map(timestamp_from_datetime)
            .transpose()?,
        report_error: row.report_error.clone(),
        created_at: timestamp_from_datetime(row.created_at)?,
        updated_at: timestamp_from_datetime(row.updated_at)?,
        features: None,
        features_next_cursor: None,
    })
}

/// Converts a proposal row to its wire view.
pub fn proposal_view(row: &AutonomyProposalRow) -> ApiResult<AutonomyProposalView> {
    Ok(AutonomyProposalView {
        id: row.id,
        session_id: row.session_id,
        project_id: row.project_id,
        title: row.title.clone(),
        description: row.description.clone(),
        acceptance_criteria: row.acceptance_criteria.clone(),
        rationale: row.rationale.clone(),
        role_key: row.role_key.clone(),
        priority: row.priority,
        estimated_budget_micros: row.estimated_budget_micros,
        state: row.state.clone(),
        ordinal: row.ordinal,
        task_id: row.task_id,
        feedback: row.feedback.clone(),
        decided_by: row.decided_by,
        decided_at: row.decided_at.map(timestamp_from_datetime).transpose()?,
        created_at: timestamp_from_datetime(row.created_at)?,
        updated_at: timestamp_from_datetime(row.updated_at)?,
    })
}

/// Converts a report row to its wire view.
pub fn report_view(row: &AutonomyReportRow) -> ApiResult<AutonomyReportView> {
    Ok(AutonomyReportView {
        id: row.id,
        session_id: row.session_id,
        project_id: row.project_id,
        version: row.version,
        schema_version: row.schema_version.clone(),
        trigger: row.trigger.clone(),
        report: row.report.clone(),
        content_hash: row.content_hash.clone(),
        generated_at: timestamp_from_datetime(row.generated_at)?,
        reviewed_at: row.reviewed_at.map(timestamp_from_datetime).transpose()?,
        reviewed_by: row.reviewed_by,
        review_note: row.review_note.clone(),
    })
}

/// Loads one schedule by id scoped to a project.
pub async fn fetch_schedule(
    conn: &mut PgConnection,
    project_id: Uuid,
    schedule_id: Uuid,
) -> ApiResult<Option<AutonomyScheduleRow>> {
    let sql = format!(
        "SELECT {SCHEDULE_COLUMNS} FROM autonomy_schedules WHERE project_id = $1 AND id = $2"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(schedule_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_schedule_row).transpose()
}

/// Lists schedules for a project, newest first.
pub async fn list_schedule_rows(
    conn: &mut PgConnection,
    project_id: Uuid,
) -> ApiResult<Vec<AutonomyScheduleRow>> {
    let sql = format!(
        "SELECT {SCHEDULE_COLUMNS} FROM autonomy_schedules WHERE project_id = $1 \
         ORDER BY created_at DESC, id DESC LIMIT 200"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    rows.iter().map(map_schedule_row).collect()
}

/// Loads one session by id scoped to a project.
pub async fn fetch_session(
    conn: &mut PgConnection,
    project_id: Uuid,
    session_id: Uuid,
) -> ApiResult<Option<AutonomySessionRow>> {
    let sql = format!(
        "SELECT {SESSION_COLUMNS} FROM autonomy_sessions WHERE project_id = $1 AND id = $2"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(session_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_session_row).transpose()
}

/// Lists sessions for a project, newest occurrence first.
pub async fn list_session_rows(
    conn: &mut PgConnection,
    project_id: Uuid,
    schedule_id: Option<Uuid>,
    state: Option<&str>,
    limit: u32,
) -> ApiResult<Vec<AutonomySessionRow>> {
    let mut builder = sqlx::QueryBuilder::<Postgres>::new(format!(
        "SELECT {SESSION_COLUMNS} FROM autonomy_sessions WHERE project_id = "
    ));
    builder.push_bind(project_id);
    if let Some(schedule_id) = schedule_id {
        builder.push(" AND schedule_id = ").push_bind(schedule_id);
    }
    if let Some(state) = state {
        builder.push(" AND state = ").push_bind(state.to_owned());
    }
    builder
        .push(" ORDER BY occurrence_at DESC, id DESC LIMIT ")
        .push_bind(i64::from(limit));
    let rows = builder
        .build()
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    rows.iter().map(map_session_row).collect()
}

/// Loads one proposal scoped to a project.
pub async fn fetch_proposal(
    conn: &mut PgConnection,
    project_id: Uuid,
    proposal_id: Uuid,
) -> ApiResult<Option<AutonomyProposalRow>> {
    let sql = format!(
        "SELECT {PROPOSAL_COLUMNS} FROM autonomy_proposals WHERE project_id = $1 AND id = $2"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(proposal_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_proposal_row).transpose()
}

/// Lists proposals for a project or session, oldest ordinal first.
pub async fn list_proposal_rows(
    conn: &mut PgConnection,
    project_id: Uuid,
    session_id: Option<Uuid>,
    state: Option<&str>,
) -> ApiResult<Vec<AutonomyProposalRow>> {
    let mut builder = sqlx::QueryBuilder::<Postgres>::new(format!(
        "SELECT {PROPOSAL_COLUMNS} FROM autonomy_proposals WHERE project_id = "
    ));
    builder.push_bind(project_id);
    if let Some(session_id) = session_id {
        builder.push(" AND session_id = ").push_bind(session_id);
    }
    if let Some(state) = state {
        builder.push(" AND state = ").push_bind(state.to_owned());
    }
    builder.push(" ORDER BY session_id DESC, ordinal ASC LIMIT 500");
    let rows = builder
        .build()
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    rows.iter().map(map_proposal_row).collect()
}

/// Loads the latest report for a session (or a specific version when provided).
pub async fn fetch_report(
    conn: &mut PgConnection,
    project_id: Uuid,
    session_id: Uuid,
    version: Option<u32>,
) -> ApiResult<Option<AutonomyReportRow>> {
    let mut builder = sqlx::QueryBuilder::<Postgres>::new(format!(
        "SELECT {REPORT_COLUMNS} FROM autonomy_reports \
         WHERE project_id = "
    ));
    builder
        .push_bind(project_id)
        .push(" AND session_id = ")
        .push_bind(session_id);
    if let Some(version) = version {
        builder
            .push(" AND version = ")
            .push_bind(i64::from(version));
    }
    builder.push(" ORDER BY version DESC LIMIT 1");
    let row = builder
        .build()
        .fetch_optional(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_report_row).transpose()
}

/// Lists decision rows for a project, newest first.
pub async fn list_decision_rows(
    conn: &mut PgConnection,
    project_id: Uuid,
) -> ApiResult<Vec<crate::autonomy::model::AutonomyDecisionView>> {
    let rows = sqlx::query(
        "SELECT id, project_id, schedule_id, session_id, proposal_id, kind, actor, \
         actor_account_id, feedback, payload, created_at \
         FROM autonomy_decisions WHERE project_id = $1 \
         ORDER BY created_at DESC, id DESC LIMIT 500",
    )
    .bind(project_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(crate::autonomy::model::AutonomyDecisionView {
            id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
            project_id: row
                .try_get("project_id")
                .map_err(|_| ApiError::internal_error())?,
            schedule_id: row
                .try_get("schedule_id")
                .map_err(|_| ApiError::internal_error())?,
            session_id: row
                .try_get("session_id")
                .map_err(|_| ApiError::internal_error())?,
            proposal_id: row
                .try_get("proposal_id")
                .map_err(|_| ApiError::internal_error())?,
            kind: row
                .try_get("kind")
                .map_err(|_| ApiError::internal_error())?,
            actor: row
                .try_get("actor")
                .map_err(|_| ApiError::internal_error())?,
            actor_account_id: row
                .try_get("actor_account_id")
                .map_err(|_| ApiError::internal_error())?,
            feedback: row
                .try_get("feedback")
                .map_err(|_| ApiError::internal_error())?,
            payload: row
                .try_get("payload")
                .map_err(|_| ApiError::internal_error())?,
            created_at: timestamp_from_datetime(
                row.try_get("created_at")
                    .map_err(|_| ApiError::internal_error())?,
            )?,
        });
    }
    Ok(out)
}

/// Validates the configured IANA timezone against PostgreSQL's timezone catalog.
pub async fn validate_timezone(conn: &mut PgConnection, timezone: &str) -> ApiResult<()> {
    if timezone.trim().is_empty() || timezone.chars().count() > 100 {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/timezone",
            "invalid_format",
            "Must be a non-empty IANA timezone id of at most 100 characters.",
        )]));
    }
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_timezone_names WHERE name = $1)")
            .bind(timezone)
            .fetch_one(&mut *conn)
            .await
            .map_err(|error| database_error(&error))?;
    if !exists {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/timezone",
            "invalid_format",
            "Unknown IANA timezone.",
        )]));
    }
    Ok(())
}

fn validate_hh_mm(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return false;
    }
    let Ok(hour) = value[0..2].parse::<u8>() else {
        return false;
    };
    let Ok(minute) = value[3..5].parse::<u8>() else {
        return false;
    };
    hour <= 23 && minute <= 59
}

/// Validates schedule configuration fields and returns normalized issues.
#[allow(clippy::too_many_arguments)]
pub fn validate_schedule_config(
    name: &str,
    cadence: AutonomyCadence,
    starts_at: OffsetDateTime,
    local_time: Option<&str>,
    days_of_week: &[u8],
    interval_minutes: Option<u32>,
    duration_minutes: u32,
    budget_cap_micros: u64,
    max_proposals: u32,
    ends_at: Option<OffsetDateTime>,
    max_occurrences: Option<u32>,
    issues: &mut Vec<ValidationIssue>,
) {
    let name_trimmed = name.trim();
    if name_trimmed.is_empty() {
        issues.push(ValidationIssue::body(
            "/name",
            "required",
            "Must not be blank.",
        ));
    } else if name_trimmed.chars().count() > 120 {
        issues.push(ValidationIssue::body(
            "/name",
            "too_long",
            "Must be at most 120 characters.",
        ));
    }
    if !(MIN_DURATION_MINUTES..=MAX_DURATION_MINUTES).contains(&duration_minutes) {
        issues.push(ValidationIssue::body(
            "/duration_minutes",
            "out_of_range",
            format!("Must be between {MIN_DURATION_MINUTES} and {MAX_DURATION_MINUTES}."),
        ));
    }
    if budget_cap_micros > MAX_SESSION_BUDGET_MICROS {
        issues.push(ValidationIssue::body(
            "/budget_cap_micros",
            "out_of_range",
            format!("Must be at most {MAX_SESSION_BUDGET_MICROS}."),
        ));
    }
    if max_proposals > MAX_PROPOSALS {
        issues.push(ValidationIssue::body(
            "/max_proposals",
            "out_of_range",
            format!("Must be at most {MAX_PROPOSALS}."),
        ));
    }
    if let Some(ends_at) = ends_at
        && ends_at <= starts_at
    {
        issues.push(ValidationIssue::body(
            "/ends_at",
            "invalid_range",
            "Must be strictly after starts_at.",
        ));
    }
    if let Some(max) = max_occurrences {
        if !(1..=10_000).contains(&max) {
            issues.push(ValidationIssue::body(
                "/max_occurrences",
                "out_of_range",
                "Must be between 1 and 10000.",
            ));
        }
        if cadence == AutonomyCadence::Once {
            issues.push(ValidationIssue::body(
                "/max_occurrences",
                "invalid_value",
                "Only recurring cadences accept max_occurrences.",
            ));
        }
    }
    match cadence {
        AutonomyCadence::Once => {
            if local_time.is_some()
                || !days_of_week.is_empty()
                || interval_minutes.is_some()
                || ends_at.is_some()
                || max_occurrences.is_some()
            {
                issues.push(ValidationIssue::body(
                    "/cadence",
                    "invalid_value",
                    "Once cadence cannot set local_time, days_of_week, interval_minutes, ends_at or max_occurrences.",
                ));
            }
        }
        AutonomyCadence::Interval => {
            if local_time.is_some() || !days_of_week.is_empty() {
                issues.push(ValidationIssue::body(
                    "/cadence",
                    "invalid_value",
                    "Interval cadence cannot set local_time or days_of_week.",
                ));
            }
            match interval_minutes {
                Some(value) if (MIN_INTERVAL_MINUTES..=MAX_INTERVAL_MINUTES).contains(&value) => {}
                Some(_) => issues.push(ValidationIssue::body(
                    "/interval_minutes",
                    "out_of_range",
                    format!("Must be between {MIN_INTERVAL_MINUTES} and {MAX_INTERVAL_MINUTES}."),
                )),
                None => issues.push(ValidationIssue::body(
                    "/interval_minutes",
                    "required",
                    "Interval cadence requires interval_minutes.",
                )),
            }
        }
        AutonomyCadence::Daily => {
            if !days_of_week.is_empty() || interval_minutes.is_some() {
                issues.push(ValidationIssue::body(
                    "/cadence",
                    "invalid_value",
                    "Daily cadence cannot set days_of_week or interval_minutes.",
                ));
            }
            match local_time {
                Some(value) if validate_hh_mm(value) => {}
                Some(_) => issues.push(ValidationIssue::body(
                    "/local_time",
                    "invalid_format",
                    "Must be HH:mm.",
                )),
                None => issues.push(ValidationIssue::body(
                    "/local_time",
                    "required",
                    "Daily cadence requires local_time.",
                )),
            }
        }
        AutonomyCadence::Weekly => {
            if interval_minutes.is_some() {
                issues.push(ValidationIssue::body(
                    "/interval_minutes",
                    "invalid_value",
                    "Weekly cadence cannot set interval_minutes.",
                ));
            }
            match local_time {
                Some(value) if validate_hh_mm(value) => {}
                Some(_) => issues.push(ValidationIssue::body(
                    "/local_time",
                    "invalid_format",
                    "Must be HH:mm.",
                )),
                None => issues.push(ValidationIssue::body(
                    "/local_time",
                    "required",
                    "Weekly cadence requires local_time.",
                )),
            }
            if days_of_week.is_empty()
                || days_of_week.iter().any(|day| !(1..=7).contains(day))
                || days_of_week.iter().collect::<BTreeSet<_>>().len() != days_of_week.len()
            {
                issues.push(ValidationIssue::body(
                    "/days_of_week",
                    "invalid_value",
                    "Must be unique ISO weekdays 1..=7.",
                ));
            }
        }
    }
}

async fn local_date_time_at(
    conn: &mut PgConnection,
    timezone: &str,
    at: OffsetDateTime,
) -> ApiResult<(Date, Time)> {
    let row = sqlx::query(
        "SELECT to_char($1 AT TIME ZONE $2, 'YYYY-MM-DD') AS local_date, \
                to_char($1 AT TIME ZONE $2, 'HH24:MI:SS') AS local_time",
    )
    .bind(at)
    .bind(timezone)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let date_text: String = row
        .try_get("local_date")
        .map_err(|_| ApiError::internal_error())?;
    let time_text: String = row
        .try_get("local_time")
        .map_err(|_| ApiError::internal_error())?;
    let date = parse_date(&date_text).ok_or_else(ApiError::internal_error)?;
    let time = parse_time(&time_text).ok_or_else(ApiError::internal_error)?;
    Ok((date, time))
}

fn parse_date(value: &str) -> Option<Date> {
    let parts: Vec<&str> = value.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let year = parts[0].parse::<i32>().ok()?;
    let month = parts[1].parse::<u8>().ok()?;
    let day = parts[2].parse::<u8>().ok()?;
    let month = time::Month::try_from(month).ok()?;
    Date::from_calendar_date(year, month, day).ok()
}

fn parse_time(value: &str) -> Option<Time> {
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() < 2 {
        return None;
    }
    let hour = parts[0].parse::<u8>().ok()?;
    let minute = parts[1].parse::<u8>().ok()?;
    let second = parts
        .get(2)
        .and_then(|value| value.parse::<u8>().ok())
        .unwrap_or(0);
    Time::from_hms(hour, minute, second).ok()
}

async fn resolve_local_to_utc(
    conn: &mut PgConnection,
    timezone: &str,
    local: PrimitiveDateTime,
) -> ApiResult<(OffsetDateTime, String, String)> {
    let row = sqlx::query(
        "SELECT utc_instant, to_char(effective_local, 'YYYY-MM-DD HH24:MI:SS') AS effective_local, \
                adjustment \
         FROM atrium_resolve_local($1, $2)",
    )
    .bind(timezone)
    .bind(local)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let instant: OffsetDateTime = row
        .try_get("utc_instant")
        .map_err(|_| ApiError::internal_error())?;
    let effective_local: String = row
        .try_get("effective_local")
        .map_err(|_| ApiError::internal_error())?;
    let adjustment: String = row
        .try_get("adjustment")
        .map_err(|_| ApiError::internal_error())?;
    Ok((instant, effective_local, adjustment))
}

fn format_local_iso_with_offset(local_date: Date, local_time: Time, offset_minutes: i32) -> String {
    let sign = if offset_minutes < 0 { '-' } else { '+' };
    let abs = offset_minutes.abs();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{sign}{:02}:{:02}",
        local_date.year(),
        u8::from(local_date.month()),
        local_date.day(),
        local_time.hour(),
        local_time.minute(),
        local_time.second(),
        abs / 60,
        abs % 60
    )
}

async fn offset_minutes_at(
    conn: &mut PgConnection,
    timezone: &str,
    utc: OffsetDateTime,
) -> ApiResult<i32> {
    let seconds: i64 = sqlx::query_scalar(
        "SELECT extract(epoch FROM (($1 AT TIME ZONE $2) - ($1 AT TIME ZONE 'UTC')))::bigint",
    )
    .bind(utc)
    .bind(timezone)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    Ok(i32::try_from(seconds / 60).unwrap_or(0))
}

async fn resolve_schedule_local(
    conn: &mut PgConnection,
    timezone: &str,
    local_date: Date,
    local_time: Time,
) -> ApiResult<(OffsetDateTime, String, String)> {
    let local = PrimitiveDateTime::new(local_date, local_time);
    resolve_local_to_utc(conn, timezone, local).await
}

/// Computes the next occurrence strictly after (or equal when allowed) `after`.
#[allow(clippy::too_many_arguments)]
async fn compute_next_occurrence(
    conn: &mut PgConnection,
    cadence: AutonomyCadence,
    timezone: &str,
    starts_at: OffsetDateTime,
    local_time: Option<&str>,
    days_of_week: &[u8],
    interval_minutes: Option<u32>,
    ends_at: Option<OffsetDateTime>,
    after: OffsetDateTime,
    include_equal: bool,
) -> ApiResult<Option<(OffsetDateTime, i32)>> {
    let comparison = |candidate: OffsetDateTime| -> bool {
        if include_equal {
            candidate >= after
        } else {
            candidate > after
        }
    };
    let result = match cadence {
        AutonomyCadence::Once => {
            if comparison(starts_at) {
                Some(starts_at)
            } else {
                None
            }
        }
        AutonomyCadence::Interval => {
            let step = i64::from(interval_minutes.unwrap_or(15)) * 60_000;
            let start_ms = i64::try_from(starts_at.unix_timestamp_nanos() / 1_000_000)
                .map_err(|_| ApiError::internal_error())?;
            let after_ms = i64::try_from(after.unix_timestamp_nanos() / 1_000_000)
                .map_err(|_| ApiError::internal_error())?;
            let mut steps = if start_ms >= after_ms {
                0
            } else {
                (after_ms - start_ms) / step
            };
            let mut candidate_ms = start_ms.saturating_add(steps.saturating_mul(step));
            let mut candidate =
                OffsetDateTime::from_unix_timestamp_nanos(i128::from(candidate_ms) * 1_000_000)
                    .map_err(|_| ApiError::internal_error())?;
            if !comparison(candidate) {
                steps = steps.saturating_add(1);
                candidate_ms = start_ms.saturating_add(steps.saturating_mul(step));
                candidate =
                    OffsetDateTime::from_unix_timestamp_nanos(i128::from(candidate_ms) * 1_000_000)
                        .map_err(|_| ApiError::internal_error())?;
            }
            Some(candidate)
        }
        AutonomyCadence::Daily | AutonomyCadence::Weekly => {
            let time =
                parse_time(local_time.unwrap_or("09:00")).ok_or_else(ApiError::internal_error)?;
            let (mut date, _) = local_date_time_at(conn, timezone, after).await?;
            let mut found = None;
            for _ in 0..370 {
                let weekday = date.weekday().number_from_monday();
                let day_allowed =
                    cadence == AutonomyCadence::Daily || days_of_week.contains(&weekday);
                if day_allowed {
                    let (utc, _effective, _adjustment) =
                        resolve_schedule_local(conn, timezone, date, time).await?;
                    if utc >= starts_at && comparison(utc) {
                        found = Some(utc);
                        break;
                    }
                }
                let Some(next) = date.next_day() else {
                    break;
                };
                date = next;
            }
            found
        }
    };
    let Some(candidate) = result else {
        return Ok(None);
    };
    if let Some(ends_at) = ends_at
        && candidate > ends_at
    {
        return Ok(None);
    }
    let offset = offset_minutes_at(conn, timezone, candidate).await?;
    Ok(Some((candidate, offset)))
}

async fn compute_occurrence_details(
    conn: &mut PgConnection,
    schedule: &AutonomyScheduleRow,
    occurrence: OffsetDateTime,
) -> ApiResult<(String, String)> {
    let (local_date, local_time) = local_date_time_at(conn, &schedule.timezone, occurrence).await?;
    let offset = offset_minutes_at(conn, &schedule.timezone, occurrence).await?;
    let local_iso = format_local_iso_with_offset(local_date, local_time, offset);
    let adjustment = match schedule.cadence {
        AutonomyCadence::Daily | AutonomyCadence::Weekly => {
            if let Some(time_text) = schedule.local_time.as_deref()
                && let Some(time) = parse_time(time_text)
                && let Ok((resolved, effective, adjustment)) =
                    resolve_schedule_local(conn, &schedule.timezone, local_date, time).await
            {
                if adjustment == "gap_shift_forward" && resolved == occurrence {
                    let (eff_date, eff_time) =
                        local_date_time_at(conn, &schedule.timezone, resolved).await?;
                    let _ = effective;
                    let offset_eff = offset_minutes_at(conn, &schedule.timezone, resolved).await?;
                    return Ok((
                        format_local_iso_with_offset(eff_date, eff_time, offset_eff),
                        adjustment,
                    ));
                }
                if adjustment == "overlap_first" {
                    return Ok((local_iso, adjustment));
                }
            }
            "none".to_owned()
        }
        _ => "none".to_owned(),
    };
    Ok((local_iso, adjustment))
}

async fn insert_decision(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    schedule_id: Option<Uuid>,
    session_id: Option<Uuid>,
    proposal_id: Option<Uuid>,
    kind: &str,
    actor: &str,
    actor_account_id: Option<Uuid>,
    feedback: Option<&str>,
    payload: Value,
    idempotency_key: String,
    now: OffsetDateTime,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO autonomy_decisions \
         (id, project_id, schedule_id, session_id, proposal_id, kind, actor, actor_account_id, \
          feedback, payload, idempotency_key, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) \
         ON CONFLICT (idempotency_key) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(project_id)
    .bind(schedule_id)
    .bind(session_id)
    .bind(proposal_id)
    .bind(kind)
    .bind(actor)
    .bind(actor_account_id)
    .bind(feedback)
    .bind(payload)
    .bind(idempotency_key)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

async fn append_autonomy_event(
    tx: &mut Transaction<'_, Postgres>,
    event_type: &str,
    project_id: Uuid,
    actor: QueueActor,
    payload: Value,
    resource_kind: &str,
    resource_id: Uuid,
    revision: Option<u64>,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let event = NewEvent::new(event_type, Some(project_id), actor, payload, now).with_resource(
        resource_kind,
        resource_id.to_string(),
        revision,
    );
    append_event_in_tx(tx, &event)
        .await
        .map_err(ApiError::from)?;
    Ok(())
}

async fn record_autonomy_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: QueueActor,
    action: &str,
    project_id: Uuid,
    target_kind: &str,
    target_id: Uuid,
    metadata: Value,
) -> ApiResult<()> {
    record_audit_in_tx(
        tx,
        actor,
        action,
        Some(project_id),
        target_kind,
        target_id,
        metadata,
    )
    .await
    .map_err(ApiError::from)
}

async fn project_review_policy(conn: &mut PgConnection, project_id: Uuid) -> ApiResult<String> {
    let row = sqlx::query(
        "SELECT review_policy, status FROM projects WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(project_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(ApiError::not_found());
    };
    Ok(row
        .try_get("review_policy")
        .map_err(|_| ApiError::internal_error())?)
}

fn ensure_human_review_policy(policy: &str) -> ApiResult<()> {
    if policy != "human_approval" {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            HUMAN_REVIEW_REQUIRED_MESSAGE,
        ));
    }
    Ok(())
}

/// Creates a schedule for a project. The caller must have authorized and locked the project.
pub async fn create_schedule_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    account_id: Option<Uuid>,
    request: &CreateAutonomyScheduleRequest,
    now: OffsetDateTime,
) -> ApiResult<AutonomyScheduleRow> {
    let starts_at = datetime_from_timestamp(request.starts_at)?;
    let ends_at = request.ends_at.map(datetime_from_timestamp).transpose()?;
    let days = request.days_of_week.clone().unwrap_or_default();
    let max_proposals = request.max_proposals.unwrap_or(3);
    let mut issues = Vec::new();
    validate_schedule_config(
        &request.name,
        request.cadence,
        starts_at,
        request.local_time.as_deref(),
        &days,
        request.interval_minutes,
        request.duration_minutes,
        request.budget_cap_micros,
        max_proposals,
        ends_at,
        request.max_occurrences,
        &mut issues,
    );
    if !issues.is_empty() {
        return Err(body_validation_failed(issues));
    }
    validate_timezone(tx.as_mut(), &request.timezone).await?;
    let policy = project_review_policy(tx.as_mut(), project_id).await?;
    let enabled = request.enabled.unwrap_or(false);
    if enabled {
        ensure_human_review_policy(&policy)?;
    }
    let id = Uuid::now_v7();
    let initial_state = if enabled {
        AutonomyScheduleState::Enabled
    } else {
        AutonomyScheduleState::Draft
    };
    let next_occurrence = if enabled {
        let row = AutonomyScheduleRow {
            id,
            project_id,
            name: request.name.trim().to_owned(),
            state: initial_state,
            cadence: request.cadence,
            timezone: request.timezone.clone(),
            starts_at,
            local_time: request.local_time.clone(),
            days_of_week: days.clone(),
            interval_minutes: request.interval_minutes,
            duration_minutes: request.duration_minutes,
            budget_cap_micros: request.budget_cap_micros,
            max_proposals,
            ends_at,
            max_occurrences: request.max_occurrences,
            occurrence_count: 0,
            consecutive_skipped: 0,
            next_occurrence_at: None,
            revision: 1,
            created_by: account_id,
            updated_by: "human".to_owned(),
            created_at: now,
            updated_at: now,
        };
        compute_next_occurrence(
            tx.as_mut(),
            row.cadence,
            &row.timezone,
            row.starts_at,
            row.local_time.as_deref(),
            &row.days_of_week,
            row.interval_minutes,
            row.ends_at,
            now,
            true,
        )
        .await?
        .map(|(instant, _)| instant)
    } else {
        None
    };
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO autonomy_schedules ({SCHEDULE_COLUMNS}) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, 0, 0, $16, \
                 1, $17, 'human', $18, $18)"
    )))
    .bind(id)
    .bind(project_id)
    .bind(request.name.trim())
    .bind(initial_state.as_str())
    .bind(request.cadence.as_str())
    .bind(&request.timezone)
    .bind(starts_at)
    .bind(request.local_time.as_deref())
    .bind(serde_json::to_value(&days).map_err(|_| ApiError::internal_error())?)
    .bind(request.interval_minutes.map(|value| i64::from(value)))
    .bind(i64::from(request.duration_minutes))
    .bind(i64::try_from(request.budget_cap_micros).map_err(|_| ApiError::internal_error())?)
    .bind(i64::from(max_proposals))
    .bind(ends_at)
    .bind(request.max_occurrences.map(i64::from))
    .bind(next_occurrence)
    .bind(account_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let row = fetch_schedule(tx.as_mut(), project_id, id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    insert_decision(
        tx,
        project_id,
        Some(id),
        None,
        None,
        "schedule.created",
        "human",
        account_id,
        None,
        json!({
            "state": row.state.as_str(),
            "next_occurrence_at": row
                .next_occurrence_at
                .map(timestamp_from_datetime)
                .transpose()?,
        }),
        format!("autonomy:decision:schedule.created:{id}"),
        now,
    )
    .await?;
    record_autonomy_audit(
        tx,
        account_id.map_or(QueueActor::System, QueueActor::User),
        "autonomy.schedule.created",
        project_id,
        "autonomy_schedule",
        id,
        json!({ "name": row.name, "cadence": row.cadence.as_str(), "state": row.state.as_str() }),
    )
    .await?;
    if enabled {
        insert_decision(
            tx,
            project_id,
            Some(id),
            None,
            None,
            "schedule.enabled",
            "human",
            account_id,
            None,
            json!({ "state": "enabled" }),
            format!("autonomy:decision:schedule.enabled:{id}:{now:?}"),
            now,
        )
        .await?;
    }
    append_autonomy_event(
        tx,
        "autonomy.schedule.created",
        project_id,
        account_id.map_or(QueueActor::System, QueueActor::User),
        json!({ "schedule_id": id, "state": row.state.as_str(), "cadence": row.cadence.as_str() }),
        "autonomy_schedule",
        id,
        Some(row.revision),
        now,
    )
    .await?;
    Ok(row)
}

/// Updates a schedule in `draft`/`enabled`/`paused` states with optimistic revision checking.
pub async fn update_schedule_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    schedule_id: Uuid,
    account_id: Option<Uuid>,
    expected_revision: Option<u64>,
    if_match: Option<u64>,
    request: &UpdateAutonomyScheduleRequest,
    now: OffsetDateTime,
) -> ApiResult<AutonomyScheduleRow> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SCHEDULE_COLUMNS} FROM autonomy_schedules \
         WHERE project_id = $1 AND id = $2 FOR UPDATE"
    )))
    .bind(project_id)
    .bind(schedule_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(ApiError::not_found());
    };
    let current = map_schedule_row(&row)?;
    if expected_revision.is_some_and(|value| value != current.revision)
        || if_match.is_some_and(|value| value != current.revision)
    {
        return Err(ApiError::new(
            ErrorCode::RevisionConflict,
            "Resource revision does not match.",
        )
        .with_details(json!({ "revision": current.revision })));
    }
    if matches!(
        current.state,
        AutonomyScheduleState::Completed | AutonomyScheduleState::Cancelled
    ) {
        return Err(conflict_error(
            "Completed or cancelled schedules cannot be edited.",
        ));
    }
    let has_mutation = request.name.is_some()
        || request.timezone.is_some()
        || request.starts_at.is_some()
        || request.local_time.is_some()
        || request.days_of_week.is_some()
        || request.interval_minutes.is_some()
        || request.duration_minutes.is_some()
        || request.budget_cap_micros.is_some()
        || request.max_proposals.is_some()
        || request.ends_at.is_some()
        || request.max_occurrences.is_some();
    if !has_mutation {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "",
            "required",
            "At least one mutable field must be provided.",
        )]));
    }
    let name = request
        .name
        .as_deref()
        .map_or_else(|| current.name.clone(), |value| value.trim().to_owned());
    let timezone = request
        .timezone
        .clone()
        .unwrap_or_else(|| current.timezone.clone());
    let starts_at = match request.starts_at {
        Some(value) => datetime_from_timestamp(value)?,
        None => current.starts_at,
    };
    let local_time = match &request.local_time {
        Some(value) => value.clone(),
        None => current.local_time.clone(),
    };
    let days = request
        .days_of_week
        .clone()
        .unwrap_or_else(|| current.days_of_week.clone());
    let interval_minutes = match request.interval_minutes {
        Some(value) => value,
        None => current.interval_minutes,
    };
    let duration_minutes = request.duration_minutes.unwrap_or(current.duration_minutes);
    let budget_cap_micros = request
        .budget_cap_micros
        .unwrap_or(current.budget_cap_micros);
    let max_proposals = request.max_proposals.unwrap_or(current.max_proposals);
    let ends_at = match request.ends_at {
        Some(value) => value.map(datetime_from_timestamp).transpose()?,
        None => current.ends_at,
    };
    let max_occurrences = match request.max_occurrences {
        Some(value) => value,
        None => current.max_occurrences,
    };
    let mut issues = Vec::new();
    validate_schedule_config(
        &name,
        current.cadence,
        starts_at,
        local_time.as_deref(),
        &days,
        interval_minutes,
        duration_minutes,
        budget_cap_micros,
        max_proposals,
        ends_at,
        max_occurrences,
        &mut issues,
    );
    if !issues.is_empty() {
        return Err(body_validation_failed(issues));
    }
    if timezone != current.timezone {
        validate_timezone(tx.as_mut(), &timezone).await?;
    }
    if current.state == AutonomyScheduleState::Enabled {
        ensure_human_review_policy(&project_review_policy(tx.as_mut(), project_id).await?)?;
    }
    let mut next_occurrence = current.next_occurrence_at;
    if current.state == AutonomyScheduleState::Enabled {
        let probe = AutonomyScheduleRow {
            cadence: current.cadence,
            timezone: timezone.clone(),
            starts_at,
            local_time: local_time.clone(),
            days_of_week: days.clone(),
            interval_minutes,
            ends_at,
            ..current.clone()
        };
        next_occurrence = compute_next_occurrence(
            tx.as_mut(),
            probe.cadence,
            &probe.timezone,
            probe.starts_at,
            probe.local_time.as_deref(),
            &probe.days_of_week,
            probe.interval_minutes,
            probe.ends_at,
            now,
            false,
        )
        .await?
        .map(|(instant, _)| instant);
    }
    let new_revision = current.revision.saturating_add(1);
    sqlx::query(
        "UPDATE autonomy_schedules SET name = $3, timezone = $4, starts_at = $5, \
         local_time = $6, days_of_week = $7, interval_minutes = $8, duration_minutes = $9, \
         budget_cap_micros = $10, max_proposals = $11, ends_at = $12, max_occurrences = $13, \
         next_occurrence_at = $14, revision = $15, updated_by = 'human', updated_at = $16 \
         WHERE project_id = $1 AND id = $2 AND revision = $17",
    )
    .bind(project_id)
    .bind(schedule_id)
    .bind(&name)
    .bind(&timezone)
    .bind(starts_at)
    .bind(local_time.as_deref())
    .bind(serde_json::to_value(&days).map_err(|_| ApiError::internal_error())?)
    .bind(interval_minutes.map(i64::from))
    .bind(i64::from(duration_minutes))
    .bind(i64::try_from(budget_cap_micros).map_err(|_| ApiError::internal_error())?)
    .bind(i64::from(max_proposals))
    .bind(ends_at)
    .bind(max_occurrences.map(i64::from))
    .bind(next_occurrence)
    .bind(i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?)
    .bind(now)
    .bind(i64::try_from(current.revision).map_err(|_| ApiError::internal_error())?)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let updated = fetch_schedule(tx.as_mut(), project_id, schedule_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    insert_decision(
        tx,
        project_id,
        Some(schedule_id),
        None,
        None,
        "schedule.updated",
        "human",
        account_id,
        None,
        json!({ "revision": updated.revision }),
        format!(
            "autonomy:decision:schedule.updated:{schedule_id}:r{}",
            updated.revision
        ),
        now,
    )
    .await?;
    record_autonomy_audit(
        tx,
        account_id.map_or(QueueActor::System, QueueActor::User),
        "autonomy.schedule.updated",
        project_id,
        "autonomy_schedule",
        schedule_id,
        json!({ "revision": updated.revision, "state": updated.state.as_str() }),
    )
    .await?;
    Ok(updated)
}

/// Applies a schedule action (`enable`/`pause`/`resume`/`cancel`) with optimistic revision.
pub async fn schedule_action_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    schedule_id: Uuid,
    account_id: Option<Uuid>,
    action: &str,
    expected_revision: Option<u64>,
    if_match: Option<u64>,
    now: OffsetDateTime,
) -> ApiResult<AutonomyScheduleRow> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SCHEDULE_COLUMNS} FROM autonomy_schedules \
         WHERE project_id = $1 AND id = $2 FOR UPDATE"
    )))
    .bind(project_id)
    .bind(schedule_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(ApiError::not_found());
    };
    let current = map_schedule_row(&row)?;
    if expected_revision.is_some_and(|value| value != current.revision)
        || if_match.is_some_and(|value| value != current.revision)
    {
        return Err(ApiError::new(
            ErrorCode::RevisionConflict,
            "Resource revision does not match.",
        )
        .with_details(json!({ "revision": current.revision })));
    }
    let project_policy = project_review_policy(tx.as_mut(), project_id).await?;
    let (new_state, decision_kind) = match action {
        "enable" => {
            if current.state != AutonomyScheduleState::Draft
                && current.state != AutonomyScheduleState::Paused
            {
                return Err(conflict_error(
                    "Only draft or paused schedules can be enabled.",
                ));
            }
            ensure_human_review_policy(&project_policy)?;
            (AutonomyScheduleState::Enabled, "schedule.enabled")
        }
        "resume" => {
            if current.state != AutonomyScheduleState::Paused {
                return Err(conflict_error("Only paused schedules can be resumed."));
            }
            ensure_human_review_policy(&project_policy)?;
            (AutonomyScheduleState::Enabled, "schedule.resumed")
        }
        "pause" => {
            if current.state != AutonomyScheduleState::Enabled {
                if current.state == AutonomyScheduleState::Paused {
                    return Ok(current);
                }
                return Err(conflict_error("Only enabled schedules can be paused."));
            }
            (AutonomyScheduleState::Paused, "schedule.paused")
        }
        "cancel" => {
            if matches!(
                current.state,
                AutonomyScheduleState::Cancelled | AutonomyScheduleState::Completed
            ) {
                return Ok(current);
            }
            (AutonomyScheduleState::Cancelled, "schedule.cancelled")
        }
        _ => return Err(ApiError::not_found()),
    };
    let next_occurrence = if new_state == AutonomyScheduleState::Enabled {
        if current.cadence == AutonomyCadence::Once && current.occurrence_count > 0 {
            None
        } else {
            compute_next_occurrence(
                tx.as_mut(),
                current.cadence,
                &current.timezone,
                current.starts_at,
                current.local_time.as_deref(),
                &current.days_of_week,
                current.interval_minutes,
                current.ends_at,
                now,
                action == "enable" && current.cadence == AutonomyCadence::Once,
            )
            .await?
            .map(|(instant, _)| instant)
        }
    } else {
        None
    };
    let new_revision = current.revision.saturating_add(1);
    sqlx::query(
        "UPDATE autonomy_schedules SET state = $3, next_occurrence_at = $4, \
         consecutive_skipped = CASE WHEN $3 = 'enabled' THEN 0 ELSE consecutive_skipped END, \
         revision = $5, updated_by = 'human', updated_at = $6 \
         WHERE project_id = $1 AND id = $2 AND revision = $7",
    )
    .bind(project_id)
    .bind(schedule_id)
    .bind(new_state.as_str())
    .bind(next_occurrence)
    .bind(i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?)
    .bind(now)
    .bind(i64::try_from(current.revision).map_err(|_| ApiError::internal_error())?)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let updated = fetch_schedule(tx.as_mut(), project_id, schedule_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    insert_decision(
        tx,
        project_id,
        Some(schedule_id),
        None,
        None,
        decision_kind,
        "human",
        account_id,
        None,
        json!({
            "previous_state": current.state.as_str(),
            "state": updated.state.as_str(),
            "next_occurrence_at": updated
                .next_occurrence_at
                .map(timestamp_from_datetime)
                .transpose()?,
        }),
        format!(
            "autonomy:decision:{decision_kind}:{schedule_id}:r{}",
            updated.revision
        ),
        now,
    )
    .await?;
    record_autonomy_audit(
        tx,
        account_id.map_or(QueueActor::System, QueueActor::User),
        &format!("autonomy.{decision_kind}"),
        project_id,
        "autonomy_schedule",
        schedule_id,
        json!({ "revision": updated.revision, "state": updated.state.as_str() }),
    )
    .await?;
    append_autonomy_event(
        tx,
        &format!("autonomy.{decision_kind}"),
        project_id,
        account_id.map_or(QueueActor::System, QueueActor::User),
        json!({ "schedule_id": schedule_id, "state": updated.state.as_str() }),
        "autonomy_schedule",
        schedule_id,
        Some(updated.revision),
        now,
    )
    .await?;
    Ok(updated)
}

/// Human stop of an active session: transitions to `stopped`, finalizes a report.
pub async fn stop_session_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    session_id: Uuid,
    account_id: Uuid,
    detail: Option<&str>,
    now: OffsetDateTime,
) -> ApiResult<AutonomySessionRow> {
    let sql = format!(
        "SELECT {SESSION_COLUMNS} FROM autonomy_sessions \
         WHERE project_id = $1 AND id = $2 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(session_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(ApiError::not_found());
    };
    let session = map_session_row(&row)?;
    if is_terminal_state(&session.state) {
        return Ok(session);
    }
    let bounded_detail = detail
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            let redacted = crate::audit::redact_log_message(value);
            atrium_core::redaction::bound_text(&redacted, 2000)
        });
    let session = finalize_session_in_tx(
        tx,
        &session,
        "stopped",
        "human_stopped",
        bounded_detail.as_deref(),
        "stop",
        now,
        Some(account_id),
        None,
    )
    .await?;
    insert_decision(
        tx,
        project_id,
        Some(session.schedule_id),
        Some(session.id),
        None,
        "session.stopped",
        "human",
        Some(account_id),
        bounded_detail.as_deref(),
        json!({ "state": session.state }),
        format!("autonomy:decision:session.stopped:{}", session.id),
        now,
    )
    .await?;
    record_autonomy_audit(
        tx,
        QueueActor::User(account_id),
        "autonomy.session.stopped",
        project_id,
        "autonomy_session",
        session_id,
        json!({ "state": session.state, "reason": "human_stopped" }),
    )
    .await?;
    append_autonomy_event(
        tx,
        "autonomy.session_stopped",
        project_id,
        QueueActor::User(account_id),
        json!({ "session_id": session.id, "state": session.state, "stop_reason": "human_stopped" }),
        "autonomy_session",
        session.id,
        None,
        now,
    )
    .await?;
    Ok(session)
}

fn is_terminal_state(state: &str) -> bool {
    matches!(
        state,
        "completed" | "stopped" | "failed" | "skipped" | "cancelled" | "expired"
    )
}

/// Marks a session report reviewed (idempotent; updates review metadata only).
pub async fn mark_report_reviewed_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    session_id: Uuid,
    account_id: Uuid,
    note: Option<&str>,
    now: OffsetDateTime,
) -> ApiResult<AutonomyReportRow> {
    review_report_version_in_tx(tx, project_id, session_id, account_id, None, note, now).await
}

pub(super) async fn review_report_version_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    session_id: Uuid,
    account_id: Uuid,
    expected_version: Option<u32>,
    note: Option<&str>,
    now: OffsetDateTime,
) -> ApiResult<AutonomyReportRow> {
    // Regeneration locks the same session before inserting a new version.
    // Read latest in a separate statement after any concurrent insert commits.
    sqlx::query("SELECT id FROM autonomy_sessions WHERE project_id = $1 AND id = $2 FOR UPDATE")
        .bind(project_id)
        .bind(session_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(ApiError::not_found)?;
    let sql = format!(
        "SELECT {REPORT_COLUMNS} FROM autonomy_reports \
         WHERE project_id = $1 AND session_id = $2 ORDER BY version DESC LIMIT 1 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(session_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(ApiError::not_found());
    };
    let report = map_report_row(&row)?;
    if expected_version.is_some_and(|version| version != report.version) {
        return Err(conflict_error(
            "Report version changed. Reload before reviewing.",
        ));
    }
    if report.reviewed_at.is_some() {
        return Ok(report);
    }
    let bounded_note = note
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            let redacted = crate::audit::redact_log_message(value);
            atrium_core::redaction::bound_text(&redacted, 1000)
        });
    sqlx::query(
        "UPDATE autonomy_reports SET reviewed_at = $3, reviewed_by = $4, review_note = $5 \
         WHERE id = $1 AND project_id = $2 AND reviewed_at IS NULL",
    )
    .bind(report.id)
    .bind(project_id)
    .bind(now)
    .bind(account_id)
    .bind(bounded_note.as_deref())
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    insert_decision(
        tx,
        project_id,
        None,
        Some(session_id),
        None,
        "report.reviewed",
        "human",
        Some(account_id),
        bounded_note.as_deref(),
        json!({ "report_id": report.id, "version": report.version }),
        format!("autonomy:decision:report.reviewed:{}", report.id),
        now,
    )
    .await?;
    record_autonomy_audit(
        tx,
        QueueActor::User(account_id),
        "autonomy.report.reviewed",
        project_id,
        "autonomy_report",
        report.id,
        json!({ "session_id": session_id, "version": report.version }),
    )
    .await?;
    let reload = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {REPORT_COLUMNS} FROM autonomy_reports WHERE id = $1"
    )))
    .bind(report.id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    map_report_row(&reload)
}

/// Approves a proposal, creating a real Backlog task via the shared task creation helper.
/// Repeated approval returns the same task id (idempotent).
pub async fn approve_proposal_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    proposal_id: Uuid,
    account_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<AutonomyProposalRow> {
    let sql = format!(
        "SELECT {PROPOSAL_COLUMNS} FROM autonomy_proposals \
         WHERE project_id = $1 AND id = $2 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(proposal_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(ApiError::not_found());
    };
    let proposal = map_proposal_row(&row)?;
    if proposal.state == "promoted" {
        return Ok(proposal);
    }
    if proposal.state != "proposed" {
        return Err(conflict_error("Proposal has already been decided."));
    }
    let session_schedule_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT schedule_id FROM autonomy_sessions WHERE id = $1 AND project_id = $2",
    )
    .bind(proposal.session_id)
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let autonomy_scope = session_schedule_id.map(|schedule_id| format!("autonomy:{schedule_id}"));
    let mut description = proposal.description.clone();
    if !proposal.rationale.is_empty() {
        if !description.is_empty() {
            description.push_str("\n\n");
        }
        description.push_str("Rationale: ");
        description.push_str(&proposal.rationale);
    }
    let acceptance =
        (!proposal.acceptance_criteria.is_empty()).then(|| proposal.acceptance_criteria.clone());
    let task = create_task_in_tx(
        tx,
        &CreateTaskInput {
            project_id,
            parent_id: None,
            team_id: None,
            required_capabilities: Vec::new(),
            title: proposal.title.clone(),
            description: Some(description),
            kind: atrium_core::TaskKind::Implementation,
            priority: i32::try_from(proposal.priority).unwrap_or(3),
            role_key: proposal.role_key.clone(),
            acceptance_criteria: acceptance,
            retry_guidance: None,
            actor: QueueActor::User(account_id),
            now,
        },
    )
    .await
    .map_err(ApiError::from)?;
    sqlx::query(
        "UPDATE tasks SET autonomy_session_id = $3, autonomy_proposal_id = $4, \
         autonomy_scope = $5, revision = revision + 1, updated_at = $6 \
         WHERE id = $1 AND project_id = $2",
    )
    .bind(task.id)
    .bind(project_id)
    .bind(proposal.session_id)
    .bind(proposal_id)
    .bind(autonomy_scope.as_deref())
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    sqlx::query(
        "UPDATE autonomy_proposals SET state = 'promoted', task_id = $3, decided_by = $4, \
         decided_at = $5, updated_at = $5 WHERE id = $1 AND project_id = $2",
    )
    .bind(proposal_id)
    .bind(project_id)
    .bind(task.id)
    .bind(account_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    insert_decision(
        tx,
        project_id,
        None,
        Some(proposal.session_id),
        Some(proposal_id),
        "proposal.approved",
        "human",
        Some(account_id),
        None,
        json!({
            "previous_state": "proposed",
            "state": "promoted",
            "task_id": task.id,
            "session_id": proposal.session_id,
            "autonomy_scope": autonomy_scope,
        }),
        format!("autonomy:decision:proposal.approved:{proposal_id}"),
        now,
    )
    .await?;
    record_autonomy_audit(
        tx,
        QueueActor::User(account_id),
        "autonomy.proposal.approved",
        project_id,
        "autonomy_proposal",
        proposal_id,
        json!({
            "task_id": task.id,
            "session_id": proposal.session_id,
            "autonomy_scope": autonomy_scope,
        }),
    )
    .await?;
    append_autonomy_event(
        tx,
        "autonomy.proposal_approved",
        project_id,
        QueueActor::User(account_id),
        json!({
            "proposal_id": proposal_id,
            "session_id": proposal.session_id,
            "task_id": task.id,
            "autonomy_scope": autonomy_scope,
        }),
        "autonomy_proposal",
        proposal_id,
        None,
        now,
    )
    .await?;
    fetch_proposal(tx.as_mut(), project_id, proposal_id)
        .await?
        .ok_or_else(ApiError::internal_error)
}

/// Rejects a proposal with required human feedback.
pub async fn reject_proposal_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    proposal_id: Uuid,
    account_id: Uuid,
    feedback: &str,
    now: OffsetDateTime,
) -> ApiResult<AutonomyProposalRow> {
    let trimmed = feedback.trim();
    if trimmed.is_empty() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/feedback",
            "required",
            "Rejection feedback is required.",
        )]));
    }
    if trimmed.chars().count() > 4000 {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/feedback",
            "too_long",
            "Must be at most 4000 characters.",
        )]));
    }
    let redacted = crate::audit::redact_log_message(trimmed);
    let bounded = atrium_core::redaction::bound_text(&redacted, 4000);
    let bounded = bounded.trim().to_owned();
    if bounded.is_empty() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/feedback",
            "required",
            "Rejection feedback is required.",
        )]));
    }
    let sql = format!(
        "SELECT {PROPOSAL_COLUMNS} FROM autonomy_proposals \
         WHERE project_id = $1 AND id = $2 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(proposal_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(ApiError::not_found());
    };
    let proposal = map_proposal_row(&row)?;
    if proposal.state == "rejected" {
        return Ok(proposal);
    }
    if proposal.state != "proposed" {
        return Err(conflict_error("Proposal has already been decided."));
    }
    sqlx::query(
        "UPDATE autonomy_proposals SET state = 'rejected', feedback = $3, decided_by = $4, \
         decided_at = $5, updated_at = $5 WHERE id = $1 AND project_id = $2",
    )
    .bind(proposal_id)
    .bind(project_id)
    .bind(&bounded)
    .bind(account_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    insert_decision(
        tx,
        project_id,
        None,
        Some(proposal.session_id),
        Some(proposal_id),
        "proposal.rejected",
        "human",
        Some(account_id),
        Some(&bounded),
        json!({ "previous_state": "proposed", "state": "rejected" }),
        format!("autonomy:decision:proposal.rejected:{proposal_id}"),
        now,
    )
    .await?;
    record_autonomy_audit(
        tx,
        QueueActor::User(account_id),
        "autonomy.proposal.rejected",
        project_id,
        "autonomy_proposal",
        proposal_id,
        json!({ "session_id": proposal.session_id }),
    )
    .await?;
    append_autonomy_event(
        tx,
        "autonomy.proposal_rejected",
        project_id,
        QueueActor::User(account_id),
        json!({ "proposal_id": proposal_id, "session_id": proposal.session_id }),
        "autonomy_proposal",
        proposal_id,
        None,
        now,
    )
    .await?;
    fetch_proposal(tx.as_mut(), project_id, proposal_id)
        .await?
        .ok_or_else(ApiError::internal_error)
}

/// Loads the feature review cards for one autonomy session.
///
/// Each card joins the autonomy-linked task to its latest run, latest reviewer-agent decision
/// and latest human decision. The latest card state is always re-read from persisted rows; there
/// is no optimistic UI state. Returns an empty list when the session has no linked tasks (the
/// caller checks session existence).
pub async fn list_features_in_conn(
    conn: &mut PgConnection,
    project_id: Uuid,
    session_id: Uuid,
) -> ApiResult<Vec<AutonomyFeatureView>> {
    Ok(
        feature_page_in_conn(conn, project_id, session_id, None, 200)
            .await?
            .items,
    )
}

pub(super) async fn feature_page_in_conn(
    conn: &mut PgConnection,
    project_id: Uuid,
    session_id: Uuid,
    cursor: Option<&str>,
    limit: u32,
) -> ApiResult<FeaturePage> {
    let scope = format!("autonomy:features:{project_id}:{session_id}:created_at:asc");
    let after = cursor.map(|raw| decode_cursor(raw, &scope)).transpose()?;
    feature_cards(
        conn,
        project_id,
        session_id,
        FeatureSelection::Page {
            scope,
            after,
            limit,
        },
    )
    .await
}

enum FeatureSelection {
    Task(Uuid),
    Page {
        scope: String,
        after: Option<CursorPosition>,
        limit: u32,
    },
}

async fn decided_feature(
    conn: &mut PgConnection,
    project_id: Uuid,
    session_id: Uuid,
    task_id: Uuid,
) -> ApiResult<AutonomyFeatureView> {
    feature_cards(
        conn,
        project_id,
        session_id,
        FeatureSelection::Task(task_id),
    )
    .await?
    .items
    .pop()
    .ok_or_else(ApiError::internal_error)
}

async fn feature_cards(
    conn: &mut PgConnection,
    project_id: Uuid,
    session_id: Uuid,
    selection: FeatureSelection,
) -> ApiResult<FeaturePage> {
    let session_state: Option<String> =
        sqlx::query_scalar("SELECT state FROM autonomy_sessions WHERE project_id = $1 AND id = $2")
            .bind(project_id)
            .bind(session_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|error| database_error(&error))?;
    let Some(session_state) = session_state else {
        return Ok(FeaturePage::default());
    };
    let session_active = !is_terminal_state(&session_state);
    let mut tasks = sqlx::QueryBuilder::<Postgres>::new(
        "SELECT id, created_at, title, description, acceptance_criteria, status, autonomy_proposal_id \
         FROM tasks WHERE deleted_at IS NULL AND project_id = ",
    );
    tasks
        .push_bind(project_id)
        .push(" AND autonomy_session_id = ")
        .push_bind(session_id);
    match &selection {
        FeatureSelection::Task(id) => {
            tasks.push(" AND id = ").push_bind(*id);
        }
        FeatureSelection::Page { after, limit, .. } => {
            if let Some(position) = after {
                let created_at = datetime_from_micros(position.key)
                    .map_err(|_| ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."))?;
                tasks
                    .push(" AND (created_at, id) > (")
                    .push_bind(created_at)
                    .push(", ")
                    .push_bind(position.id)
                    .push(")");
            }
            tasks
                .push(" ORDER BY created_at ASC, id ASC LIMIT ")
                .push_bind(i64::from(*limit) + 1);
        }
    }
    let mut tasks = tasks
        .build()
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    if tasks.is_empty() {
        return Ok(FeaturePage::default());
    }
    let mut next_cursor = None;
    if let FeatureSelection::Page { scope, limit, .. } = selection
        && tasks.len() > limit as usize
    {
        tasks.truncate(limit as usize);
        let last = tasks.last().ok_or_else(ApiError::internal_error)?;
        let created_at = last.try_get("created_at").map_err(|e| database_error(&e))?;
        let id = last.try_get("id").map_err(|e| database_error(&e))?;
        next_cursor = Some(encode_cursor(
            &scope,
            CursorPosition {
                key: datetime_micros(created_at)?,
                id,
            },
        )?);
    }
    // Load only the latest attempt of each task on this session's page.
    // Use those same runs for the verification receipts and the decision links.
    let task_ids = tasks
        .iter()
        .map(|task| task.try_get::<Uuid, _>("id"))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| database_error(&error))?;
    let sql = format!(
        "SELECT latest.*, EXISTS (
             SELECT 1 FROM review_decisions WHERE run_id = latest.id AND source = 'human'
         ) AS has_human FROM (
             SELECT DISTINCT ON (task_id) {RUN_COLUMNS} FROM runs WHERE task_id = ANY($1)
             ORDER BY task_id, attempt_number DESC, created_at DESC, id DESC
         ) latest"
    );
    let run_rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&task_ids)
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    let runs = run_rows
        .iter()
        .map(map_run_row)
        .collect::<Result<Vec<_>, _>>()
        .map_err(ApiError::from)?;
    // Display only recent decisions, but enforce the same all-history guard as replay.
    let mut already_decided = BTreeSet::new();
    for (row, run) in run_rows.iter().zip(&runs) {
        if row.try_get("has_human").map_err(|e| database_error(&e))? {
            already_decided.insert(run.id);
        }
    }
    drop(run_rows);
    let mut projections = crate::runs::projection::page_results(
        &mut *conn,
        &runs,
        crate::queue::MAX_VERIFY_OUTPUT_CHARS,
    )
    .await
    .map_err(|error| database_error(&error))?;
    // Apply the shared history limit before filtering by source. Only the two
    // winning IDs per selected run need their feedback and findings loaded.
    let run_ids: Vec<_> = runs.iter().map(|run| run.id).collect();
    let mut reviewers = HashMap::new();
    let mut humans = HashMap::new();
    if !run_ids.is_empty() {
        let decisions = sqlx::query(
            "SELECT d.run_id, d.id, d.source, d.actor_account_id, d.verdict, d.feedback,
                    d.findings, d.created_at,
                    CASE WHEN d.source = 'human' THEN (
                        SELECT id FROM worker_commands
                        WHERE run_id = d.run_id AND kind = 'merge_run'
                        ORDER BY created_at DESC, id DESC LIMIT 1
                    ) END AS merge_command_id
             FROM unnest($1::uuid[]) AS selected(run_id)
             CROSS JOIN LATERAL (
                 SELECT DISTINCT ON (source) id
                 FROM (
                     SELECT id, source, created_at FROM review_decisions
                     WHERE run_id = selected.run_id
                     ORDER BY created_at DESC, id DESC LIMIT 50
                 ) recent
                 WHERE source IN ('human', 'reviewer_agent')
                 ORDER BY source, created_at DESC, id DESC
             ) latest
             JOIN review_decisions d ON d.id = latest.id",
        )
        .bind(&run_ids)
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
        for row in decisions {
            let run_id: Uuid = row
                .try_get("run_id")
                .map_err(|error| database_error(&error))?;
            match row
                .try_get::<&str, _>("source")
                .map_err(|error| database_error(&error))?
            {
                "human" => humans.insert(run_id, row),
                "reviewer_agent" => reviewers.insert(run_id, row),
                _ => continue,
            };
        }
    }
    let mut latest: HashMap<_, _> = runs.into_iter().map(|run| (run.task_id, run)).collect();
    let mut features = Vec::with_capacity(tasks.len());
    for (task, task_id) in tasks.iter().zip(task_ids) {
        let title: String = task
            .try_get("title")
            .map_err(|_| ApiError::internal_error())?;
        let description: String = task
            .try_get("description")
            .map_err(|_| ApiError::internal_error())?;
        let acceptance_criteria: Option<String> = task
            .try_get("acceptance_criteria")
            .map_err(|_| ApiError::internal_error())?;
        let status: String = task
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        let proposal_id: Option<Uuid> = task
            .try_get("autonomy_proposal_id")
            .map_err(|_| ApiError::internal_error())?;
        let mut view = AutonomyFeatureView {
            task_id,
            session_id,
            proposal_id,
            title,
            description: (!description.is_empty()).then_some(description),
            acceptance_criteria,
            status: status.clone(),
            run_id: None,
            run_status: None,
            attempt_number: None,
            branch_name: None,
            commit_sha: None,
            merge_commit: None,
            verify_command: None,
            verify_exit_code: None,
            verify_output: None,
            verify_timed_out: None,
            verify_duration_ms: None,
            verify_output_truncated: None,
            reviewer_verdict: None,
            reviewer_feedback: None,
            reviewer_findings: json!([]),
            decision: None,
            can_decide: false,
            can_request_changes: false,
        };
        if let Some(run) = latest.remove(&task_id) {
            let run_id = run.id;
            let run_status = run.status.as_str().to_owned();
            view.run_id = Some(run_id);
            view.run_status = Some(run_status.clone());
            view.attempt_number = Some(run.attempt_number);
            view.branch_name = run.branch_name;
            view.commit_sha = run.head_commit;
            view.merge_commit = run.merge_commit;
            if let Some(step) = projections.remove(&run_id).and_then(|view| view.verify) {
                view.verify_command = step.command;
                view.verify_exit_code = step.exit_code;
                view.verify_output = step.output;
                view.verify_timed_out = step.timed_out;
                view.verify_duration_ms = step.duration_ms;
                view.verify_output_truncated = step.output_truncated;
            }
            if let Some(reviewer) = reviewers.remove(&run_id) {
                view.reviewer_verdict = reviewer
                    .try_get("verdict")
                    .map_err(|_| ApiError::internal_error())?;
                view.reviewer_feedback = reviewer
                    .try_get("feedback")
                    .map_err(|_| ApiError::internal_error())?;
                view.reviewer_findings = reviewer
                    .try_get::<Value, _>("findings")
                    .map_err(|_| ApiError::internal_error())?;
            }
            let human = humans.get(&run_id);
            if let Some(human) = human {
                let merge_command_id: Option<Uuid> = human
                    .try_get("merge_command_id")
                    .map_err(|_| ApiError::internal_error())?;
                let verdict: String = human
                    .try_get("verdict")
                    .map_err(|_| ApiError::internal_error())?;
                let feedback: Option<String> = human
                    .try_get("feedback")
                    .map_err(|_| ApiError::internal_error())?;
                let created_at: OffsetDateTime = human
                    .try_get("created_at")
                    .map_err(|_| ApiError::internal_error())?;
                view.decision = Some(AutonomyFeatureDecisionView {
                    decision: match verdict.as_str() {
                        "approve" => "approve".to_owned(),
                        "reject" => "reject".to_owned(),
                        _ => "request_changes".to_owned(),
                    },
                    actor: "human".to_owned(),
                    actor_account_id: human
                        .try_get("actor_account_id")
                        .map_err(|_| ApiError::internal_error())?,
                    note: feedback,
                    review_decision_id: human
                        .try_get("id")
                        .map_err(|_| ApiError::internal_error())?,
                    task_status: status.clone(),
                    run_status: run_status.clone(),
                    merged: merge_command_id.is_some(),
                    merge_command_id,
                    next_run_command_id: None,
                    decided_at: timestamp_from_datetime(created_at)?,
                });
            }
            view.can_decide = status == "review"
                && run_status == "waiting_for_approval"
                && human.is_none()
                && !already_decided.contains(&run_id);
            view.can_request_changes = view.can_decide && session_active;
        }
        features.push(view);
    }
    Ok(FeaturePage {
        items: features,
        has_more: next_cursor.is_some(),
        next_cursor,
    })
}

/// Applies one per-feature autonomy review decision through the shared human review service.
///
/// Approve and request-changes delegate to [`ReviewService::submit_autonomy_review_in_tx`] (the
/// same transactional decision path used by generic run review); reject records a human review
/// decision and blocks the task while keeping its branch/worktree. Every decision is also
/// persisted as an `autonomy_decisions` row with audit and event evidence.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) async fn decide_feature_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    review_service: &ReviewService,
    project_id: Uuid,
    session_id: Uuid,
    task_id: Uuid,
    account_id: Uuid,
    request: &FeatureDecisionRequest,
    review_context: crate::review::HumanReviewContext,
    now: OffsetDateTime,
) -> ApiResult<TaskWrite<FeatureDecisionResponse>> {
    let session_row = sqlx::query(
        "SELECT schedule_id, state FROM autonomy_sessions \
         WHERE project_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(project_id)
    .bind(session_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    let schedule_id: Uuid = session_row
        .try_get("schedule_id")
        .map_err(|_| ApiError::internal_error())?;
    let session_state: String = session_row
        .try_get("state")
        .map_err(|_| ApiError::internal_error())?;
    let task_row = sqlx::query(
        "SELECT id, status, revision, autonomy_session_id, autonomy_proposal_id \
         FROM tasks WHERE id = $1 AND project_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(task_id)
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(task_row) = task_row else {
        return Err(ApiError::new(ErrorCode::NotFound, "Feature not found."));
    };
    let linked_session: Option<Uuid> = task_row
        .try_get("autonomy_session_id")
        .map_err(|_| ApiError::internal_error())?;
    if linked_session != Some(session_id) {
        return Err(ApiError::new(ErrorCode::NotFound, "Feature not found."));
    }
    let task_status: String = task_row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let task_revision: i64 = task_row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    let proposal_id: Option<Uuid> = task_row
        .try_get("autonomy_proposal_id")
        .map_err(|_| ApiError::internal_error())?;
    let latest_run = sqlx::query(
        "SELECT id, status, revision FROM runs WHERE task_id = $1 \
         ORDER BY attempt_number DESC, created_at DESC, id DESC LIMIT 1",
    )
    .bind(task_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(latest_run) = latest_run else {
        return Err(conflict_error(
            "Feature has no run yet; there is nothing to decide.",
        ));
    };
    let latest_run_id: Uuid = latest_run
        .try_get("id")
        .map_err(|_| ApiError::internal_error())?;
    if latest_run_id != request.run_id {
        return Err(conflict_error(
            "A newer run exists for this feature; only the latest run can be decided.",
        ));
    }
    let run_status: String = latest_run
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let run_revision: i64 = latest_run
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    let human_existing = sqlx::query(
        "SELECT id, verdict, feedback FROM review_decisions \
         WHERE run_id = $1 AND source = 'human' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(latest_run_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if let Some(existing) = human_existing {
        let existing_verdict: String = existing
            .try_get("verdict")
            .map_err(|_| ApiError::internal_error())?;
        if existing_verdict == request.decision.review_verdict() {
            let feature = decided_feature(tx.as_mut(), project_id, session_id, task_id).await?;
            let merge_command_id: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run' \
                 ORDER BY created_at DESC, id DESC LIMIT 1",
            )
            .bind(latest_run_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            return Ok(TaskWrite::Recorded(
                Box::new(FeatureDecisionResponse {
                    session_id,
                    task_id,
                    run_id: latest_run_id,
                    decision: request.decision,
                    note: existing
                        .try_get("feedback")
                        .map_err(|_| ApiError::internal_error())?,
                    review_decision_id: Some(
                        existing
                            .try_get("id")
                            .map_err(|_| ApiError::internal_error())?,
                    ),
                    task_status: feature.status.clone(),
                    run_status: feature
                        .run_status
                        .clone()
                        .unwrap_or_else(|| "failed".to_owned()),
                    merged: merge_command_id.is_some(),
                    merge_command_id,
                    next_run_command_id: None,
                    replayed: true,
                    feature,
                }),
                None,
            ));
        }
        return Err(conflict_error("Run already has a human review decision."));
    }

    let note = request
        .note
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            let redacted = crate::audit::redact_log_message(value);
            atrium_core::redaction::bound_text(&redacted, 4000)
                .trim()
                .to_owned()
        });
    if let Some(value) = note.as_deref()
        && value.chars().count() > 4000
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/note",
            "too_long",
            "Note must be at most 4000 characters.",
        )]));
    }
    if request.decision != FeatureDecision::Approve && note.is_none() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/note",
            "required",
            "Request changes and reject decisions require a note.",
        )]));
    }
    if request.decision == FeatureDecision::RequestChanges && is_terminal_state(&session_state) {
        return Err(conflict_error(
            "The autonomy session has ended; requesting changes would requeue this feature outside the session.",
        ));
    }
    if task_status != "review" || run_status != "waiting_for_approval" {
        return Err(conflict_error("Feature is not awaiting human review."));
    }

    let actor = QueueActor::User(account_id);
    let review_decision_view_row;
    let evidence_guard;
    let (task_status_after, run_status_after, merge_command_id, next_run_command_id) =
        match request.decision {
            FeatureDecision::Approve | FeatureDecision::RequestChanges => {
                let wire_decision = if request.decision == FeatureDecision::Approve {
                    WireReviewDecisionVerdict::Approve
                } else {
                    WireReviewDecisionVerdict::RequestChanges
                };
                let write = review_service
                    .submit_autonomy_review_in_tx(
                        tx,
                        crate::review::HumanReviewRequest {
                            run_id: latest_run_id,
                            actor_account_id: account_id,
                            request: ReviewSubmitRequest {
                                decision: wire_decision,
                                feedback: note.clone(),
                                findings: Vec::new(),
                            },
                            expected_revision: None,
                            context: review_context,
                            now,
                        },
                    )
                    .await
                    .map_err(ApiError::from)?;
                let outcome = match write {
                    TaskWrite::Recorded(outcome, guard) => {
                        evidence_guard = guard;
                        outcome
                    }
                    TaskWrite::Reconciled(error, guard) => {
                        return Ok(TaskWrite::Reconciled(error, guard));
                    }
                };
                review_decision_view_row = outcome.decision;
                (
                    outcome.task.status.as_str().to_owned(),
                    outcome.run.status.as_str().to_owned(),
                    outcome.merge_command_id,
                    outcome.next_run_command_id,
                )
            }
            FeatureDecision::Reject => {
                evidence_guard = None;
                let note_text = note.clone().unwrap_or_default();
                let decision = insert_review_decision_in_tx(
                    tx,
                    &InsertReviewDecisionInput {
                        run_id: latest_run_id,
                        task_id,
                        source: ReviewDecisionSource::Human,
                        actor_account_id: Some(account_id),
                        verdict: ReviewDecisionVerdict::Reject,
                        feedback: Some(note_text.clone()),
                        feedback_signature: None,
                        findings: json!([]),
                        policy_snapshot: json!({
                            "decision": "reject",
                            "source": "human",
                            "autonomy_linked": true,
                            "autonomy_session_id": session_id,
                            "task_kind": "implementation",
                        }),
                        actor,
                        now,
                    },
                )
                .await
                .map_err(ApiError::from)?;
                let updated_task = transition_task_in_tx(
                    tx,
                    &TaskTransitionInput {
                        task_id,
                        expected_status: Some(TaskStatus::Review),
                        expected_revision: u64::try_from(task_revision).ok(),
                        to: TaskStatus::Blocked,
                        reason: Some("human_rejected".to_owned()),
                        attempt_budget: None,
                        actor,
                        now,
                    },
                )
                .await
                .map_err(ApiError::from)?;
                let updated_run = transition_run_in_tx(
                    tx,
                    &RunTransitionInput {
                        run_id: latest_run_id,
                        expected_status: Some(RunStatus::WaitingForApproval),
                        expected_revision: u64::try_from(run_revision).ok(),
                        to: RunStatus::Failed,
                        failure_reason: Some(FailureReason::ReviewRejected),
                        failure_feedback: Some(note_text),
                        failure_message: Some(
                            "Rejected by a human on the autonomy review surface.".to_owned(),
                        ),
                        actor,
                        now,
                    },
                )
                .await
                .map_err(ApiError::from)?;
                let event = NewEvent::new(
                    "run.event",
                    Some(project_id),
                    actor,
                    json!({
                        "event_type": "autonomy.review.rejected",
                        "session_id": session_id,
                        "task_id": task_id,
                        "run_id": latest_run_id,
                        "decision_id": decision.id,
                        "verdict": "reject",
                        "source": "human",
                    }),
                    now,
                )
                .with_links(Some(task_id), Some(latest_run_id), None)
                .with_resource(
                    "run",
                    latest_run_id.to_string(),
                    Some(updated_run.revision),
                );
                append_event_in_tx(tx, &event)
                    .await
                    .map_err(ApiError::from)?;
                review_decision_view_row = decision;
                (
                    updated_task.status.as_str().to_owned(),
                    updated_run.status.as_str().to_owned(),
                    None,
                    None,
                )
            }
        };
    let review_decision_id = review_decision_view_row.id;
    let _ = review_decision_view(&review_decision_view_row)?;
    let kind = match request.decision {
        FeatureDecision::Approve => "feature.approved",
        FeatureDecision::RequestChanges => "feature.changes_requested",
        FeatureDecision::Reject => "feature.rejected",
    };
    insert_decision(
        tx,
        project_id,
        Some(schedule_id),
        Some(session_id),
        proposal_id,
        kind,
        "human",
        Some(account_id),
        note.as_deref(),
        json!({
            "schema": "autonomy-decision/v1",
            "session_id": session_id,
            "task_id": task_id,
            "run_id": latest_run_id,
            "decision": request.decision.as_str(),
            "actor": "human",
            "note": note,
            "task_status": task_status_after,
            "run_status": run_status_after,
            "merged": merge_command_id.is_some(),
            "merge_command_id": merge_command_id,
            "next_run_command_id": next_run_command_id,
            "review_decision_id": review_decision_id,
        }),
        format!(
            "autonomy:decision:feature:{}:{}:{}",
            request.decision.as_str(),
            task_id,
            latest_run_id
        ),
        now,
    )
    .await?;
    record_autonomy_audit(
        tx,
        actor,
        "autonomy.feature.decided",
        project_id,
        "task",
        task_id,
        json!({
            "session_id": session_id,
            "run_id": latest_run_id,
            "decision": request.decision.as_str(),
            "task_status": task_status_after,
            "run_status": run_status_after,
            "merge_command_id": merge_command_id,
            "review_decision_id": review_decision_id,
        }),
    )
    .await?;
    append_autonomy_event(
        tx,
        "autonomy.feature_decided",
        project_id,
        actor,
        json!({
            "session_id": session_id,
            "task_id": task_id,
            "run_id": latest_run_id,
            "decision": request.decision.as_str(),
            "task_status": task_status_after,
            "run_status": run_status_after,
            "merge_command_id": merge_command_id,
        }),
        "autonomy_session",
        session_id,
        None,
        now,
    )
    .await?;
    let feature = decided_feature(tx.as_mut(), project_id, session_id, task_id).await?;
    Ok(TaskWrite::Recorded(
        Box::new(FeatureDecisionResponse {
            session_id,
            task_id,
            run_id: latest_run_id,
            decision: request.decision,
            note,
            review_decision_id: Some(review_decision_id),
            task_status: task_status_after,
            run_status: run_status_after,
            merged: merge_command_id.is_some(),
            merge_command_id,
            next_run_command_id,
            replayed: false,
            feature,
        }),
        evidence_guard,
    ))
}

/// Snapshot of the D-2 proposal gate evaluated before the deterministic proposal pass.
#[derive(Debug, Clone)]
struct ProposalGateSnapshot {
    human_queue_depth: u32,
    human_queue_blocked: u32,
    human_queue_backlog: u32,
    open_proposals: u32,
    max_proposals: u32,
    max_open_proposals: u32,
    remaining_budget_micros: u64,
    suppression_reason: Option<&'static str>,
}

impl ProposalGateSnapshot {
    fn to_json(&self) -> Value {
        json!({
            "human_queue_depth": self.human_queue_depth,
            "human_queue_blocked": self.human_queue_blocked,
            "human_queue_backlog": self.human_queue_backlog,
            "open_proposals": self.open_proposals,
            "max_proposals": self.max_proposals,
            "max_open_proposals": self.max_open_proposals,
            "remaining_budget_micros": self.remaining_budget_micros,
            "suppression_reason": self.suppression_reason,
        })
    }
}

async fn proposal_gate_snapshot_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    session: &AutonomySessionRow,
    max_proposals: u32,
) -> ApiResult<ProposalGateSnapshot> {
    let row = sqlx::query(
        "SELECT \
           count(*) FILTER (WHERE t.autonomy_session_id IS NULL \
             AND t.status IN ('ready', 'running', 'review'))::bigint AS human_queue_depth, \
           count(*) FILTER (WHERE t.autonomy_session_id IS NULL \
             AND t.status = 'blocked')::bigint AS human_queue_blocked, \
           count(*) FILTER (WHERE t.autonomy_session_id IS NULL \
             AND t.status = 'backlog')::bigint AS human_queue_backlog \
         FROM tasks t WHERE t.project_id = $1 AND t.deleted_at IS NULL",
    )
    .bind(session.project_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let depth = u32::try_from(
        row.try_get::<i64, _>("human_queue_depth")
            .map_err(|_| ApiError::internal_error())?
            .max(0),
    )
    .unwrap_or(u32::MAX);
    let blocked = u32::try_from(
        row.try_get::<i64, _>("human_queue_blocked")
            .map_err(|_| ApiError::internal_error())?
            .max(0),
    )
    .unwrap_or(u32::MAX);
    let backlog = u32::try_from(
        row.try_get::<i64, _>("human_queue_backlog")
            .map_err(|_| ApiError::internal_error())?
            .max(0),
    )
    .unwrap_or(u32::MAX);
    let open_proposals_i64: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM autonomy_proposals \
         WHERE project_id = $1 AND state = 'proposed'",
    )
    .bind(session.project_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let open_proposals = u32::try_from(open_proposals_i64.max(0)).unwrap_or(u32::MAX);
    let remaining_budget_micros = session.budget_cap_micros.saturating_sub(
        session
            .spend_micros
            .saturating_add(session.proposal_spend_micros),
    );
    let suppression_reason = if max_proposals == 0 {
        Some("max_proposals_zero")
    } else if depth > 0 {
        Some("human_queue_not_empty")
    } else if open_proposals >= MAX_OPEN_PROPOSALS_PER_PROJECT {
        Some("open_proposal_cap")
    } else if remaining_budget_micros < MIN_PROPOSAL_PASS_BUDGET_MICROS {
        Some("budget_exhausted")
    } else {
        None
    };
    Ok(ProposalGateSnapshot {
        human_queue_depth: depth,
        human_queue_blocked: blocked,
        human_queue_backlog: backlog,
        open_proposals,
        max_proposals,
        max_open_proposals: MAX_OPEN_PROPOSALS_PER_PROJECT,
        remaining_budget_micros,
        suppression_reason,
    })
}

async fn active_project_role_keys_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<Vec<String>> {
    let rows = sqlx::query(
        "SELECT key FROM roles WHERE project_id = $1 AND status = 'active' ORDER BY key",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut keys = Vec::with_capacity(rows.len());
    for row in rows {
        keys.push(
            row.try_get::<String, _>("key")
                .map_err(|_| ApiError::internal_error())?,
        );
    }
    Ok(keys)
}

/// Runs the deterministic proposal pass when the D-2 gate allows it and inserts validated rows.
async fn generate_deterministic_proposals_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    session: &AutonomySessionRow,
    window_start: OffsetDateTime,
    effective_end: OffsetDateTime,
    gate: &ProposalGateSnapshot,
    max_proposals: u32,
    now: OffsetDateTime,
) -> ApiResult<()> {
    if gate.suppression_reason.is_some() || max_proposals == 0 {
        return Ok(());
    }
    let allowed_roles = active_project_role_keys_in_tx(tx, session.project_id).await?;
    let fallback_role = allowed_roles
        .iter()
        .find(|key| key.as_str() == "programmer")
        .or_else(|| allowed_roles.iter().find(|key| key.as_str() != "reviewer"))
        .cloned();
    let failed_tasks = sqlx::query(
        "SELECT DISTINCT t.id, t.title, t.status, t.role_key, t.needs_attention_reason \
         FROM tasks t \
         WHERE t.project_id = $1 AND t.deleted_at IS NULL AND t.kind <> 'design_study' AND ( \
            t.status = 'blocked' \
            OR (t.needs_attention_reason IS NOT NULL AND btrim(t.needs_attention_reason) <> '') \
            OR EXISTS (SELECT 1 FROM runs r WHERE r.task_id = t.id AND r.status = 'failed' \
                AND r.created_at >= $2 AND r.created_at <= $3) \
         ) AND (t.created_at <= $3 AND t.updated_at >= $2) \
         ORDER BY t.id ASC LIMIT 42",
    )
    .bind(session.project_id)
    .bind(window_start)
    .bind(effective_end)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut drafts: Vec<ProposalDraft> = Vec::new();
    for row in &failed_tasks {
        let task_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let title: String = row
            .try_get("title")
            .map_err(|_| ApiError::internal_error())?;
        let status: String = row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        let role_key: Option<String> = row
            .try_get("role_key")
            .map_err(|_| ApiError::internal_error())?;
        let attention: Option<String> = row
            .try_get("needs_attention_reason")
            .map_err(|_| ApiError::internal_error())?;
        let role = role_key
            .filter(|key| key != "reviewer" && allowed_roles.contains(key))
            .or_else(|| fallback_role.clone());
        let proposal_title: String = format!("Follow up: {title}")
            .chars()
            .take(crate::autonomy::proposals::MAX_PROPOSAL_TITLE_CHARS)
            .collect();
        let description = format!(
            "Deterministic follow-up proposal for task {task_id} (status: {status}{}).",
            attention
                .as_deref()
                .map(|reason| format!("; attention: {reason}"))
                .unwrap_or_default()
        );
        drafts.push(ProposalDraft {
            title: proposal_title,
            description: description.chars().take(8000).collect(),
            acceptance_criteria:
                "Resolve the recorded failure or blocker and attach verify evidence.".to_owned(),
            rationale:
                "Task was blocked, needs attention, or had a failed run in the session window."
                    .to_owned(),
            role_key: role,
            priority: 3,
            estimated_budget_micros: 0,
        });
    }
    if drafts.is_empty() {
        let task_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM tasks WHERE project_id = $1 AND deleted_at IS NULL \
             AND created_at >= $2 AND created_at <= $3",
        )
        .bind(session.project_id)
        .bind(window_start)
        .bind(effective_end)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        if task_count > 0 {
            drafts.push(ProposalDraft {
                title: "Review autonomy session follow-ups".to_owned(),
                description: format!(
                    "Review the {task_count} task(s) recorded in the session window and decide next work."
                ),
                acceptance_criteria: "Confirm follow-up work or close the session.".to_owned(),
                rationale:
                    "No blocking failure was recorded in the window; human review requested."
                        .to_owned(),
                role_key: fallback_role,
                priority: 1,
                estimated_budget_micros: 0,
            });
        }
    }
    let open_slots = MAX_OPEN_PROPOSALS_PER_PROJECT.saturating_sub(gate.open_proposals);
    let selection = select_proposal_drafts(drafts, &allowed_roles, max_proposals, open_slots);
    for (index, draft) in selection.drafts.iter().enumerate() {
        let ordinal = u32::try_from(index + 1).unwrap_or(u32::MAX);
        sqlx::query(
            "INSERT INTO autonomy_proposals \
             (id, session_id, project_id, title, description, acceptance_criteria, rationale, \
              role_key, priority, estimated_budget_micros, state, ordinal, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'proposed', $11, $12, $12) \
             ON CONFLICT (session_id, ordinal) DO NOTHING",
        )
        .bind(Uuid::now_v7())
        .bind(session.id)
        .bind(session.project_id)
        .bind(&draft.title)
        .bind(&draft.description)
        .bind(&draft.acceptance_criteria)
        .bind(&draft.rationale)
        .bind(draft.role_key.as_deref())
        .bind(i32::try_from(draft.priority).unwrap_or(3))
        .bind(i64::try_from(draft.estimated_budget_micros).unwrap_or(i64::MAX))
        .bind(i64::from(ordinal))
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    }
    Ok(())
}

/// Counts the latest consecutive task-attributable failure streak inside the session window.
/// Success and cancellation reset both counts. Returns `(streak, excluded_infrastructure)`.
async fn session_failure_streak_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    session: &AutonomySessionRow,
    now: OffsetDateTime,
) -> ApiResult<(u32, u32)> {
    let window_start = session.started_at.unwrap_or(session.occurrence_at);
    let window_end = session.ends_at.unwrap_or(now);
    let upper = now.min(window_end).max(window_start);
    failure_streak_in_tx(
        tx,
        session.project_id,
        Some(window_start),
        Some(upper),
        None,
    )
    .await
    .map_err(|error| database_error(&error))
}

fn report_content_hash(report: &Value) -> String {
    let mut hashed = report.clone();
    if let Some(object) = hashed.as_object_mut() {
        object.remove("generated_at");
    }
    let bytes = serde_json::to_vec(&hashed).unwrap_or_default();
    format!("sha256:{}", crate::artifacts::sha256_hex(&bytes))
}

// Count all matching statuses and take the detail page in the same statement.
// Only IDs, timestamps and statuses need to be materialized for the full window.
const REPORT_PAGE: &str = "
    , counts AS (
        SELECT jsonb_object_agg(status, n) AS by_status
        FROM (SELECT status, count(*) AS n FROM matching GROUP BY status) grouped
    ), page AS (
        SELECT id FROM matching ORDER BY created_at, id LIMIT 200
    )";

fn report_counts(rows: &[sqlx::postgres::PgRow]) -> ApiResult<BTreeMap<String, i64>> {
    let Some(row) = rows.first() else {
        return Ok(BTreeMap::new());
    };
    row.try_get::<sqlx::types::Json<BTreeMap<String, i64>>, _>("by_status")
        .map(|counts| counts.0)
        .map_err(|error| database_error(&error))
}

async fn build_report_body_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    session: &AutonomySessionRow,
    report_state: &str,
    stop_reason: Option<&str>,
    window_start: OffsetDateTime,
    window_end: OffsetDateTime,
    gate: &ProposalGateSnapshot,
    now: OffsetDateTime,
) -> ApiResult<Value> {
    let tasks = sqlx::query(sqlx::AssertSqlSafe(format!(
        "WITH matching AS (
         SELECT id, status, created_at \
         FROM tasks WHERE project_id = $1 AND deleted_at IS NULL \
           AND ((created_at >= $2 AND created_at <= $3) OR (updated_at >= $2 AND updated_at <= $3)) \
         ) {REPORT_PAGE}
         SELECT id, title, status, kind, priority, role_key, attempts_used,
                autonomy_session_id, created_at, updated_at, counts.by_status
         FROM tasks JOIN page USING (id) CROSS JOIN counts ORDER BY created_at, id"
    )))
    .bind(session.project_id)
    .bind(window_start)
    .bind(window_end)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut task_rows = Vec::with_capacity(tasks.len());
    let status_counts = report_counts(&tasks)?;
    let tasks_in_window = status_counts.values().sum::<i64>();
    for row in &tasks {
        let status: String = row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        let autonomy_session_id: Option<Uuid> = row
            .try_get("autonomy_session_id")
            .map_err(|_| ApiError::internal_error())?;
        task_rows.push(json!({
            "id": row.try_get::<Uuid, _>("id").map_err(|_| ApiError::internal_error())?,
            "title": row.try_get::<String, _>("title").map_err(|_| ApiError::internal_error())?,
            "status": status,
            "kind": row.try_get::<String, _>("kind").map_err(|_| ApiError::internal_error())?,
            "priority": row.try_get::<i32, _>("priority").map_err(|_| ApiError::internal_error())?,
            "role_key": row.try_get::<Option<String>, _>("role_key").map_err(|_| ApiError::internal_error())?,
            "attempts_used": row.try_get::<i32, _>("attempts_used").map_err(|_| ApiError::internal_error())?,
            "origin": if autonomy_session_id.is_some() { "autonomy" } else { "human" },
            "created_at": timestamp_from_datetime(row.try_get::<OffsetDateTime, _>("created_at").map_err(|_| ApiError::internal_error())?)?,
            "updated_at": timestamp_from_datetime(row.try_get::<OffsetDateTime, _>("updated_at").map_err(|_| ApiError::internal_error())?)?,
        }));
    }
    // Legacy verification detection uses output presence. Keep the text in Postgres.
    let columns = RUN_COLUMNS.replace(
        "verify_output,",
        "CASE WHEN verify_output IS NOT NULL THEN ''::text END AS verify_output,",
    );
    let runs = sqlx::query(sqlx::AssertSqlSafe(format!(
        "WITH matching AS (
         SELECT r.id, r.status, r.created_at \
         FROM runs r JOIN tasks t ON t.id = r.task_id \
         WHERE t.project_id = $1 AND ( \
            (r.created_at >= $2 AND r.created_at <= $3) \
            OR (r.finished_at IS NOT NULL AND r.finished_at >= $2 AND r.finished_at <= $3) \
         )) {REPORT_PAGE}
         SELECT {columns}, counts.by_status
         FROM runs JOIN page USING (id) CROSS JOIN counts ORDER BY created_at, id"
    )))
    .bind(session.project_id)
    .bind(window_start)
    .bind(window_end)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut run_rows = Vec::with_capacity(runs.len());
    let runs_by_status = report_counts(&runs)?;
    let runs_in_window = runs_by_status.values().sum::<i64>();
    let records = runs
        .iter()
        .map(map_run_row)
        .collect::<Result<Vec<_>, _>>()
        .map_err(ApiError::from)?;
    let mut projections = crate::runs::projection::page_results(tx.as_mut(), &records, 0)
        .await
        .map_err(|error| database_error(&error))?;
    for (row, run) in runs.iter().zip(records) {
        let status: String = row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        let verify = projections
            .remove(&run.id)
            .and_then(|projection| projection.verify);
        let mut detail = json!({
            "id": run.id,
            "task_id": run.task_id,
            "status": status,
            "attempt_number": run.attempt_number,
            "failure_class": row.try_get::<Option<String>, _>("failure_class").map_err(|_| ApiError::internal_error())?,
            "failure_reason": row.try_get::<Option<String>, _>("failure_reason").map_err(|_| ApiError::internal_error())?,
            "verify_exit_code": verify.as_ref().and_then(|v| v.exit_code),
            "started_at": run.started_at.map(timestamp_from_datetime).transpose()?,
            "finished_at": run.finished_at.map(timestamp_from_datetime).transpose()?,
        });
        if let Some(timed_out) = verify.as_ref().and_then(|v| v.timed_out) {
            detail["verify_timed_out"] = json!(timed_out);
        }
        if let Some(duration) = verify.and_then(|v| v.duration_ms) {
            detail["verify_duration_ms"] = json!(duration);
        }
        run_rows.push(detail);
    }
    // Probe one extra row for truncation without counting the entire review history.
    let mut reviews = sqlx::query(
        "SELECT rd.id, rd.run_id, rd.task_id, rd.source, rd.verdict, rd.feedback, \
                rd.feedback_signature, rd.created_at \
         FROM review_decisions rd JOIN runs r ON r.id = rd.run_id \
         JOIN tasks t ON t.id = r.task_id \
         WHERE t.project_id = $1 AND ( \
            (r.created_at >= $2 AND r.created_at <= $3) \
            OR (r.finished_at IS NOT NULL AND r.finished_at >= $2 AND r.finished_at <= $3) \
         ) ORDER BY rd.created_at ASC, rd.id ASC LIMIT 101",
    )
    .bind(session.project_id)
    .bind(window_start)
    .bind(window_end)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let reviews_truncated = reviews.len() > 100;
    reviews.truncate(100);
    let mut review_rows = Vec::with_capacity(reviews.len());
    for row in &reviews {
        review_rows.push(json!({
            "id": row.try_get::<Uuid, _>("id").map_err(|_| ApiError::internal_error())?,
            "run_id": row.try_get::<Uuid, _>("run_id").map_err(|_| ApiError::internal_error())?,
            "task_id": row.try_get::<Uuid, _>("task_id").map_err(|_| ApiError::internal_error())?,
            "source": row.try_get::<String, _>("source").map_err(|_| ApiError::internal_error())?,
            "verdict": row.try_get::<String, _>("verdict").map_err(|_| ApiError::internal_error())?,
            "feedback": row.try_get::<Option<String>, _>("feedback").map_err(|_| ApiError::internal_error())?,
            "feedback_signature": row.try_get::<Option<String>, _>("feedback_signature").map_err(|_| ApiError::internal_error())?,
            "created_at": timestamp_from_datetime(row.try_get::<OffsetDateTime, _>("created_at").map_err(|_| ApiError::internal_error())?)?,
        }));
    }
    let feature_rows = sqlx::query(
        "SELECT t.*, r.id AS run_id, r.status AS run_status, human.verdict AS human_decision
         FROM (
             SELECT id, title, status, autonomy_proposal_id, branch_name, created_at,
                    count(*) OVER () AS features_count
             FROM tasks WHERE project_id = $1 AND autonomy_session_id = $2 AND deleted_at IS NULL
             ORDER BY created_at, id LIMIT 200
         ) t
         LEFT JOIN LATERAL (
             SELECT id, status FROM runs WHERE task_id = t.id
             ORDER BY attempt_number DESC, created_at DESC, id DESC LIMIT 1
         ) r ON true
         LEFT JOIN LATERAL (
             SELECT verdict FROM (
                 SELECT id, source, verdict, created_at FROM review_decisions WHERE run_id = r.id
                 ORDER BY created_at DESC, id DESC LIMIT 50
             ) recent WHERE source = 'human' ORDER BY created_at DESC, id DESC LIMIT 1
         ) human ON true
         ORDER BY t.created_at, t.id",
    )
    .bind(session.project_id)
    .bind(session.id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let features_count = feature_rows
        .first()
        .map(|row| row.try_get::<i64, _>("features_count"))
        .transpose()
        .map_err(|error| database_error(&error))?
        .unwrap_or(0);
    let mut feature_rows_json = Vec::with_capacity(feature_rows.len());
    for row in &feature_rows {
        feature_rows_json.push(json!({
            "task_id": row.try_get::<Uuid, _>("id").map_err(|_| ApiError::internal_error())?,
            "title": row.try_get::<String, _>("title").map_err(|_| ApiError::internal_error())?,
            "status": row.try_get::<String, _>("status").map_err(|_| ApiError::internal_error())?,
            "proposal_id": row.try_get::<Option<Uuid>, _>("autonomy_proposal_id").map_err(|_| ApiError::internal_error())?,
            "branch_name": row.try_get::<Option<String>, _>("branch_name").map_err(|_| ApiError::internal_error())?,
            "run_id": row.try_get::<Option<Uuid>, _>("run_id").map_err(|_| ApiError::internal_error())?,
            "run_status": row.try_get::<Option<String>, _>("run_status").map_err(|_| ApiError::internal_error())?,
            "human_decision": row.try_get::<Option<String>, _>("human_decision").map_err(|_| ApiError::internal_error())?,
        }));
    }
    let spend_row = sqlx::query(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint AS cost_micros, \
                COALESCE(SUM(tokens_in), 0)::bigint AS tokens_in, \
                COALESCE(SUM(tokens_out), 0)::bigint AS tokens_out \
         FROM spend_ledger WHERE project_id = $1 AND occurred_at >= $2 AND occurred_at <= $3",
    )
    .bind(session.project_id)
    .bind(window_start)
    .bind(window_end)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let spend_micros = row_i64_to_u64(
        spend_row
            .try_get("cost_micros")
            .map_err(|_| ApiError::internal_error())?,
    )?;
    let tokens_in = row_i64_to_u64(
        spend_row
            .try_get("tokens_in")
            .map_err(|_| ApiError::internal_error())?,
    )?;
    let tokens_out = row_i64_to_u64(
        spend_row
            .try_get("tokens_out")
            .map_err(|_| ApiError::internal_error())?,
    )?;
    let proposals =
        list_proposal_rows(tx.as_mut(), session.project_id, Some(session.id), None).await?;
    let proposal_views: Vec<AutonomyProposalView> = proposals
        .iter()
        .map(proposal_view)
        .collect::<ApiResult<_>>()?;
    let (failure_streak, excluded_infrastructure) =
        session_failure_streak_in_tx(tx, session, now).await?;
    let remaining_micros = session
        .budget_cap_micros
        .saturating_sub(spend_micros.saturating_add(session.proposal_spend_micros));
    let mut warnings: Vec<Value> = Vec::new();
    if let Some(reason) = gate.suppression_reason {
        warnings.push(json!({
            "code": "proposals_suppressed",
            "reason": reason,
            "human_queue_depth": gate.human_queue_depth,
        }));
    }
    let generated_at = timestamp_from_datetime(now)?;
    Ok(json!({
        "schema": "autonomy-report/v1",
        "session_id": session.id,
        "schedule_id": session.schedule_id,
        "project_id": session.project_id,
        "occurrence_at": timestamp_from_datetime(session.occurrence_at)?,
        "generated_at": generated_at,
        "state": report_state,
        "stop_reason": stop_reason,
        "window": {
            "started_at": timestamp_from_datetime(window_start)?,
            "ends_at": timestamp_from_datetime(window_end)?,
        },
        "summary": {
            "tasks_in_window": tasks_in_window,
            "tasks_truncated": tasks_in_window > task_rows.len() as i64,
            "tasks_by_status": status_counts,
            "runs_in_window": runs_in_window,
            "runs_truncated": runs_in_window > run_rows.len() as i64,
            "reviews_truncated": reviews_truncated,
            "runs_by_status": runs_by_status,
            "proposals_count": proposal_views.len(),
            "human_queue_depth": gate.human_queue_depth,
            "features_count": features_count,
            "features_truncated": features_count > feature_rows_json.len() as i64,
        },
        "tasks": task_rows,
        "runs": run_rows,
        "reviews": review_rows,
        "features": feature_rows_json,
        "proposals": proposal_views,
        "proposal_gate": gate.to_json(),
        "human_queue": {
            "ready_running_review_depth": gate.human_queue_depth,
            "blocked": gate.human_queue_blocked,
            "backlog": gate.human_queue_backlog,
            "open_proposals": gate.open_proposals,
            "suppression_reason": gate.suppression_reason,
        },
        "failure_streak": {
            "limit": MAX_SESSION_CONSECUTIVE_FAILURES,
            "task_attributable_failures": failure_streak,
            "excluded_infrastructure_failures": excluded_infrastructure,
            "tripped": failure_streak >= MAX_SESSION_CONSECUTIVE_FAILURES,
        },
        "budget": {
            "cap_micros": session.budget_cap_micros,
            "spend_micros": spend_micros,
            "proposal_spend_micros": session.proposal_spend_micros,
            "remaining_micros": remaining_micros,
            "tokens_in": tokens_in,
            "tokens_out": tokens_out,
        },
        "warnings": warnings,
    }))
}

async fn insert_report_version_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    session: &AutonomySessionRow,
    report_body: &Value,
    trigger: &str,
    now: OffsetDateTime,
) -> ApiResult<(Uuid, i32, String)> {
    let content_hash = report_content_hash(report_body);
    let next_version: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(version), 0)::int + 1 FROM autonomy_reports WHERE session_id = $1",
    )
    .bind(session.id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let report_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO autonomy_reports \
         (id, session_id, project_id, version, schema_version, trigger, report, content_hash, \
          generated_at, created_at) \
         VALUES ($1, $2, $3, $4, 'autonomy-report/v1', $5, $6, $7, $8, $8)",
    )
    .bind(report_id)
    .bind(session.id)
    .bind(session.project_id)
    .bind(next_version)
    .bind(trigger)
    .bind(report_body)
    .bind(&content_hash)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok((report_id, next_version, content_hash))
}

/// Appends a new immutable on-demand report version without mutating prior reports or session
/// terminal state. Returns the newly persisted row.
pub async fn regenerate_report_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    session_id: Uuid,
    account_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<AutonomyReportRow> {
    let sql = format!(
        "SELECT {SESSION_COLUMNS} FROM autonomy_sessions \
         WHERE project_id = $1 AND id = $2 FOR UPDATE"
    );
    let session_row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(session_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(ApiError::not_found)?;
    let session = map_session_row(&session_row)?;
    let schedule_max_proposals =
        sqlx::query_scalar::<_, i32>("SELECT max_proposals FROM autonomy_schedules WHERE id = $1")
            .bind(session.schedule_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
            .unwrap_or(0)
            .max(0) as u32;
    let gate = proposal_gate_snapshot_in_tx(tx, &session, schedule_max_proposals).await?;
    let window_start = session.started_at.unwrap_or(session.occurrence_at);
    let natural_end = session
        .ended_at
        .or(session.ends_at)
        .unwrap_or(now)
        .min(now.max(window_start));
    let window_end = natural_end.max(window_start);
    let report_body = build_report_body_in_tx(
        tx,
        &session,
        &session.state,
        session.stop_reason.as_deref(),
        window_start,
        window_end,
        &gate,
        now,
    )
    .await?;
    let (report_id, next_version, content_hash) =
        insert_report_version_in_tx(tx, &session, &report_body, "on_demand", now).await?;
    sqlx::query(
        "UPDATE autonomy_sessions SET report_version = $2, report_generated_at = $3, \
         report_error = NULL, updated_at = $3 WHERE id = $1",
    )
    .bind(session.id)
    .bind(next_version)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    insert_decision(
        tx,
        project_id,
        Some(session.schedule_id),
        Some(session.id),
        None,
        "report.regenerated",
        "human",
        Some(account_id),
        None,
        json!({
            "report_id": report_id,
            "version": next_version,
            "trigger": "on_demand",
            "content_hash": content_hash,
        }),
        format!(
            "autonomy:decision:report.regenerated:{}:v{next_version}",
            session.id
        ),
        now,
    )
    .await?;
    record_autonomy_audit(
        tx,
        QueueActor::User(account_id),
        "autonomy.report.regenerated",
        project_id,
        "autonomy_report",
        report_id,
        json!({
            "session_id": session.id,
            "version": next_version,
            "content_hash": content_hash,
        }),
    )
    .await?;
    append_autonomy_event(
        tx,
        "autonomy.report_generated",
        project_id,
        QueueActor::User(account_id),
        json!({
            "session_id": session.id,
            "report_id": report_id,
            "version": next_version,
            "trigger": "on_demand",
            "content_hash": content_hash,
        }),
        "autonomy_session",
        session.id,
        None,
        now,
    )
    .await?;
    let sql = format!("SELECT {REPORT_COLUMNS} FROM autonomy_reports WHERE id = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(report_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    map_report_row(&row)
}

/// Finalizes a session at window end/stop/budget, writes an immutable versioned report and
/// deterministic proposals derived from persisted tasks/runs.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn finalize_session_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    session: &AutonomySessionRow,
    terminal_state: &str,
    stop_reason: &str,
    stop_detail: Option<&str>,
    trigger: &str,
    now: OffsetDateTime,
    actor_account: Option<Uuid>,
    _actor_kind: Option<&str>,
) -> ApiResult<AutonomySessionRow> {
    let window_start = session.started_at.unwrap_or(session.occurrence_at);
    let window_end = session.ends_at.unwrap_or(now).min(now.max(window_start));
    let effective_end = if window_end < window_start {
        window_start
    } else {
        window_end
    };

    // Deterministic proposal pass gated by D-2 (human queue empty), open cap and budget.
    let existing_proposals: i64 =
        sqlx::query_scalar("SELECT count(*) FROM autonomy_proposals WHERE session_id = $1")
            .bind(session.id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    let schedule_max_proposals =
        sqlx::query_scalar::<_, i32>("SELECT max_proposals FROM autonomy_schedules WHERE id = $1")
            .bind(session.schedule_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
            .unwrap_or(0)
            .max(0) as u32;
    let proposal_gate = proposal_gate_snapshot_in_tx(tx, session, schedule_max_proposals).await?;
    if existing_proposals == 0 && schedule_max_proposals > 0 {
        if let Some(reason) = proposal_gate.suppression_reason {
            insert_decision(
                tx,
                session.project_id,
                Some(session.schedule_id),
                Some(session.id),
                None,
                "proposals.suppressed",
                "supervisor",
                None,
                None,
                json!({
                    "reason": reason,
                    "human_queue_depth": proposal_gate.human_queue_depth,
                    "open_proposals": proposal_gate.open_proposals,
                    "max_proposals": proposal_gate.max_proposals,
                    "remaining_budget_micros": proposal_gate.remaining_budget_micros,
                }),
                format!("autonomy:decision:proposals.suppressed:{}", session.id),
                now,
            )
            .await?;
            record_autonomy_audit(
                tx,
                QueueActor::System,
                "autonomy.proposals.suppressed",
                session.project_id,
                "autonomy_session",
                session.id,
                json!({
                    "reason": reason,
                    "human_queue_depth": proposal_gate.human_queue_depth,
                    "human_queue_blocked": proposal_gate.human_queue_blocked,
                    "human_queue_backlog": proposal_gate.human_queue_backlog,
                    "open_proposals": proposal_gate.open_proposals,
                }),
            )
            .await?;
            append_autonomy_event(
                tx,
                "autonomy.proposals_suppressed",
                session.project_id,
                QueueActor::System,
                json!({
                    "session_id": session.id,
                    "reason": reason,
                    "human_queue_depth": proposal_gate.human_queue_depth,
                }),
                "autonomy_session",
                session.id,
                None,
                now,
            )
            .await?;
        } else {
            generate_deterministic_proposals_in_tx(
                tx,
                session,
                window_start,
                effective_end,
                &proposal_gate,
                schedule_max_proposals,
                now,
            )
            .await?;
        }
    }
    // Recompute the report-time snapshot after any proposal inserts so regeneration with
    // unchanged inputs produces the same report hash. The suppression decision itself stays
    // captured from the proposal-time snapshot.
    let report_gate = if proposal_gate.suppression_reason.is_some() {
        proposal_gate
    } else {
        proposal_gate_snapshot_in_tx(tx, session, schedule_max_proposals).await?
    };
    let report_body = build_report_body_in_tx(
        tx,
        session,
        terminal_state,
        Some(stop_reason),
        window_start,
        effective_end,
        &report_gate,
        now,
    )
    .await?;
    let (report_id, next_version, content_hash) =
        insert_report_version_in_tx(tx, session, &report_body, trigger, now).await?;
    let spend_micros = report_body["budget"]["spend_micros"].as_u64().unwrap_or(0);
    let loop_status_at_end: Option<String> =
        sqlx::query_scalar("SELECT state FROM project_loops WHERE project_id = $1")
            .bind(session.project_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    sqlx::query(
        "UPDATE autonomy_sessions SET state = $2, stop_reason = $3, stop_detail = $4, \
         spend_micros = $5, loop_status_at_end = $6, report_version = $7, \
         report_generated_at = $8, ended_at = $8, finalized_at = $8, updated_at = $8 \
         WHERE id = $1",
    )
    .bind(session.id)
    .bind(terminal_state)
    .bind(stop_reason)
    .bind(stop_detail)
    .bind(i64::try_from(spend_micros).map_err(|_| ApiError::internal_error())?)
    .bind(loop_status_at_end.as_deref())
    .bind(next_version)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    // Stop the project loop only when this session started it and it is still active.
    if session.loop_started_by_session {
        let loop_row = sqlx::query(
            "SELECT state, revision FROM project_loops WHERE project_id = $1 FOR UPDATE",
        )
        .bind(session.project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        if let Some(loop_row) = loop_row {
            let state: String = loop_row
                .try_get("state")
                .map_err(|_| ApiError::internal_error())?;
            let revision: i64 = loop_row
                .try_get("revision")
                .map_err(|_| ApiError::internal_error())?;
            if state == ProjectLoopState::Active.as_str()
                && let Ok(revision) = u64::try_from(revision)
            {
                let _ = crate::supervisor::set_project_loop_state_in_tx(
                    tx,
                    session.project_id,
                    ProjectLoopState::Paused,
                    Some(revision),
                    actor_account,
                    now,
                )
                .await
                .map_err(|_| ApiError::internal_error())?;
            }
        }
    }
    sqlx::query(
        "UPDATE project_loops SET active_autonomy_session_id = NULL \
         WHERE project_id = $1 AND active_autonomy_session_id = $2",
    )
    .bind(session.project_id)
    .bind(session.id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    insert_decision(
        tx,
        session.project_id,
        Some(session.schedule_id),
        Some(session.id),
        None,
        "session.reported",
        if actor_account.is_some() {
            "human"
        } else {
            "supervisor"
        },
        actor_account,
        None,
        json!({
            "report_id": report_id,
            "version": next_version,
            "state": terminal_state,
            "stop_reason": stop_reason,
            "content_hash": content_hash,
        }),
        format!(
            "autonomy:decision:session.reported:{}:v{next_version}",
            session.id
        ),
        now,
    )
    .await?;
    record_autonomy_audit(
        tx,
        actor_account.map_or(QueueActor::System, QueueActor::User),
        "autonomy.session.finalized",
        session.project_id,
        "autonomy_session",
        session.id,
        json!({
            "state": terminal_state,
            "stop_reason": stop_reason,
            "report_version": next_version,
            "spend_micros": spend_micros,
        }),
    )
    .await?;
    append_autonomy_event(
        tx,
        "autonomy.report_generated",
        session.project_id,
        actor_account.map_or(QueueActor::System, QueueActor::User),
        json!({
            "session_id": session.id,
            "report_id": report_id,
            "version": next_version,
            "state": terminal_state,
            "stop_reason": stop_reason,
        }),
        "autonomy_session",
        session.id,
        None,
        now,
    )
    .await?;
    fetch_session(tx.as_mut(), session.project_id, session.id)
        .await?
        .ok_or_else(ApiError::internal_error)
}

async fn load_schedule_for_update(
    tx: &mut Transaction<'_, Postgres>,
    schedule_id: Uuid,
) -> ApiResult<AutonomyScheduleRow> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SCHEDULE_COLUMNS} FROM autonomy_schedules WHERE id = $1 FOR UPDATE"
    )))
    .bind(schedule_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let row = row.ok_or_else(ApiError::not_found)?;
    map_schedule_row(&row)
}

async fn advance_schedule_after_occurrence(
    tx: &mut Transaction<'_, Postgres>,
    schedule: &AutonomyScheduleRow,
    skipped: bool,
    now: OffsetDateTime,
    actor: QueueActor,
) -> ApiResult<()> {
    let occurrence_count = schedule.occurrence_count.saturating_add(1);
    let consecutive_skipped = if skipped {
        schedule.consecutive_skipped.saturating_add(1)
    } else {
        0
    };
    let mut new_state = AutonomyScheduleState::Enabled;
    let mut next_occurrence = None;
    if schedule.cadence == AutonomyCadence::Once {
        new_state = AutonomyScheduleState::Completed;
    } else {
        let exhausted_max = schedule
            .max_occurrences
            .is_some_and(|max| occurrence_count >= max);
        if exhausted_max {
            new_state = AutonomyScheduleState::Completed;
        } else if consecutive_skipped >= MAX_CONSECUTIVE_SKIPPED {
            new_state = AutonomyScheduleState::Paused;
        } else {
            let computed = compute_next_occurrence(
                tx.as_mut(),
                schedule.cadence,
                &schedule.timezone,
                schedule.starts_at,
                schedule.local_time.as_deref(),
                &schedule.days_of_week,
                schedule.interval_minutes,
                schedule.ends_at,
                now,
                false,
            )
            .await?;
            next_occurrence = computed.map(|(instant, _)| instant);
            if next_occurrence.is_none() {
                new_state = AutonomyScheduleState::Completed;
            }
        }
    }
    let new_revision = schedule.revision.saturating_add(1);
    sqlx::query(
        "UPDATE autonomy_schedules SET state = $2, occurrence_count = $3, \
         consecutive_skipped = $4, next_occurrence_at = $5, revision = $6, \
         updated_by = $7, updated_at = $8 WHERE id = $1",
    )
    .bind(schedule.id)
    .bind(new_state.as_str())
    .bind(i64::from(occurrence_count))
    .bind(i64::from(consecutive_skipped))
    .bind(next_occurrence)
    .bind(i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?)
    .bind(if actor == QueueActor::System {
        "supervisor"
    } else {
        "human"
    })
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if new_state != AutonomyScheduleState::Enabled && new_state != schedule.state {
        let kind = if new_state == AutonomyScheduleState::Paused {
            "schedule.auto_paused"
        } else {
            "schedule.completed"
        };
        insert_decision(
            tx,
            schedule.project_id,
            Some(schedule.id),
            None,
            None,
            kind,
            "supervisor",
            None,
            None,
            json!({ "state": new_state.as_str(), "occurrence_count": occurrence_count }),
            format!(
                "autonomy:decision:{kind}:{}:{}",
                schedule.id, occurrence_count
            ),
            now,
        )
        .await?;
    }
    Ok(())
}

/// Runs the deterministic autonomy scheduler for all due schedules and active sessions inside
/// an existing transaction.
///
/// # Errors
///
/// Returns database/validation/queue errors wrapped in the shared API error envelope.
#[allow(clippy::too_many_lines)]
pub async fn apply_autonomy_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
) -> ApiResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(AUTONOMY_ADVISORY_LOCK_KEY)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;

    // 1. Finalize running sessions at window end or budget cap, respecting human stop/terminal.
    let running_rows = sqlx::query(
        "SELECT id FROM autonomy_sessions \
         WHERE state IN ('starting', 'running', 'finalizing') \
         ORDER BY ends_at ASC NULLS LAST, id ASC FOR UPDATE",
    )
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    for row in &running_rows {
        let session_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let sql = format!("SELECT {SESSION_COLUMNS} FROM autonomy_sessions WHERE id = $1");
        let session_row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(session_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
        let session = map_session_row(&session_row)?;
        let window_start = session.started_at.unwrap_or(session.occurrence_at);
        let window_end = session.ends_at.unwrap_or(now);
        let spend: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger \
             WHERE project_id = $1 AND occurred_at >= $2 AND occurred_at <= $3",
        )
        .bind(session.project_id)
        .bind(window_start)
        .bind(window_end.min(now.max(window_start)))
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let ledger_spend = u64::try_from(spend).unwrap_or(0);
        let total_spend = ledger_spend.saturating_add(session.proposal_spend_micros);
        let project_row = sqlx::query(
            "SELECT p.status, p.review_policy, p.deleted_at, \
                    COALESCE(pl.state, 'active') AS loop_state, \
                    pl.stop_reason AS loop_stop_reason \
             FROM projects p LEFT JOIN project_loops pl ON pl.project_id = p.id \
             WHERE p.id = $1",
        )
        .bind(session.project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let (project_active, review_policy, loop_state, loop_stop_reason) = match project_row {
            Some(row) => {
                let status: String = row
                    .try_get("status")
                    .map_err(|_| ApiError::internal_error())?;
                let deleted_at: Option<OffsetDateTime> = row
                    .try_get("deleted_at")
                    .map_err(|_| ApiError::internal_error())?;
                let review_policy: String = row
                    .try_get("review_policy")
                    .map_err(|_| ApiError::internal_error())?;
                let loop_state: String = row
                    .try_get("loop_state")
                    .map_err(|_| ApiError::internal_error())?;
                let loop_stop_reason: Option<String> = row
                    .try_get("loop_stop_reason")
                    .map_err(|_| ApiError::internal_error())?;
                (
                    status == "active" && deleted_at.is_none(),
                    review_policy,
                    loop_state,
                    loop_stop_reason,
                )
            }
            None => (false, String::new(), String::new(), None),
        };
        let (failure_streak, _) = session_failure_streak_in_tx(tx, &session, now).await?;

        if now >= window_end {
            let reason = if total_spend >= session.budget_cap_micros {
                "budget_cap"
            } else {
                "window_end"
            };
            let finalized = finalize_session_in_tx(
                tx,
                &session,
                "completed",
                reason,
                None,
                "window_end",
                now,
                None,
                None,
            )
            .await?;
            append_autonomy_event(
                tx,
                "autonomy.session_completed",
                session.project_id,
                QueueActor::System,
                json!({ "session_id": finalized.id, "stop_reason": reason }),
                "autonomy_session",
                finalized.id,
                None,
                now,
            )
            .await?;
            continue;
        }

        // Deterministic mid-session gate (old AUTONOMY §7.6): budget, repeated task-attributable
        // failures (infrastructure excluded), archived project and review-mode/policy changes.
        let stop_decision: Option<(&'static str, &'static str, Option<String>, &'static str)> =
            if total_spend >= session.budget_cap_micros {
                Some((
                    "stopped",
                    "budget_cap",
                    Some("Session budget cap reached.".to_owned()),
                    "stop",
                ))
            } else if failure_streak >= MAX_SESSION_CONSECUTIVE_FAILURES {
                Some((
                    "stopped",
                    "repeated_failure",
                    Some(format!(
                        "The last {MAX_SESSION_CONSECUTIVE_FAILURES} task-attributable terminal runs in the session window all failed."
                    )),
                    "stop",
                ))
            } else if !project_active {
                Some((
                    "stopped",
                    "project_archived",
                    Some("Project is archived.".to_owned()),
                    "stop",
                ))
            } else if review_policy != "human_approval" {
                Some((
                    "stopped",
                    "review_mode_autonomous",
                    Some(HUMAN_REVIEW_REQUIRED_MESSAGE.to_owned()),
                    "stop",
                ))
            } else if loop_state == ProjectLoopState::Paused.as_str() {
                Some((
                    "stopped",
                    "supervisor_paused",
                    Some("Project supervisor is paused.".to_owned()),
                    "stop",
                ))
            } else if loop_state == ProjectLoopState::Stopped.as_str() {
                let (mapped, detail) = match loop_stop_reason.as_deref() {
                    Some("budget_exhausted") => {
                        ("project_budget_exhausted", "Project budget exhausted.")
                    }
                    Some("repeated_failure") => (
                        "repeated_failure",
                        "Repeated task-attributable failures stopped the project loop.",
                    ),
                    Some("no_progress") => (
                        "no_progress",
                        "The project loop stopped because it made no progress.",
                    ),
                    Some("deadline") => ("supervisor_deadline", "Project loop deadline reached."),
                    Some("stopped_by_human") => (
                        "supervisor_stopped",
                        "Project supervisor was stopped by a human.",
                    ),
                    _ => ("supervisor_stopped", "Project supervisor stopped."),
                };
                Some(("stopped", mapped, Some(detail.to_owned()), "stop"))
            } else {
                None
            };

        if let Some((terminal_state, stop_reason, detail, trigger)) = stop_decision {
            let finalized = finalize_session_in_tx(
                tx,
                &session,
                terminal_state,
                stop_reason,
                detail.as_deref(),
                trigger,
                now,
                None,
                None,
            )
            .await?;
            insert_decision(
                tx,
                session.project_id,
                Some(session.schedule_id),
                Some(session.id),
                None,
                "session.stopped",
                "supervisor",
                None,
                detail.as_deref(),
                json!({
                    "state": terminal_state,
                    "reason": stop_reason,
                    "failure_streak": failure_streak,
                    "spend_micros": total_spend,
                    "review_policy": review_policy,
                    "loop_state": loop_state,
                }),
                format!(
                    "autonomy:decision:session.stopped:{}:{}",
                    session.id, stop_reason
                ),
                now,
            )
            .await?;
            record_autonomy_audit(
                tx,
                QueueActor::System,
                "autonomy.session.stopped",
                session.project_id,
                "autonomy_session",
                session.id,
                json!({
                    "reason": stop_reason,
                    "state": terminal_state,
                    "failure_streak": failure_streak,
                    "review_policy": review_policy,
                }),
            )
            .await?;
            append_autonomy_event(
                tx,
                "autonomy.session_stopped",
                session.project_id,
                QueueActor::System,
                json!({
                    "session_id": finalized.id,
                    "stop_reason": stop_reason,
                    "state": terminal_state,
                }),
                "autonomy_session",
                finalized.id,
                None,
                now,
            )
            .await?;
        }
    }

    // 2. Create occurrences for enabled due schedules.
    let due_rows = sqlx::query(
        "SELECT id FROM autonomy_schedules \
         WHERE state = 'enabled' AND next_occurrence_at IS NOT NULL AND next_occurrence_at <= $1 \
         ORDER BY next_occurrence_at ASC, id ASC FOR UPDATE",
    )
    .bind(now)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    for row in &due_rows {
        let schedule_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let schedule = load_schedule_for_update(tx, schedule_id).await?;
        let Some(occurrence) = schedule.next_occurrence_at else {
            continue;
        };
        let occurrence_count = schedule.occurrence_count.saturating_add(1);
        let beyond_max = schedule
            .max_occurrences
            .is_some_and(|max| occurrence_count > max);
        if beyond_max {
            advance_schedule_after_occurrence(tx, &schedule, false, now, QueueActor::System)
                .await?;
            continue;
        }
        let idempotency_key = format!(
            "autonomy:session:{schedule_id}:{}",
            occurrence.unix_timestamp_nanos() / 1_000_000
        );
        let (occurrence_at_local, dst_adjustment) =
            compute_occurrence_details(tx.as_mut(), &schedule, occurrence).await?;
        let duration_nanos = i128::from(schedule.duration_minutes) * 60 * 1_000_000_000;
        let ends_at = occurrence
            .checked_add(Duration::nanoseconds(
                i64::try_from(duration_nanos).unwrap_or(i64::MAX),
            ))
            .unwrap_or(occurrence);
        // Wait for a concurrent operator selection before deciding whether to create
        // an active session. Keep the loop locked until the decision commits.
        let project_policy_row = sqlx::query(
            "WITH locked_loop AS MATERIALIZED ( \
                 SELECT project_id, state, only_task_id, only_generation_job_id FROM project_loops \
                 WHERE project_id = $1 FOR UPDATE \
             ) SELECT p.status, p.review_policy, p.deleted_at, COALESCE(pl.state, 'active') AS loop_state, \
                    (pl.only_task_id IS NOT NULL OR pl.only_generation_job_id IS NOT NULL) AS task_restricted \
             FROM projects p LEFT JOIN locked_loop pl ON pl.project_id = p.id \
             WHERE p.id = $1",
        )
        .bind(schedule.project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let Some(project_row) = project_policy_row else {
            advance_schedule_after_occurrence(tx, &schedule, true, now, QueueActor::System).await?;
            continue;
        };
        let project_status: String = project_row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        let review_policy: String = project_row
            .try_get("review_policy")
            .map_err(|_| ApiError::internal_error())?;
        let deleted_at: Option<OffsetDateTime> = project_row
            .try_get("deleted_at")
            .map_err(|_| ApiError::internal_error())?;
        let loop_state: String = project_row
            .try_get("loop_state")
            .map_err(|_| ApiError::internal_error())?;
        let active_session_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM autonomy_sessions \
             WHERE project_id = $1 AND state IN ('starting', 'running', 'finalizing'))",
        )
        .bind(schedule.project_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let skip_reason: Option<(&'static str, &'static str)> =
            if deleted_at.is_some() || project_status != "active" {
                Some(("project_archived", "Project is archived or missing."))
            } else if review_policy != "human_approval" {
                Some((
                    "autonomy_requires_human_review",
                    HUMAN_REVIEW_REQUIRED_MESSAGE,
                ))
            } else if project_row
                .try_get::<bool, _>("task_restricted")
                .map_err(|_| ApiError::internal_error())?
            {
                Some((
                    "supervisor_busy",
                    "The project is restricted to a selected task or design preview.",
                ))
            } else if active_session_exists {
                Some((
                    "supervisor_busy",
                    "Another autonomy session is already active.",
                ))
            } else if loop_state == ProjectLoopState::Draining.as_str() {
                Some(("supervisor_draining", "Project loop is draining."))
            } else if loop_state == ProjectLoopState::Stopped.as_str() {
                Some(("supervisor_stopped", "Project loop is stopped."))
            } else if now >= ends_at {
                Some(("window_elapsed", "Session window elapsed before start."))
            } else {
                None
            };
        let session_id = Uuid::now_v7();
        let loop_started = skip_reason.is_none() && loop_state != ProjectLoopState::Active.as_str();
        let initial_state = if skip_reason.is_some() {
            "skipped"
        } else {
            "running"
        };
        let (stop_reason, stop_detail) = skip_reason.map_or((None, None), |(reason, detail)| {
            (Some(reason), Some(detail))
        });
        let budget_cap = schedule.budget_cap_micros.min(MAX_SESSION_BUDGET_MICROS);
        let started_at = skip_reason.is_none().then_some(now);
        let ended_at = skip_reason.is_some().then_some(now);
        let insert = sqlx::query(
            "INSERT INTO autonomy_sessions \
             (id, schedule_id, project_id, occurrence_at, occurrence_at_local, timezone, \
              dst_adjustment, idempotency_key, state, stop_reason, stop_detail, started_at, \
              ends_at, ended_at, budget_cap_micros, spend_micros, proposal_spend_micros, \
              loop_started_by_session, loop_status_at_start, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, 0, 0, \
                     $16, $17, $18, $18) \
             ON CONFLICT DO NOTHING RETURNING id",
        )
        .bind(session_id)
        .bind(schedule.id)
        .bind(schedule.project_id)
        .bind(occurrence)
        .bind(&occurrence_at_local)
        .bind(&schedule.timezone)
        .bind(&dst_adjustment)
        .bind(&idempotency_key)
        .bind(initial_state)
        .bind(stop_reason)
        .bind(stop_detail)
        .bind(started_at)
        .bind(ends_at)
        .bind(ended_at)
        .bind(i64::try_from(budget_cap).map_err(|_| ApiError::internal_error())?)
        .bind(loop_started)
        .bind(loop_state.as_str())
        .bind(now)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        if insert.is_none() {
            // Duplicate occurrence already exists; advance schedule deterministically.
            advance_schedule_after_occurrence(tx, &schedule, false, now, QueueActor::System)
                .await?;
            continue;
        }
        if skip_reason.is_some() {
            let session = fetch_session(tx.as_mut(), schedule.project_id, session_id)
                .await?
                .ok_or_else(ApiError::internal_error)?;
            // Skipped sessions still receive an immutable report for audit/handoff.
            let _ = finalize_session_in_tx(
                tx,
                &session,
                "skipped",
                stop_reason.unwrap_or("skipped"),
                stop_detail,
                "skip",
                now,
                None,
                None,
            )
            .await?;
            insert_decision(
                tx,
                schedule.project_id,
                Some(schedule.id),
                Some(session_id),
                None,
                "session.skipped",
                "supervisor",
                None,
                None,
                json!({
                    "reason": stop_reason,
                    "occurrence_at": timestamp_from_datetime(occurrence)?,
                }),
                format!("autonomy:decision:session.skipped:{session_id}"),
                now,
            )
            .await?;
            append_autonomy_event(
                tx,
                "autonomy.session_skipped",
                schedule.project_id,
                QueueActor::System,
                json!({ "session_id": session_id, "schedule_id": schedule.id, "reason": stop_reason }),
                "autonomy_session",
                session_id,
                None,
                now,
            )
            .await?;
        } else {
            if loop_started {
                let loop_row = sqlx::query(
                    "SELECT state, revision FROM project_loops WHERE project_id = $1 FOR UPDATE",
                )
                .bind(schedule.project_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?;
                if let Some(loop_row) = loop_row {
                    let state: String = loop_row
                        .try_get("state")
                        .map_err(|_| ApiError::internal_error())?;
                    let revision: i64 = loop_row
                        .try_get("revision")
                        .map_err(|_| ApiError::internal_error())?;
                    if state != ProjectLoopState::Active.as_str()
                        && let Ok(revision) = u64::try_from(revision)
                    {
                        let _ = crate::supervisor::set_project_loop_state_in_tx(
                            tx,
                            schedule.project_id,
                            ProjectLoopState::Active,
                            Some(revision),
                            None,
                            now,
                        )
                        .await
                        .map_err(|_| ApiError::internal_error())?;
                    }
                }
            }
            sqlx::query(
                "UPDATE project_loops SET active_autonomy_session_id = $2, updated_at = $3 \
                 WHERE project_id = $1",
            )
            .bind(schedule.project_id)
            .bind(session_id)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            insert_decision(
                tx,
                schedule.project_id,
                Some(schedule.id),
                Some(session_id),
                None,
                "session.started",
                "supervisor",
                None,
                None,
                json!({
                    "occurrence_at": timestamp_from_datetime(occurrence)?,
                    "ends_at": timestamp_from_datetime(ends_at)?,
                }),
                format!("autonomy:decision:session.started:{session_id}"),
                now,
            )
            .await?;
            record_autonomy_audit(
                tx,
                QueueActor::System,
                "autonomy.session.started",
                schedule.project_id,
                "autonomy_session",
                session_id,
                json!({
                    "schedule_id": schedule.id,
                    "ends_at": timestamp_from_datetime(ends_at)?,
                }),
            )
            .await?;
            append_autonomy_event(
                tx,
                "autonomy.session_started",
                schedule.project_id,
                QueueActor::System,
                json!({
                    "session_id": session_id,
                    "schedule_id": schedule.id,
                    "ends_at": timestamp_from_datetime(ends_at)?,
                }),
                "autonomy_session",
                session_id,
                None,
                now,
            )
            .await?;
        }
        let skipped = skip_reason.is_some();
        advance_schedule_after_occurrence(tx, &schedule, skipped, now, QueueActor::System).await?;
    }
    Ok(())
}

/// Runs the deterministic autonomy scheduler in its own transaction.
///
/// # Errors
///
/// Returns the shared API error envelope.
pub async fn tick(pool: &PgPool, now: OffsetDateTime) -> ApiResult<()> {
    let mut tx = pool.begin().await.map_err(|error| database_error(&error))?;
    match apply_autonomy_in_tx(&mut tx, now).await {
        Ok(()) => {
            tx.commit().await.map_err(|error| database_error(&error))?;
            Ok(())
        }
        Err(error) => {
            tracing::warn!(
                error = %redact_log_message(&format!("{error:?}")),
                "autonomy scheduler tick rolled back"
            );
            Err(error)
        }
    }
}

/// Returns whether a session state is terminal.
#[must_use]
pub fn session_is_terminal(state: &str) -> bool {
    is_terminal_state(state)
}

/// Used by tests to inspect the persisted task columns table alias.
#[must_use]
pub const fn task_columns() -> &'static str {
    TASK_COLUMNS
}
