#![allow(clippy::all, clippy::pedantic)]
//! Project working-hours schedule endpoints and supervisor loop integration.
//!
//! Routes:
//! - `GET /api/v1/projects/{project_id}/schedule`
//! - `PUT /api/v1/projects/{project_id}/schedule`
//!
//! The schedule is validated against PostgreSQL's IANA timezone database and persisted in
//! `project_schedules`. When enabled, the supervisor tick pauses an active project loop outside
//! the configured local windows and resumes only the pause it owns (`paused_by_schedule`), never
//! cancelling in-flight runs or overriding human pause, drain, budget or deploy-drain state.

use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::get;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{authorize_project, lock_and_authorize_project, require_actor};
use crate::api::http::{
    body_validation_failed, check_expected_revision, database_error, datetime_from_timestamp,
    json_ok, parse_if_match, parse_path_uuid, read_json_body, timestamp_from_datetime,
};
use crate::auth::Principal;
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult};
use crate::queue::{ProjectLoopState, ProjectLoopStopReason, ProjectLoopTransitionOptions};
use crate::supervisor::SupervisorError;
use crate::supervisor::set_project_loop_state_in_tx;

/// Maximum number of weekly windows accepted in one schedule.
pub const MAX_SCHEDULE_WINDOWS: usize = 14;
/// Default IANA timezone used when a client omits one.
pub const DEFAULT_TIMEZONE: &str = "UTC";

/// Normalized persisted schedule row.
#[derive(Debug, Clone)]
pub struct ProjectScheduleRow {
    /// Owning project.
    pub project_id: Uuid,
    /// Whether schedule gating is active.
    pub enabled: bool,
    /// IANA timezone id.
    pub timezone: String,
    /// Normalized windows JSON array (`{days,start,end}`).
    pub windows: serde_json::Value,
    /// Whether in-flight runs are allowed to finish at window end (always true).
    pub finish_in_progress: bool,
    /// Optional manual override expiry.
    pub manual_override_until: Option<OffsetDateTime>,
    /// Optimistic revision (0 when no row exists yet).
    pub revision: u64,
    /// Last updater account.
    pub updated_by: Option<Uuid>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Update timestamp.
    pub updated_at: OffsetDateTime,
}

/// One normalized weekly window in JSON responses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleWindowView {
    /// ISO weekdays (`1` Monday .. `7` Sunday), sorted unique.
    pub days: Vec<u8>,
    /// 7-bit day mask (Monday = bit 0 = 1, ..., Sunday = bit 6 = 64).
    pub day_mask: u8,
    /// Local start `HH:mm` inclusive.
    pub start: String,
    /// Local end `HH:mm` exclusive.
    pub end: String,
}

/// Schedule read model returned by `GET`/`PUT /schedule`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectScheduleView {
    /// Owning project.
    pub project_id: Uuid,
    /// Whether schedule gating is active.
    pub enabled: bool,
    /// IANA timezone id.
    pub timezone: String,
    /// Weekly local windows.
    pub windows: Vec<ScheduleWindowView>,
    /// Always true (hard stop is not supported; in-flight runs finish).
    pub finish_in_progress: bool,
    /// Optional manual override expiry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manual_override_until: Option<Timestamp>,
    /// Whether the schedule is currently open at server time.
    pub is_open_now: bool,
    /// Optimistic revision.
    pub revision: u64,
    /// Update timestamp.
    pub updated_at: Timestamp,
}

/// Request window input accepting either `days` or a day mask alias.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleWindowInput {
    /// Explicit ISO weekday list (`1..=7`).
    #[serde(default)]
    pub days: Option<Vec<u8>>,
    /// 7-bit day mask (Monday=1 .. Sunday=64).
    #[serde(default)]
    pub day_mask: Option<u8>,
    /// Alias for `day_mask`.
    #[serde(default)]
    pub days_mask: Option<u8>,
    /// Local start `HH:mm`.
    pub start: String,
    /// Local end `HH:mm`.
    pub end: String,
}

