//! Non-review failure handling for run completion: infrastructure retries on the separate budget
//! and configuration blocks without consuming a task attempt.
//!
//! All decisions flow through `atrium_core::AttemptBudget` / `FailureReason` classification;
//! this module persists the resulting statuses with the P2-01 guarded transaction helpers and
//! emits events/audit atomically.

use atrium_contracts::runs::FailureSummaryView;
use atrium_contracts::worker::{CommandError, RunTaskFailure};
use atrium_core::{
    AttemptBudget, FailureReason, RunFailureClassifier, RunStatus, TaskStatus,
    is_configuration_agent_error_code, is_provider_auth_error_code,
    verification_unavailable_retry_delay_ms,
};
use serde_json::{Map, Value, json};
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::QueueActor;
use crate::queue::parse_failure_reason;
use crate::queue::rows::{TASK_COLUMNS, map_task_row};
use crate::queue::tx::{
    enqueue_retry_in_tx, ensure_project_loop_in_tx, lock_run_in_tx, lock_task_in_tx,
    record_audit_in_tx, transition_run_in_tx, transition_task_in_tx,
};
use crate::queue::{
    NewEvent, QueueError, RunTransitionInput, TaskRecord, TaskTransitionInput, append_event_in_tx,
};
use crate::runs::evidence::{append_run_event_in_tx, redact_bounded};

/// Classifies a persisted failed/timed-out/cancelled run using the shared core classifier.
///
/// Infrastructure-shaped failures (worker/OpenCode offline, worktree repair, locked worktree DLL
/// verify copies `MSB3026`/`MSB3027`, timeouts, lease expiry/loss) are excluded from the repeated
/// failure streak in both the supervisor loop and autonomy mid-session gates. A persisted
/// `failure_class = infrastructure` marker always wins; unknown legacy reasons are not
/// infrastructure.
#[must_use]
pub(crate) fn persisted_run_is_task_attributable(
    failure_reason: Option<&str>,
    failure_class: Option<&str>,
    feedback: Option<&str>,
) -> bool {
    if failure_class == Some(atrium_core::FailureClass::Infrastructure.as_str())
        || failure_class == Some(atrium_core::FailureClass::ReviewRejection.as_str())
        || failure_class == Some(atrium_core::FailureClass::Configuration.as_str())
    {
        return false;
    }
    match failure_reason {
        Some(raw) => match parse_failure_reason(raw) {
            Some(reason) => {
                let class = RunFailureClassifier::classify(reason, feedback);
                class.counts_toward_failure_streak()
            }
            None => true,
        },
        None => true,
    }
}

/// Stable attention reason and pause reason for an expired/revoked provider sign-in.
pub(crate) const PROVIDER_AUTH_REQUIRED_REASON: &str = "provider_auth_required";
/// Number of consecutive global configuration failures before the project loop is paused.
pub(crate) const MAX_CONSECUTIVE_CONFIGURATION_FAILURES: u32 = 3;
/// Bounded operator next step for an expired/revoked provider sign-in.
pub(crate) const PROVIDER_AUTH_NEXT_STEP: &str = "Check the affected worker's provider sign-in. If needed, reconnect it in OpenCode (Connect again). With the loop stopped, unblock the task and check Ready status, budget and selected scope. Only resume the approved scope with authorization. No task attempt was consumed.";
/// Bounded operator next step for a repeated global provider configuration failure.
pub(crate) const PROVIDER_CONFIG_NEXT_STEP: &str = "Fix the provider configuration in OpenCode. With the loop stopped, unblock the task and check Ready status, budget and selected scope. Only resume the approved scope with authorization. No task attempt was consumed.";

/// Source of a configuration failure, used to separate project-local configuration blocks from
/// global provider auth/configuration failures that affect every task in the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ConfigurationKind {
    /// Project-local configuration (missing verify command, malformed reviewer output, ...).
    #[default]
    Local,
    /// Global provider configuration (for example `provider.config`).
    ProviderConfig,
    /// Expired/revoked provider sign-in (`provider.auth`, expired `ChatGPT` sign-in, ...).
    ProviderAuth,
}

impl ConfigurationKind {
    /// True when the failure indicates an expired/revoked provider sign-in.
    #[must_use]
    pub(crate) const fn is_provider_auth(self) -> bool {
        matches!(self, Self::ProviderAuth)
    }

    /// True when the failure is a global provider configuration/auth failure.
    #[must_use]
    pub(crate) const fn is_global(self) -> bool {
        !matches!(self, Self::Local)
    }

    fn from_details(details: &Map<String, Value>) -> Self {
        if diagnostics_provider_auth(details) {
            Self::ProviderAuth
        } else if diagnostics_configuration_agent_error(details) {
            Self::ProviderConfig
        } else {
            Self::Local
        }
    }

    /// Old workers sometimes compacted only one copy of the diagnostics.
    /// A specific sign-in marker takes priority over a generic config marker.
    pub(super) fn with_receipt(self, result: &Value) -> Self {
        let inner = super::projection::task_result(result);
        [
            result.pointer("/error/details"),
            inner.pointer("/failure/diagnostics"),
            inner.pointer("/reviewer/failure/details"),
        ]
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .map(Self::from_details)
        .fold(self, |kind, other| match (kind, other) {
            (Self::ProviderAuth, _) | (_, Self::ProviderAuth) => Self::ProviderAuth,
            (Self::ProviderConfig, _) | (_, Self::ProviderConfig) => Self::ProviderConfig,
            _ => Self::Local,
        })
    }
}

fn diagnostic_error_code<'a>(details: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    details.get(key).and_then(Value::as_str)
}

/// True when structured worker diagnostics explicitly flag an expired/revoked provider sign-in.
///
/// Accepts the explicit `provider_auth_required` boolean or a provider-scoped error code on either
/// the upstream `opencode_error_code` or the worker-normalized `configuration_error_code` (used
/// for code-less recognized provider diagnostics).
#[must_use]
pub(crate) fn diagnostics_provider_auth(details: &Map<String, Value>) -> bool {
    if details
        .get("provider_auth_required")
        .and_then(Value::as_bool)
        == Some(true)
    {
        return true;
    }
    ["opencode_error_code", "configuration_error_code"]
        .into_iter()
        .filter_map(|key| diagnostic_error_code(details, key))
        .any(is_provider_auth_error_code)
}

/// True when structured worker diagnostics identify a global provider auth/config error.
#[must_use]
pub(crate) fn diagnostics_configuration_agent_error(details: &Map<String, Value>) -> bool {
    diagnostics_provider_auth(details)
        || ["opencode_error_code", "configuration_error_code"]
            .into_iter()
            .filter_map(|key| diagnostic_error_code(details, key))
            .any(is_configuration_agent_error_code)
}

/// Classifies an upstream provider auth/config failure from a `CommandError`'s structured
/// worker diagnostics (`provider_auth_required` / `opencode_error_code` /
/// `configuration_error_code`).
///
/// Error text is never inspected here: task output, verify logs and legacy free-text messages can
/// mention auth words without being an upstream provider configuration failure.
#[must_use]
pub(crate) fn command_error_configuration_kind(error: &CommandError) -> ConfigurationKind {
    ConfigurationKind::from_details(&error.details)
}

/// Classifies an upstream provider auth/config failure from `RunTaskFailure` structured worker
/// diagnostics (`provider_auth_required` / `opencode_error_code` / `configuration_error_code`),
/// never from freeform text.
#[must_use]
pub(crate) fn run_task_failure_configuration_kind(failure: &RunTaskFailure) -> ConfigurationKind {
    ConfigurationKind::from_details(&failure.diagnostics)
}

/// True when a stored `run_task` command result envelope carries structured provider-auth
/// diagnostics (task failure or reviewer failure). Freeform message text is never consulted.
#[must_use]
pub(crate) fn stored_result_provider_auth_required(result: &Value) -> bool {
    ConfigurationKind::Local
        .with_receipt(result)
        .is_provider_auth()
}

/// Extracts the bounded failure message from a stored `run_task` command result envelope.
#[must_use]
pub(crate) fn stored_result_failure_message(result: &Value) -> Option<String> {
    let inner = super::projection::task_result(result);
    let message = inner
        .get("failure")
        .and_then(|failure| failure.get("message"))
        .and_then(Value::as_str)
        .or_else(|| {
            inner
                .get("reviewer")
                .and_then(|reviewer| reviewer.get("failure"))
                .and_then(|failure| failure.get("message"))
                .and_then(Value::as_str)
        })
        .or_else(|| {
            result
                .get("error")
                .and_then(|error| error.get("message"))
                .and_then(Value::as_str)
        });
    message
        .map(|text| redact_bounded(text, 1_000))
        .filter(|text| !text.trim().is_empty())
}

// Cancelled runs have no failure columns. Older run_task receipts can still
// contain the withdrawn handler failure alongside the final delivery error.
fn cancelled_lease_loss(status: RunStatus, receipt: &Value) -> Option<FailureSummaryView> {
    let error = receipt.get("error")?;
    if status != RunStatus::Cancelled
        || receipt.get("status")?.as_str()? != "cancelled"
        || error.get("code")?.as_str()? != FailureReason::LeaseLost.as_str()
    {
        return None;
    }
    Some(FailureSummaryView {
        class: atrium_core::FailureClass::Infrastructure.into(),
        reason: FailureReason::LeaseLost.into(),
        message: error
            .get("message")
            .and_then(Value::as_str)
            .map(|text| redact_bounded(text, 1_000))
            .filter(|text| !text.trim().is_empty()),
        provider_auth_required: false,
        merge_reconciliation_required: false,
    })
}

/// HTTP and MCP need the same diagnosis even if the latest event page is
/// incomplete. Only the server's command history establishes a merge attempt.
pub(crate) async fn failure_summary(
    pool: &PgPool,
    run: &crate::queue::RunRecord,
    result: Option<&Value>,
) -> Result<Option<FailureSummaryView>, QueueError> {
    let (Some(class), Some(reason)) = (run.failure_class, run.failure_reason) else {
        return Ok(result.and_then(|receipt| cancelled_lease_loss(run.status, receipt)));
    };
    let merge_reconciliation_required = class.is_infrastructure()
        && crate::queue::tx::unconfirmed_merge(pool, run.task_id, Some(run.id)).await?;
    Ok(Some(FailureSummaryView {
        class: class.into(),
        reason: reason.into(),
        message: result.and_then(stored_result_failure_message),
        provider_auth_required: matches!(
            reason,
            FailureReason::ReviewerConfigFailed
                | FailureReason::ConfigurationFailed
                | FailureReason::OpencodeFailed
        ) && run_provider_auth_required_for_evidence(pool, run.id, result)
            .await?,
        merge_reconciliation_required,
    }))
}