/// `PUT /api/v1/projects/{project_id}/schedule` request body.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PutProjectScheduleRequest {
    /// Whether schedule gating is active.
    #[serde(default)]
    pub enabled: bool,
    /// IANA timezone id.
    #[serde(default = "default_timezone")]
    pub timezone: String,
    /// Weekly local windows.
    #[serde(default)]
    pub windows: Vec<ScheduleWindowInput>,
    /// Must be true when provided (hard stop unsupported).
    #[serde(default)]
    pub finish_in_progress: Option<bool>,
    /// Optional manual override expiry; explicit `null` clears it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub manual_override_until: Option<Option<Timestamp>>,
    /// Optional expected current revision (alternative to `If-Match`).
    #[serde(default)]
    pub expected_revision: Option<u64>,
}

fn default_timezone() -> String {
    DEFAULT_TIMEZONE.to_owned()
}

fn deserialize_double_option<'de, D>(deserializer: D) -> Result<Option<Option<Timestamp>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<Timestamp>::deserialize(deserializer)?))
}

fn parse_hh_mm(value: &str) -> Option<(u8, u8)> {
    let bytes = value.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return None;
    }
    let hour = value[0..2].parse::<u8>().ok()?;
    let minute = value[3..5].parse::<u8>().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some((hour, minute))
}

/// Validates and normalizes one window input into persisted JSON.
fn normalize_window(
    window: &ScheduleWindowInput,
    index: usize,
    issues: &mut Vec<ValidationIssue>,
) -> Option<serde_json::Value> {
    let path = format!("/windows/{index}");
    let mut days: Vec<u8> = Vec::new();
    if let Some(list) = window.days.as_ref() {
        for day in list {
            if !(1..=7).contains(day) {
                issues.push(ValidationIssue::body(
                    format!("{path}/days"),
                    "out_of_range",
                    "Days must be ISO weekdays 1..=7.",
                ));
                return None;
            }
            days.push(*day);
        }
    } else if let Some(mask) = window.day_mask.or(window.days_mask) {
        if mask == 0 || mask > 0b0111_1111 {
            issues.push(ValidationIssue::body(
                format!("{path}/day_mask"),
                "out_of_range",
                "Day mask must set at least one of bits 0..6.",
            ));
            return None;
        }
        for bit in 0..7_u8 {
            if mask & (1 << bit) != 0 {
                days.push(bit + 1);
            }
        }
    }
    days.sort_unstable();
    days.dedup();
    if days.is_empty() {
        issues.push(ValidationIssue::body(
            format!("{path}/days"),
            "required",
            "Select at least one day.",
        ));
        return None;
    }
    let Some(start) = parse_hh_mm(window.start.trim()) else {
        issues.push(ValidationIssue::body(
            format!("{path}/start"),
            "invalid_format",
            "Start must be HH:mm.",
        ));
        return None;
    };
    let Some(end) = parse_hh_mm(window.end.trim()) else {
        issues.push(ValidationIssue::body(
            format!("{path}/end"),
            "invalid_format",
            "End must be HH:mm.",
        ));
        return None;
    };
    if start >= end {
        issues.push(ValidationIssue::body(
            format!("{path}/end"),
            "invalid_range",
            "End must be after start (windows may not cross midnight).",
        ));
        return None;
    }
    let day_mask = days.iter().fold(0_u8, |mask, day| mask | (1 << (day - 1)));
    Some(json!({
        "days": days,
        "day_mask": day_mask,
        "start": format!("{:02}:{:02}", start.0, start.1),
        "end": format!("{:02}:{:02}", end.0, end.1),
    }))
}

async fn validate_timezone(conn: &mut sqlx::PgConnection, timezone: &str) -> ApiResult<()> {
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

fn windows_to_views(windows: &serde_json::Value) -> Vec<ScheduleWindowView> {
    let mut out = Vec::new();
    if let Some(items) = windows.as_array() {
        for item in items {
            let days: Vec<u8> = item
                .get("days")
                .and_then(serde_json::Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(serde_json::Value::as_u64)
                        .filter_map(|value| u8::try_from(value).ok())
                        .collect()
                })
                .unwrap_or_default();
            let day_mask = days
                .iter()
                .fold(0_u8, |mask, day| mask | (1_u8 << (day.saturating_sub(1))));
            let start = item
                .get("start")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("00:00")
                .to_owned();
            let end = item
                .get("end")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("00:00")
                .to_owned();
            out.push(ScheduleWindowView {
                days,
                day_mask,
                start,
                end,
            });
        }
    }
    out
}