/// Resolves whether a run requires provider re-authentication from structured diagnostics: the
/// stored worker result envelope first, then the persisted `run.configuration_blocked` event.
///
/// # Errors
///
/// Returns database errors from the event lookup.
async fn run_provider_auth_required_for_evidence(
    pool: &PgPool,
    run_id: Uuid,
    latest_result: Option<&Value>,
) -> Result<bool, QueueError> {
    if latest_result.is_some_and(stored_result_provider_auth_required) {
        return Ok(true);
    }
    let from_event: bool = sqlx::query_scalar(
        "SELECT EXISTS( \
            SELECT 1 FROM events \
            WHERE run_id = $1 AND type = 'run.event' \
              AND payload->>'event_type' = 'run.configuration_blocked' \
              AND (payload->>'provider_auth_required' = 'true' \
                   OR payload->>'attention_reason' = 'provider_auth_required') \
         )",
    )
    .bind(run_id)
    .fetch_one(pool)
    .await?;
    Ok(from_event)
}

/// Chooses the persisted task attention reason for a configuration block.
///
/// Provider auth failures use the dedicated `provider_auth_required` reason so the Hub shows a
/// re-login action; other configuration failures keep their typed failure-reason label.
#[must_use]
pub(crate) fn configuration_attention_reason(
    reason: FailureReason,
    kind: ConfigurationKind,
) -> &'static str {
    if kind.is_provider_auth() {
        PROVIDER_AUTH_REQUIRED_REASON
    } else if reason.class().is_configuration() {
        reason.as_str()
    } else {
        FailureReason::ConfigurationFailed.as_str()
    }
}

/// Blocks a task/run for a configuration failure without consuming the claimed agent attempt.
///
/// `AttemptBudget::apply_failure` refunds the current claim and preserves the infrastructure
/// counter. The run transitions to `Failed` with the configuration failure classification.
///
/// # Errors
///
/// Returns conflict/not-found/database errors from the locking/transition helpers.
#[allow(clippy::too_many_lines)]
pub(crate) async fn apply_configuration_block_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
    task_id: Uuid,
    reason: FailureReason,
    message: Option<&str>,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    apply_configuration_block_with_kind_in_tx(
        tx,
        run_id,
        task_id,
        reason,
        message,
        ConfigurationKind::Local,
        actor,
        now,
    )
    .await
}

/// Blocks a task/run for a configuration failure with an explicit failure source.
///
/// Global provider auth/configuration failures also advance the project's consecutive global
/// configuration failure gate and pause the project loop once the threshold is reached, with a
/// clear operator reason/next step instead of exhausting task infrastructure attempts.
///
/// # Errors
///
/// Same as [`apply_configuration_block_in_tx`].
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub(crate) async fn apply_configuration_block_with_kind_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
    task_id: Uuid,
    reason: FailureReason,
    message: Option<&str>,
    kind: ConfigurationKind,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let task = lock_task_in_tx(tx, task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    let run = lock_run_in_tx(tx, run_id)
        .await?
        .ok_or(QueueError::NotFound("run"))?;
    if run.task_id != task.id {
        return Err(QueueError::Validation(
            "Failure run must belong to the task.",
        ));
    }
    if task.status != TaskStatus::Running {
        return Err(QueueError::Conflict("Task is not running."));
    }
    if run.status.is_terminal() {
        return Err(QueueError::Conflict("Run already finished."));
    }
    let resolution = task.attempt_budget().apply_failure(reason, message);
    if !resolution.failure_class.is_configuration() || !resolution.is_blocked() {
        return Err(QueueError::Internal(
            "configuration failure did not resolve to a block",
        ));
    }
    let provider_auth = kind.is_provider_auth();
    let attention_reason = configuration_attention_reason(reason, kind);
    let next_step = match kind {
        ConfigurationKind::ProviderAuth => Some(PROVIDER_AUTH_NEXT_STEP),
        ConfigurationKind::ProviderConfig => Some(PROVIDER_CONFIG_NEXT_STEP),
        ConfigurationKind::Local => None,
    };
    let updated_task = transition_task_in_tx(
        tx,
        &TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(TaskStatus::Running),
            expected_revision: Some(task.revision),
            to: resolution.next_status,
            reason: Some(attention_reason.to_owned()),
            attempt_budget: Some(resolution.budget),
            actor,
            now,
        },
    )
    .await?;
    let diagnostic = message.map(|text| redact_bounded(text, 1_000));
    let updated_run = transition_run_in_tx(
        tx,
        &RunTransitionInput {
            run_id: run.id,
            expected_status: Some(run.status),
            expected_revision: Some(run.revision),
            to: RunStatus::Failed,
            failure_reason: Some(reason),
            failure_feedback: message.map(str::to_owned),
            failure_message: diagnostic.clone(),
            actor,
            now,
        },
    )
    .await?;
    append_run_event_in_tx(
        tx,
        task.project_id,
        task.id,
        run.id,
        run.worker_id,
        "run.configuration_blocked",
        json!({
            "failure_reason": reason.as_str(),
            "failure_class": "configuration",
            "attention_reason": attention_reason,
            "provider_auth_required": provider_auth,
            "next_step": next_step,
            "message": diagnostic,
            "attempts_used": updated_task.attempts_used,
            "infra_attempts": updated_task.infra_attempts,
            "attempt_refunded": true,
            "task_status": updated_task.status.as_str(),
        }),
        actor,
        now,
        Some(updated_run.revision),
    )
    .await?;
    record_audit_in_tx(
        tx,
        actor,
        "run.configuration_blocked",
        Some(task.project_id),
        "run",
        run.id,
        json!({
            "task_id": task.id,
            "failure_reason": reason.as_str(),
            "attention_reason": attention_reason,
            "provider_auth_required": provider_auth,
            "attempts_used": updated_task.attempts_used,
            "infra_attempts": updated_task.infra_attempts,
        }),
    )
    .await?;
    if kind.is_global() {
        record_global_configuration_failure_in_tx(
            tx,
            task.project_id,
            task.id,
            run.id,
            kind,
            diagnostic.as_deref(),
            actor,
            now,
        )
        .await?;
    }
    Ok(())
}

/// Records a global provider configuration/auth failure and pauses the project loop after the
/// repeated-failure threshold with a clear operator reason and next step.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub(crate) async fn record_global_configuration_failure_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    kind: ConfigurationKind,
    diagnostic: Option<&str>,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let existing = sqlx::query(
        "SELECT state, revision, consecutive_configuration_failures \
         FROM project_loops WHERE project_id = $1 FOR UPDATE",
    )
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let (state, revision, previous_count) = if let Some(row) = existing {
        let state: String = row.try_get("state")?;
        let revision: i64 = row.try_get("revision")?;
        let count: i32 = row.try_get("consecutive_configuration_failures")?;
        (
            state,
            u64::try_from(revision).unwrap_or(0),
            u32::try_from(count.max(0)).unwrap_or(0),
        )
    } else {
        let loop_record = ensure_project_loop_in_tx(tx, project_id, now).await?;
        ("active".to_owned(), loop_record.revision, 0)
    };
    let next_count = previous_count.saturating_add(1);
    let should_pause = next_count >= MAX_CONSECUTIVE_CONFIGURATION_FAILURES && state == "active";
    if should_pause {
        let (pause_reason, next_step) = if kind.is_provider_auth() {
            (PROVIDER_AUTH_REQUIRED_REASON, PROVIDER_AUTH_NEXT_STEP)
        } else {
            (
                FailureReason::ConfigurationFailed.as_str(),
                PROVIDER_CONFIG_NEXT_STEP,
            )
        };
        let detail = match diagnostic.map(str::trim).filter(|text| !text.is_empty()) {
            Some(diagnostic) => format!("{} ({})", next_step, redact_bounded(diagnostic, 800)),
            None => next_step.to_owned(),
        };
        let detail = redact_bounded(&detail, 2_000);
        let updated = sqlx::query(
            "UPDATE project_loops SET state = 'paused', pause_reason = $1, pause_detail = $2, \
             consecutive_configuration_failures = $3, revision = revision + 1, updated_by = NULL, \
             paused_by_schedule = false, updated_at = $4 \
             WHERE project_id = $5 AND revision = $6 RETURNING revision",
        )
        .bind(pause_reason)
        .bind(&detail)
        .bind(i32::try_from(next_count).unwrap_or(i32::MAX))
        .bind(now)
        .bind(project_id)
        .bind(i64::try_from(revision).map_err(|_| QueueError::Internal("loop revision"))?)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::RevisionConflict { current: revision })?;
        let new_revision = u64::try_from(updated.try_get::<i64, _>("revision")?).unwrap_or(0);
        sqlx::query("DELETE FROM supervisor_project_drains WHERE project_id = $1")
            .bind(project_id)
            .execute(tx.as_mut())
            .await?;
        let payload = json!({
            "state": "paused",
            "pause_reason": pause_reason,
            "pause_detail": detail,
            "reason": pause_reason,
            "next_step": next_step,
            "consecutive_configuration_failures": next_count,
            "task_id": task_id,
            "run_id": run_id,
        });
        let event = NewEvent::new("loop.updated", Some(project_id), actor, payload, now)
            .with_resource("project_loop", project_id.to_string(), Some(new_revision));
        append_event_in_tx(tx, &event).await?;
        record_audit_in_tx(
            tx,
            actor,
            "loop.configuration_paused",
            Some(project_id),
            "project_loop",
            project_id,
            json!({
                "reason": pause_reason,
                "pause_detail": detail,
                "consecutive_configuration_failures": next_count,
                "task_id": task_id,
                "run_id": run_id,
            }),
        )
        .await?;
    } else if state == "active" {
        sqlx::query(
            "UPDATE project_loops SET consecutive_configuration_failures = $1, updated_at = $2 \
             WHERE project_id = $3",
        )
        .bind(i32::try_from(next_count).unwrap_or(i32::MAX))
        .bind(now)
        .bind(project_id)
        .execute(tx.as_mut())
        .await?;
    }
    Ok(())
}

/// Resets the consecutive global configuration failure counter after a successful run.
///
/// # Errors
///
/// Returns database errors.
pub(crate) async fn reset_configuration_failure_streak_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    _now: OffsetDateTime,
) -> Result<(), QueueError> {
    sqlx::query(
        "UPDATE project_loops SET consecutive_configuration_failures = 0 \
         WHERE project_id = $1 AND consecutive_configuration_failures > 0",
    )
    .bind(project_id)
    .execute(tx.as_mut())
    .await?;
    Ok(())
}