async fn load_schedule_row(
    conn: &mut sqlx::PgConnection,
    project_id: Uuid,
) -> ApiResult<Option<ProjectScheduleRow>> {
    let row = sqlx::query(
        "SELECT project_id, enabled, timezone, windows, finish_in_progress, \
         manual_override_until, revision, updated_by, created_at, updated_at \
         FROM project_schedules WHERE project_id = $1",
    )
    .bind(project_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let revision: i64 = row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    Ok(Some(ProjectScheduleRow {
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        enabled: row
            .try_get("enabled")
            .map_err(|_| ApiError::internal_error())?,
        timezone: row
            .try_get("timezone")
            .map_err(|_| ApiError::internal_error())?,
        windows: row
            .try_get("windows")
            .map_err(|_| ApiError::internal_error())?,
        finish_in_progress: row
            .try_get("finish_in_progress")
            .map_err(|_| ApiError::internal_error())?,
        manual_override_until: row
            .try_get("manual_override_until")
            .map_err(|_| ApiError::internal_error())?,
        revision: u64::try_from(revision).map_err(|_| ApiError::internal_error())?,
        updated_by: row
            .try_get("updated_by")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
    }))
}

async fn schedule_view(
    state: &AppState,
    row: Option<ProjectScheduleRow>,
    project_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<ProjectScheduleView> {
    let Some(row) = row else {
        return Ok(ProjectScheduleView {
            project_id,
            enabled: false,
            timezone: DEFAULT_TIMEZONE.to_owned(),
            windows: Vec::new(),
            finish_in_progress: true,
            manual_override_until: None,
            is_open_now: true,
            revision: 0,
            updated_at: timestamp_from_datetime(now)?,
        });
    };
    let open: bool = sqlx::query_scalar("SELECT atrium_schedule_open($1, $2, $3, $4)")
        .bind(&row.timezone)
        .bind(&row.windows)
        .bind(row.manual_override_until)
        .bind(now)
        .fetch_one(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    Ok(ProjectScheduleView {
        project_id,
        enabled: row.enabled,
        timezone: row.timezone,
        windows: windows_to_views(&row.windows),
        finish_in_progress: row.finish_in_progress,
        manual_override_until: row
            .manual_override_until
            .map(timestamp_from_datetime)
            .transpose()?,
        is_open_now: !row.enabled || open,
        revision: row.revision,
        updated_at: timestamp_from_datetime(row.updated_at)?,
    })
}

async fn get_schedule(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let now = state.auth().now();
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let row = load_schedule_row(&mut conn, project_id).await?;
    let revision = row.as_ref().map(|row| row.revision);
    let view = schedule_view(&state, row, project_id, now).await?;
    json_ok(&view, revision)
}

async fn put_schedule(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectUpdate,
        &["project:write"],
    )
    .await?;
    let if_match = parse_if_match(request.headers())?;
    let body: PutProjectScheduleRequest = read_json_body(request).await?;
    let mut issues = Vec::new();
    if body.timezone.chars().count() > 100 {
        issues.push(ValidationIssue::body(
            "/timezone",
            "too_long",
            "Must be at most 100 characters.",
        ));
    }
    if body.windows.len() > MAX_SCHEDULE_WINDOWS {
        issues.push(ValidationIssue::body(
            "/windows",
            "too_long",
            format!("At most {MAX_SCHEDULE_WINDOWS} windows are allowed."),
        ));
    }
    if body.finish_in_progress == Some(false) {
        issues.push(ValidationIssue::body(
            "/finish_in_progress",
            "invalid_value",
            "Hard stop is not supported; in-flight runs must be allowed to finish.",
        ));
    }
    if body.enabled && body.windows.is_empty() {
        issues.push(ValidationIssue::body(
            "/windows",
            "required",
            "At least one window is required when the schedule is enabled.",
        ));
    }
    let mut normalized = Vec::with_capacity(body.windows.len());
    for (index, window) in body.windows.iter().enumerate() {
        if let Some(value) = normalize_window(window, index, &mut issues) {
            normalized.push(value);
        }
    }
    if !issues.is_empty() {
        return Err(body_validation_failed(issues));
    }
    validate_timezone(tx.as_mut(), &body.timezone).await?;
    let current_row: Option<ProjectScheduleRow> = {
        let row = sqlx::query(
            "SELECT project_id, enabled, timezone, windows, finish_in_progress, \
             manual_override_until, revision, updated_by, created_at, updated_at \
             FROM project_schedules WHERE project_id = $1 FOR UPDATE",
        )
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        match row {
            None => None,
            Some(row) => {
                let revision: i64 = row
                    .try_get("revision")
                    .map_err(|_| ApiError::internal_error())?;
                Some(ProjectScheduleRow {
                    project_id: row
                        .try_get("project_id")
                        .map_err(|_| ApiError::internal_error())?,
                    enabled: row
                        .try_get("enabled")
                        .map_err(|_| ApiError::internal_error())?,
                    timezone: row
                        .try_get("timezone")
                        .map_err(|_| ApiError::internal_error())?,
                    windows: row
                        .try_get("windows")
                        .map_err(|_| ApiError::internal_error())?,
                    finish_in_progress: row
                        .try_get("finish_in_progress")
                        .map_err(|_| ApiError::internal_error())?,
                    manual_override_until: row
                        .try_get("manual_override_until")
                        .map_err(|_| ApiError::internal_error())?,
                    revision: u64::try_from(revision).map_err(|_| ApiError::internal_error())?,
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
        }
    };
    let current_revision = current_row.as_ref().map_or(0, |row| row.revision);
    check_expected_revision(body.expected_revision, if_match, current_revision)?;
    let now = state.auth().now();
    let manual_override_until = match &body.manual_override_until {
        Some(value) => value.map(datetime_from_timestamp).transpose()?,
        None => current_row
            .as_ref()
            .and_then(|row| row.manual_override_until),
    };
    let windows_json = serde_json::Value::Array(normalized);
    let new_revision = current_revision.saturating_add(1);
    sqlx::query(
        "INSERT INTO project_schedules \
         (project_id, enabled, timezone, windows, finish_in_progress, manual_override_until, \
          revision, updated_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, true, $5, $6, $7, $8, $8) \
         ON CONFLICT (project_id) DO UPDATE SET \
            enabled = EXCLUDED.enabled, timezone = EXCLUDED.timezone, windows = EXCLUDED.windows, \
            finish_in_progress = true, manual_override_until = EXCLUDED.manual_override_until, \
            revision = EXCLUDED.revision, updated_by = EXCLUDED.updated_by, \
            updated_at = EXCLUDED.updated_at",
    )
    .bind(project_id)
    .bind(body.enabled)
    .bind(&body.timezone)
    .bind(&windows_json)
    .bind(manual_override_until)
    .bind(i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?)
    .bind(actor.account_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let row = load_schedule_row(tx.as_mut(), project_id).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    // Wake the supervisor so schedule transitions apply immediately on next tick.
    crate::supervisor::wake(crate::supervisor::WakeReason::LoopChanged);
    let view = schedule_view(&state, row, project_id, now).await?;
    json_ok(&view, Some(new_revision))
}

/// Applies working-hours gating to project loops inside an existing supervisor transaction.
///
/// Only loops paused by the schedule itself are resumed; human pauses, draining loops, deploy
/// drain, budgets and in-flight runs are never overridden. Returns the number of loop transitions.
///
/// # Errors
///
/// Returns supervisor storage/queue errors.
pub async fn apply_schedules_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
) -> Result<usize, SupervisorError> {
    let rows = sqlx::query(
        "SELECT ps.project_id, ps.enabled, \
                atrium_schedule_open(ps.timezone, ps.windows, ps.manual_override_until, $1) AS open_now \
         FROM project_schedules ps \
         JOIN projects p ON p.id = ps.project_id \
         WHERE p.status = 'active' AND p.deleted_at IS NULL \
           AND (ps.enabled OR EXISTS ( \
                SELECT 1 FROM project_loops pl \
                WHERE pl.project_id = ps.project_id AND pl.paused_by_schedule)) \
         ORDER BY ps.project_id FOR UPDATE OF ps",
    )
    .bind(now)
    .fetch_all(tx.as_mut())
    .await?;
    let mut transitions = 0_usize;
    for row in &rows {
        let project_id: Uuid = row.try_get("project_id")?;
        let enabled: bool = row.try_get("enabled")?;
        let open_now: bool = row.try_get("open_now")?;
        let loop_row = sqlx::query(
            "SELECT state, revision, paused_by_schedule, \
             (only_task_id IS NOT NULL OR only_generation_job_id IS NOT NULL) \
               AND (deadline_at IS NULL OR deadline_at <= $2) AS scope_expired \
             FROM project_loops \
             WHERE project_id = $1 FOR UPDATE",
        )
        .bind(project_id)
        .bind(now)
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(loop_row) = loop_row else {
            continue;
        };
        let state_raw: String = loop_row.try_get("state")?;
        let revision_i64: i64 = loop_row.try_get("revision")?;
        let revision = u64::try_from(revision_i64).unwrap_or(0);
        let paused_by_schedule: bool = loop_row.try_get("paused_by_schedule")?;
        let state = ProjectLoopState::parse(&state_raw).unwrap_or(ProjectLoopState::Active);
        if loop_row.try_get::<bool, _>("scope_expired")?
            && (state == ProjectLoopState::Active
                || (state == ProjectLoopState::Paused && paused_by_schedule))
        {
            crate::supervisor::apply_project_loop_transition_in_tx(
                tx,
                project_id,
                ProjectLoopState::Stopped,
                Some(revision),
                None,
                now,
                &ProjectLoopTransitionOptions {
                    stop_reason: Some(ProjectLoopStopReason::Deadline),
                    stop_detail: Some("The selection's deadline was reached.".into()),
                    ..ProjectLoopTransitionOptions::default()
                },
            )
            .await?;
            transitions = transitions.saturating_add(1);
            continue;
        }
        let should_pause = enabled && !open_now;
        if should_pause {
            if state == ProjectLoopState::Active {
                let _ = set_project_loop_state_in_tx(
                    tx,
                    project_id,
                    ProjectLoopState::Paused,
                    Some(revision),
                    None,
                    now,
                )
                .await?;
                sqlx::query(
                    "UPDATE project_loops SET paused_by_schedule = true WHERE project_id = $1",
                )
                .bind(project_id)
                .execute(tx.as_mut())
                .await?;
                transitions = transitions.saturating_add(1);
            }
            // A human-paused, draining or stopped loop is left untouched.
        } else if state == ProjectLoopState::Paused && paused_by_schedule {
            // Inside window, disabled schedule, or manual override active: release only our pause.
            let _ = set_project_loop_state_in_tx(
                tx,
                project_id,
                ProjectLoopState::Active,
                Some(revision),
                None,
                now,
            )
            .await?;
            transitions = transitions.saturating_add(1);
        }
    }
    Ok(transitions)
}

/// Returns true when the project schedule is currently closed for claims.
///
/// A missing/disabled schedule is always open.
///
/// # Errors
///
/// Returns API database errors.
pub async fn schedule_closed_at(
    conn: &mut sqlx::PgConnection,
    project_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<bool> {
    let closed: bool = sqlx::query_scalar(
        "SELECT EXISTS ( \
            SELECT 1 FROM project_schedules ps \
            WHERE ps.project_id = $1 AND ps.enabled \
              AND NOT atrium_schedule_open(ps.timezone, ps.windows, ps.manual_override_until, $2) \
         )",
    )
    .bind(project_id)
    .bind(now)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    Ok(closed)
}

/// Returns the schedule router merged by `build_router`.
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/schedule",
            get(get_schedule).put(put_schedule),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}