/// Applies an infrastructure-shaped failure on the separate infrastructure budget.
///
/// `AttemptBudget::apply_failure` refunds the claimed agent attempt, increments the
/// infrastructure counter and returns the task to `Ready` until that budget is exhausted, then
/// blocks with `infrastructure_exhausted`. A replacement `run_task` command is enqueued
/// idempotently when the task returns to `Ready`. The run transitions to the supplied terminal
/// status (`Failed` for failed results, `Cancelled` for worker-cancelled results).
///
/// # Errors
///
/// Returns conflict/not-found/database/enqueue errors.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub(crate) async fn apply_infrastructure_failure_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
    task_id: Uuid,
    reason: FailureReason,
    feedback: Option<&str>,
    message: Option<&str>,
    run_terminal: RunStatus,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if !matches!(run_terminal, RunStatus::Failed | RunStatus::Cancelled) {
        return Err(QueueError::Internal(
            "infrastructure failure requires a terminal run status",
        ));
    }
    let task = lock_task_in_tx(tx, task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    let run = lock_run_in_tx(tx, run_id)
        .await?
        .ok_or(QueueError::NotFound("run"))?;
    if run.task_id != task.id {
        return Err(QueueError::Validation(
            "Failure run must belong to the task.",
        ));
    }
    // A review can lose the exact evidence the run was verified
    // against. Its caller has excluded any merge that has already started.
    let superseded_review = task.status == TaskStatus::Review
        && reason == FailureReason::ArtifactIoFailed
        && actor == QueueActor::System
        && (task.design_handoff_id.is_some()
            || crate::visual::evidence::required(tx.as_mut(), task.id).await?);
    if task.status != TaskStatus::Running && !superseded_review {
        return Err(QueueError::Conflict("Task is not running."));
    }
    if run.status.is_terminal() {
        return Err(QueueError::Conflict("Run already finished."));
    }
    let resolution = task.attempt_budget().apply_failure(reason, feedback);
    if !resolution.failure_class.is_infrastructure() {
        return Err(QueueError::Internal(
            "infrastructure failure was classified as non-infrastructure",
        ));
    }
    let adopted = crate::queue::tx::verified_existing_head(tx, run.id)
        .await?
        .is_some();
    let transition_reason = if resolution.next_status == TaskStatus::Blocked {
        "infrastructure_exhausted".to_owned()
    } else if adopted {
        "verify_existing_failed".to_owned()
    } else {
        reason.as_str().to_owned()
    };
    let mut updated_task = transition_task_in_tx(
        tx,
        &TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(task.status),
            expected_revision: Some(task.revision),
            to: if adopted {
                TaskStatus::Blocked
            } else {
                resolution.next_status
            },
            reason: Some(transition_reason),
            attempt_budget: Some(resolution.budget),
            actor,
            now,
        },
    )
    .await?;
    let diagnostic = message.map(|text| redact_bounded(text, 1_000));
    let updated_run = transition_run_in_tx(
        tx,
        &RunTransitionInput {
            run_id: run.id,
            expected_status: Some(run.status),
            expected_revision: Some(run.revision),
            to: run_terminal,
            failure_reason: (run_terminal == RunStatus::Failed).then_some(reason),
            failure_feedback: feedback.map(str::to_owned),
            failure_message: diagnostic.clone(),
            actor,
            now,
        },
    )
    .await?;
    let mut next_command_id = None;
    let waiting_for_evidence = crate::queue::evidence::held(tx, &updated_task).await?;
    let admission_deferred = updated_task.status == TaskStatus::Ready
        && waiting_for_evidence.is_none()
        && (updated_task.design_handoff_id.is_some() || superseded_review)
        && !crate::design::handoff::try_lock_admission(tx, &updated_task).await?;
    if updated_task.status == TaskStatus::Ready
        && waiting_for_evidence.is_none()
        && !admission_deferred
    {
        next_command_id = enqueue_retry_in_tx(tx, &mut updated_task, actor, now).await?;
    }
    let retry_delay_ms = (reason == FailureReason::VerificationUnavailable
        && next_command_id.is_some())
    .then(|| verification_unavailable_retry_delay_ms(updated_task.infra_attempts));
    let retry_available_at =
        if let (Some(command_id), Some(delay_ms)) = (next_command_id, retry_delay_ms) {
            let available_at = now + time::Duration::milliseconds(delay_ms);
            sqlx::query(
                "UPDATE worker_commands SET available_at = $1 \
             WHERE id = $2 AND status = 'queued'",
            )
            .bind(available_at)
            .bind(command_id)
            .execute(tx.as_mut())
            .await?;
            Some(available_at)
        } else {
            None
        };
    let outcome = if next_command_id.is_some() {
        "auto_takeover"
    } else if resolution.is_blocked() {
        "budget_blocked"
    } else {
        "no_action"
    };
    append_run_event_in_tx(
        tx,
        task.project_id,
        task.id,
        run.id,
        run.worker_id,
        "run.infrastructure_failure",
        json!({
            "failure_reason": reason.as_str(),
            "failure_class": "infrastructure",
            "outcome": outcome,
            "message": diagnostic,
            "attempts_used": updated_task.attempts_used,
            "infra_attempts": updated_task.infra_attempts,
            "infra_budget_exhausted": resolution.is_blocked(),
            "task_status": updated_task.status.as_str(),
            "run_status": updated_run.status.as_str(),
            "next_command_id": next_command_id,
            "retry_delay_ms": retry_delay_ms,
            "retry_available_at_ms": retry_available_at.and_then(|at| {
                i64::try_from(at.unix_timestamp_nanos() / 1_000_000).ok()
            }),
            "next_step": if outcome == "budget_blocked" {
                "Infrastructure budget is exhausted and the task is blocked for a human. Check the worker/connection, then unblock the task."
            } else if outcome == "auto_takeover" && retry_delay_ms.is_some() {
                "The task was requeued automatically without consuming a task attempt; the verification step will retry after the backoff."
            } else if outcome == "auto_takeover" {
                "The task was requeued automatically without consuming a task attempt; a worker will take over."
            } else if let Some(reason) = waiting_for_evidence {
                reason
            } else if admission_deferred {
                "The task is Ready. The supervisor will retry admission after the concurrent update."
            } else {
                "No task attempt was consumed (the claimed attempt was refunded) and no replacement command was enqueued because the task is no longer running. Review the task state and worker or infrastructure health."
            },
        }),
        actor,
        now,
        Some(updated_run.revision),
    )
    .await?;
    record_audit_in_tx(
        tx,
        actor,
        "run.infrastructure_failure",
        Some(task.project_id),
        "run",
        run.id,
        json!({
            "task_id": task.id,
            "failure_reason": reason.as_str(),
            "task_status": updated_task.status.as_str(),
            "run_status": updated_run.status.as_str(),
            "attempts_used": updated_task.attempts_used,
            "infra_attempts": updated_task.infra_attempts,
            "next_command_id": next_command_id,
            "retry_delay_ms": retry_delay_ms,
        }),
    )
    .await?;
    Ok(())
}

/// Persists attempt accounting for a lost worker lease whose task already left `Running`.
///
/// The worker claim spent one agent attempt; lease loss is an infrastructure failure, so the
/// claimed agent attempt is refunded and the infrastructure counter is incremented without
/// changing the task's current status or enqueueing a replacement command.
///
/// # Errors
///
/// Returns revision/database errors; emits `task.updated` and audit rows.
pub(crate) async fn record_refunded_infrastructure_attempt_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    budget: AttemptBudget,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<TaskRecord, QueueError> {
    let agent_attempts =
        i32::try_from(budget.agent_attempts).map_err(|_| QueueError::Internal("attempts"))?;
    let infra_attempts = i32::try_from(budget.infrastructure_attempts)
        .map_err(|_| QueueError::Internal("infra attempts"))?;
    let sql = format!(
        "UPDATE tasks SET attempts_used = $1, infra_attempts = $2, revision = revision + 1, \
         updated_by = COALESCE($3, updated_by), updated_at = $4 \
         WHERE id = $5 AND revision = $6 RETURNING {TASK_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(agent_attempts)
        .bind(infra_attempts)
        .bind(actor.account_id())
        .bind(now)
        .bind(task.id)
        .bind(i64::try_from(task.revision).map_err(|_| QueueError::Internal("revision"))?)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::RevisionConflict {
            current: task.revision,
        })?;
    let updated = map_task_row(&row)?;
    let event = NewEvent::new(
        "task.updated",
        Some(task.project_id),
        actor,
        json!({
            "changed_fields": ["attempts_used", "infra_attempts"],
            "attempts_used": updated.attempts_used,
            "infra_attempts": updated.infra_attempts,
        }),
        now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), Some(updated.revision));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        actor,
        "task.infra_attempt_recorded",
        Some(task.project_id),
        "task",
        task.id,
        json!({
            "attempts_used": updated.attempts_used,
            "infra_attempts": updated.infra_attempts,
            "max_infra_attempts": updated.max_infra_attempts,
            "refunded_agent_attempt": true,
        }),
    )
    .await?;
    Ok(updated)
}

/// Persists an infrastructure-budget increment for a merge retry while the task stays in
/// `Review` (a merge failure never refunds the already-spent successful run attempt).
///
/// # Errors
///
/// Returns revision/database errors; emits `task.updated` and audit rows.
pub(crate) async fn record_merge_infra_attempt_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    budget: AttemptBudget,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<TaskRecord, QueueError> {
    let infra_attempts = i32::try_from(budget.infrastructure_attempts)
        .map_err(|_| QueueError::Internal("infra attempts"))?;
    let sql = format!(
        "UPDATE tasks SET infra_attempts = $1, revision = revision + 1, \
         updated_by = COALESCE($2, updated_by), updated_at = $3 \
         WHERE id = $4 AND revision = $5 RETURNING {TASK_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(infra_attempts)
        .bind(actor.account_id())
        .bind(now)
        .bind(task.id)
        .bind(i64::try_from(task.revision).map_err(|_| QueueError::Internal("revision"))?)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::RevisionConflict {
            current: task.revision,
        })?;
    let updated = map_task_row(&row)?;
    let event = NewEvent::new(
        "task.updated",
        Some(task.project_id),
        actor,
        json!({ "changed_fields": ["infra_attempts"], "infra_attempts": updated.infra_attempts }),
        now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), Some(updated.revision));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        actor,
        "task.infra_attempt_recorded",
        Some(task.project_id),
        "task",
        task.id,
        json!({
            "infra_attempts": updated.infra_attempts,
            "max_infra_attempts": updated.max_infra_attempts,
        }),
    )
    .await?;
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use atrium_contracts::domain::FailureReason as WireFailureReason;

    #[test]
    fn cancelled_lease_loss_requires_the_final_delivery_code() {
        let mut receipt = json!({
            "status":"cancelled",
            "error":{"code":"cancelled","message":"lease_lost","details":{"provider_auth_required":true}},
            "result":{"failure":{"reason":"lease_lost","message":"obsolete"},
                      "reviewer":{"failure":{"message":"obsolete reviewer"}}}
        });
        assert!(cancelled_lease_loss(RunStatus::Cancelled, &receipt).is_none());
        receipt["error"]["code"] = json!("lease_lost");
        receipt["error"]["message"] = Value::Null;
        let summary = cancelled_lease_loss(RunStatus::Cancelled, &receipt).unwrap();
        assert_eq!(summary.reason, WireFailureReason::LeaseLost);
        assert_eq!(summary.message, None);
        assert!(!summary.provider_auth_required && !summary.merge_reconciliation_required);
        for status in [RunStatus::Failed, RunStatus::Succeeded, RunStatus::Running] {
            assert!(cancelled_lease_loss(status, &receipt).is_none());
        }
        receipt["status"] = json!("failed");
        assert!(cancelled_lease_loss(RunStatus::Cancelled, &receipt).is_none());
        let expiry = json!({"failure_reason":"lease_lost"});
        assert!(cancelled_lease_loss(RunStatus::Cancelled, &expiry).is_none());
    }

    #[test]
    fn recovery_guidance_checks_readiness_before_resuming() {
        for step in [PROVIDER_AUTH_NEXT_STEP, PROVIDER_CONFIG_NEXT_STEP] {
            let step = step.to_ascii_lowercase();
            let unblock = step.find("unblock").unwrap();
            let resume = step.find("resume").unwrap();
            assert!(unblock < resume, "{step}");
            assert!(step[unblock..resume].contains("ready"));
            assert!(step[unblock..resume].contains("budget"));
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn provider_auth_configuration_attention_requires_relogin() {
        let expired = "OpenCode agent failed: This ChatGPT sign-in has expired or was revoked. Connect again.";
        assert_eq!(
            configuration_attention_reason(
                FailureReason::ConfigurationFailed,
                ConfigurationKind::ProviderAuth
            ),
            PROVIDER_AUTH_REQUIRED_REASON
        );
        assert_eq!(
            configuration_attention_reason(
                FailureReason::ReviewerConfigFailed,
                ConfigurationKind::ProviderAuth
            ),
            PROVIDER_AUTH_REQUIRED_REASON
        );
        assert_eq!(
            configuration_attention_reason(
                FailureReason::ConfigurationFailed,
                ConfigurationKind::Local
            ),
            "configuration_failed"
        );
        assert_eq!(
            configuration_attention_reason(
                FailureReason::ReviewerConfigFailed,
                ConfigurationKind::Local
            ),
            "reviewer_config_failed"
        );
        assert!(PROVIDER_AUTH_NEXT_STEP.contains("Connect again"));
        assert!(PROVIDER_AUTH_NEXT_STEP.contains("No task attempt was consumed"));
        assert_eq!(MAX_CONSECUTIVE_CONFIGURATION_FAILURES, 3);

        let mut code_only = Map::new();
        code_only.insert("opencode_error_code".to_owned(), json!("provider.auth"));
        assert!(diagnostics_provider_auth(&code_only));
        // Code-only structured diagnostics classify without any provider text in the message.
        assert_eq!(
            command_error_configuration_kind(&CommandError {
                code: "opencode_config_invalid".to_owned(),
                classification: atrium_contracts::domain::ProtocolFailureClass::Infrastructure,
                retryable: false,
                message: "OpenCode agent failed: upstream request failed".to_owned(),
                details: code_only.clone(),
            }),
            ConfigurationKind::ProviderAuth
        );
        assert_eq!(
            run_task_failure_configuration_kind(&RunTaskFailure {
                reason: WireFailureReason::OpencodeFailed,
                classification: atrium_contracts::domain::ProtocolFailureClass::Task,
                message: "OpenCode agent failed: upstream request failed".to_owned(),
                diagnostics: code_only.clone(),
                retryable: false,
            }),
            ConfigurationKind::ProviderAuth
        );
        let mut bool_only = Map::new();
        bool_only.insert("provider_auth_required".to_owned(), json!(true));
        assert_eq!(
            run_task_failure_configuration_kind(&RunTaskFailure {
                reason: WireFailureReason::ReviewerConfigFailed,
                classification: atrium_contracts::domain::ProtocolFailureClass::Task,
                message: "Reviewer was unavailable: request failed".to_owned(),
                diagnostics: bool_only,
                retryable: false,
            }),
            ConfigurationKind::ProviderAuth
        );
        let mut config_details = Map::new();
        config_details.insert("opencode_error_code".to_owned(), json!("provider.config"));
        assert_eq!(
            run_task_failure_configuration_kind(&RunTaskFailure {
                reason: WireFailureReason::OpencodeFailed,
                classification: atrium_contracts::domain::ProtocolFailureClass::Task,
                message: "upstream request failed".to_owned(),
                diagnostics: config_details,
                retryable: false,
            }),
            ConfigurationKind::ProviderConfig
        );
        // Code-less recognized provider diagnostics arrive with the normalized configuration marker
        // and no upstream `opencode_error_code`.
        let mut codeless_auth = Map::new();
        codeless_auth.insert(
            "configuration_error_code".to_owned(),
            json!("provider.auth"),
        );
        assert_eq!(
            run_task_failure_configuration_kind(&RunTaskFailure {
                reason: WireFailureReason::ConfigurationFailed,
                classification: atrium_contracts::domain::ProtocolFailureClass::Infrastructure,
                message: "OpenCode agent failed: upstream request failed".to_owned(),
                diagnostics: codeless_auth.clone(),
                retryable: false,
            }),
            ConfigurationKind::ProviderAuth
        );
        assert!(diagnostics_provider_auth(&codeless_auth));
        let mut codeless_config = Map::new();
        codeless_config.insert(
            "configuration_error_code".to_owned(),
            json!("provider.config"),
        );
        assert_eq!(
            command_error_configuration_kind(&CommandError {
                code: "opencode_config_invalid".to_owned(),
                classification: atrium_contracts::domain::ProtocolFailureClass::Infrastructure,
                retryable: false,
                message: "OpenCode agent failed: upstream request failed".to_owned(),
                details: codeless_config.clone(),
            }),
            ConfigurationKind::ProviderConfig
        );
        assert!(!diagnostics_provider_auth(&codeless_config));
        // Freeform text without structured diagnostics never classifies, even on agent/reviewer
        // error codes and even when the exact expired sign-in sentence is present.
        for code in [
            "opencode_config_invalid",
            "opencode_failed",
            "reviewer_config_failed",
            "reviewer_failure",
        ] {
            assert_eq!(
                command_error_configuration_kind(&CommandError {
                    code: code.to_owned(),
                    classification: atrium_contracts::domain::ProtocolFailureClass::Task,
                    retryable: false,
                    message: expired.to_owned(),
                    details: Map::new(),
                }),
                ConfigurationKind::Local,
                "command error code {code}"
            );
        }
        assert_eq!(
            run_task_failure_configuration_kind(&RunTaskFailure {
                reason: WireFailureReason::VerifyFailed,
                classification: atrium_contracts::domain::ProtocolFailureClass::Task,
                message: expired.to_owned(),
                diagnostics: Map::new(),
                retryable: false,
            }),
            ConfigurationKind::Local
        );
        for reason in [
            WireFailureReason::OpencodeFailed,
            WireFailureReason::ReviewerConfigFailed,
        ] {
            assert_eq!(
                run_task_failure_configuration_kind(&RunTaskFailure {
                    reason,
                    classification: atrium_contracts::domain::ProtocolFailureClass::Task,
                    message: expired.to_owned(),
                    diagnostics: Map::new(),
                    retryable: false,
                }),
                ConfigurationKind::Local,
                "run failure reason {reason:?}"
            );
        }
        // Non-boolean flags, false flags and generic provider error codes do not classify.
        for (key, value) in [
            ("provider_auth_required", json!(false)),
            ("provider_auth_required", json!("true")),
            ("opencode_error_code", json!("ProviderError")),
            ("opencode_error_code", json!("auth")),
            ("configuration_error_code", json!("ProviderError")),
            ("configuration_error_code", json!("opencode_config_invalid")),
        ] {
            let mut details = Map::new();
            details.insert(key.to_owned(), value);
            assert_eq!(
                command_error_configuration_kind(&CommandError {
                    code: "opencode_failed".to_owned(),
                    classification: atrium_contracts::domain::ProtocolFailureClass::Task,
                    retryable: false,
                    message: expired.to_owned(),
                    details,
                }),
                ConfigurationKind::Local,
                "{key}"
            );
        }
        // Legacy `opencode_failed` command errors carrying structured provider diagnostics map to
        // configuration; exact diagnostic text without diagnostics stays task-attributable.
        assert_eq!(
            crate::review::policy::map_command_error_reason(&CommandError {
                code: "opencode_failed".to_owned(),
                classification: atrium_contracts::domain::ProtocolFailureClass::Task,
                retryable: false,
                message: "upstream request failed".to_owned(),
                details: code_only.clone(),
            }),
            FailureReason::ConfigurationFailed
        );
        assert_eq!(
            crate::review::policy::map_command_error_reason(&CommandError {
                code: "opencode_failed".to_owned(),
                classification: atrium_contracts::domain::ProtocolFailureClass::Task,
                retryable: false,
                message: expired.to_owned(),
                details: Map::new(),
            }),
            FailureReason::OpencodeFailed
        );
    }

    #[test]
    fn stored_result_provider_auth_diagnostics_are_structured_only() {
        let expired = "OpenCode agent failed: This ChatGPT sign-in has expired or was revoked. Connect again.";
        let code_only_result = json!({
            "result": {
                "failure": {
                    "reason": "opencode_failed",
                    "message": "OpenCode agent failed: upstream request failed",
                    "diagnostics": { "opencode_error_code": "provider.auth" }
                }
            },
            "error": {
                "code": "opencode_config_invalid",
                "message": "OpenCode agent failed: upstream request failed",
                "details": { "opencode_error_code": "provider.auth" }
            }
        });
        assert!(stored_result_provider_auth_required(&code_only_result));
        assert_eq!(
            stored_result_failure_message(&code_only_result).as_deref(),
            Some("OpenCode agent failed: upstream request failed")
        );
        assert!(stored_result_provider_auth_required(&json!({
            "result": {
                "reviewer": {
                    "failure": {
                        "code": "reviewer_config_failed",
                        "message": "Reviewer was unavailable: request failed",
                        "details": { "provider_auth_required": true }
                    }
                }
            }
        })));
        // Text-only legacy result messages are not structured diagnostics.
        let text_only = json!({
            "result": {
                "failure": {
                    "reason": "configuration_failed",
                    "message": expired,
                    "diagnostics": {}
                }
            },
            "error": {
                "message": expired,
                "details": {}
            }
        });
        assert!(!stored_result_provider_auth_required(&text_only));
        assert!(!stored_result_provider_auth_required(&json!({
            "result": { "failure": { "diagnostics": { "provider_auth_required": false } } }
        })));
    }
}
