//! Model availability pauses, administrator warnings and recovery tracking (AT-S12).
//!
//! When a worker cannot run the deterministic effective model required for a task role or for the
//! independent reviewer, the queued command stays paused (task remains `Ready`, no run/attempt is
//! created) and active project managers/global admins receive an idempotent notification naming
//! the role and worker. A later compatible claim resolves the pause without changing models.

use atrium_contracts::ids::{CommandId, ProjectId, TaskId, WorkerId};
use atrium_contracts::model_defaults::{
    EffectiveModel, ModelAvailabilityPauseView, ModelAvailabilityReason, ModelAvailabilityStatus,
    ModelAvailabilityView,
};
use atrium_contracts::visual::NotificationKind;
use serde_json::{Value, json};
use sqlx::{PgConnection, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::http::{database_error, internal_error, timestamp_from_datetime};
use crate::audit::{AuditActor, AuditOutcome, AuditRecord, AuditRepository};
use crate::error::{ApiError, ApiResult};
use crate::visual::{NewNotification, create_notification_in_tx};

/// Input for recording or refreshing one active model availability pause.
#[derive(Debug, Clone)]
pub(crate) struct ModelPauseInput<'a> {
    /// Owning project.
    pub project_id: Uuid,
    /// Affected task (remains Ready).
    pub task_id: Uuid,
    /// Bounded task title for notification context.
    pub task_title: &'a str,
    /// Queued command that remains paused.
    pub command_id: Uuid,
    /// Worker that could not satisfy the model requirement.
    pub worker_id: Uuid,
    /// Worker display name.
    pub worker_name: &'a str,
    /// Effective team used for the model resolution.
    pub team_id: Option<Uuid>,
    /// Deterministic agent resolved for the failing requirement, when one exists.
    pub agent_id: Option<Uuid>,
    /// Role key whose requirement failed.
    pub role_key: &'a str,
    /// Required model reference when known.
    pub required_model: Option<&'a str>,
    /// Reviewer model reference considered for the task.
    pub reviewer_model: Option<&'a str>,
    /// Failure reason.
    pub reason: ModelAvailabilityReason,
}

/// Parses the optional worker-offered model catalog from capabilities JSON.
///
/// `None` means the worker did not report a catalog (legacy/unknown); `Some(vec![])` means it
/// explicitly advertises no models.
#[must_use]
pub(crate) fn worker_offered_models(capabilities: &Value) -> Option<Vec<String>> {
    let models = capabilities.get("opencode")?.get("models")?;
    let array = models.as_array()?;
    Some(
        array
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

/// Returns true when the worker's advertised catalog satisfies the effective selection.
///
/// A worker advertising a bare `provider/id` matches any variant of that model; an advertised
/// entry with `#variant` matches only the exact full reference. `worker_default` selections have
/// no explicit model and are always satisfiable.
#[must_use]
pub(crate) fn model_is_offered(offered: &[String], selection: &EffectiveModel) -> bool {
    let Some(base) = selection.model.as_deref() else {
        return true;
    };
    let full = selection
        .full_reference()
        .unwrap_or_else(|| base.to_owned());
    offered.iter().any(|entry| {
        let candidate = entry.trim();
        candidate == full || (!candidate.contains('#') && candidate == base)
    })
}

/// Validate both phases before an attempt. An omitted catalog is unknown for legacy workers.
pub(crate) fn check_requirements(
    offered: Option<&[String]>,
    agent: Option<EffectiveModel>,
    reviewer: Option<EffectiveModel>,
    escalation: Option<&str>,
) -> Result<(EffectiveModel, EffectiveModel), (ModelAvailabilityReason, Option<String>)> {
    use ModelAvailabilityReason::{
        AgentModelMissing, AgentModelNotOffered, ReviewerModelMissing, ReviewerModelNotOffered,
    };
    let agent = agent.ok_or((AgentModelMissing, None))?;
    let reviewer = reviewer.ok_or((ReviewerModelMissing, None))?;
    if let Some(catalog) = offered {
        if let Some(target) = escalation {
            // Opt-in escalation requires an exact advertisement, including the variant.
            if !catalog.iter().any(|entry| entry == target) {
                return Err((AgentModelNotOffered, Some(target.to_owned())));
            }
        } else if !model_is_offered(catalog, &agent) {
            return Err((AgentModelNotOffered, agent.full_reference()));
        }
        if !model_is_offered(catalog, &reviewer) {
            return Err((ReviewerModelNotOffered, reviewer.full_reference()));
        }
    }
    Ok((agent, reviewer))
}

/// Resolves the human-readable role name for a role key/team, falling back to a title-cased key.
///
/// # Errors
///
/// Returns a redacted database/internal error when the lookup fails.
pub(crate) async fn resolve_role_name_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    team_id: Option<Uuid>,
    role_key: &str,
) -> ApiResult<String> {
    let name: Option<String> = sqlx::query_scalar(
        "SELECT name FROM roles \
         WHERE project_id = $1 AND key = $2 AND status = 'active' \
           AND (team_id IS NOT DISTINCT FROM $3 OR team_id IS NULL) \
         ORDER BY (team_id IS NOT DISTINCT FROM $3) DESC NULLS LAST, created_at ASC, id ASC \
         LIMIT 1",
    )
    .bind(project_id)
    .bind(role_key)
    .bind(team_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(name
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| humanize_role_key(role_key)))
}

fn humanize_role_key(role_key: &str) -> String {
    let parts = role_key
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>();
    if parts.is_empty() {
        return "Unknown role".to_owned();
    }
    parts.join(" ")
}

/// Renders the administrator notification for one recipient locale (EN fallback, Czech when the
/// account preference locale is `cs`). Only the template is localized; the stored role name,
/// worker name, task title and model reference are inserted verbatim and redacted downstream.
fn model_notification_text(
    locale: &str,
    role_name: &str,
    worker_name: &str,
    required_model: Option<&str>,
    task_title: &str,
    reason: ModelAvailabilityReason,
) -> (String, String) {
    let missing = matches!(
        reason,
        ModelAvailabilityReason::AgentModelMissing | ModelAvailabilityReason::ReviewerModelMissing
    );
    if locale == "cs" {
        let model_label = required_model.unwrap_or("předepsaný model");
        let title = if missing {
            format!("Chybí model pro roli {role_name} na workeru {worker_name}")
        } else {
            format!("Model není dostupný pro roli {role_name} na workeru {worker_name}")
        };
        let summary = if missing {
            format!(
                "Role {role_name} na workeru {worker_name} má chybějící konfiguraci modelu pro úkol \"{task_title}\". Pozastaven je pouze tento úkol; žádný pokus nebyl spotřebován."
            )
        } else {
            format!(
                "Role {role_name} na workeru {worker_name} vyžaduje {model_label} pro úkol \"{task_title}\", ale model není dostupný. Pozastaven je pouze tento úkol; žádný pokus nebyl spotřebován."
            )
        };
        return (title, summary);
    }
    let model_label = required_model.unwrap_or("the prescribed model");
    let title = format!("Model unavailable for {role_name} on {worker_name}");
    let summary = if missing {
        format!(
            "Role {role_name} on worker {worker_name} has a missing model configuration for task \"{task_title}\". Only this task is paused; no attempt was consumed."
        )
    } else {
        format!(
            "Role {role_name} on worker {worker_name} requires {model_label} for task \"{task_title}\" but the model is not available. Only this task is paused; no attempt was consumed."
        )
    };
    (title, summary)
}

/// Records or refreshes an active pause and creates one idempotent administrator notification with
/// the role name and worker name when the pause is new or its requirement changed.
///
/// # Errors
///
/// Returns database/internal errors when persistence, notification or audit writes fail.
#[allow(clippy::too_many_lines)]
pub(crate) async fn record_model_pause_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &ModelPauseInput<'_>,
    now: OffsetDateTime,
) -> ApiResult<Uuid> {
    let role_name =
        resolve_role_name_in_tx(tx, input.project_id, input.team_id, input.role_key).await?;
    let required_model = input
        .required_model
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let reviewer_model = input
        .reviewer_model
        .map(str::trim)
        .filter(|v| !v.is_empty());

    let existing = sqlx::query(
        "SELECT id, role_key, reason, COALESCE(required_model, '') AS required_model, \
                COALESCE(reviewer_model, '') AS reviewer_model \
         FROM model_availability_pauses \
         WHERE command_id = $1 AND worker_id = $2 AND status = 'active' \
         ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE",
    )
    .bind(input.command_id)
    .bind(input.worker_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;

    if let Some(row) = existing {
        let existing_id: Uuid = row
            .try_get("id")
            .map_err(|error| internal_error("model pause id decode failed", &error))?;
        let existing_role: String = row
            .try_get("role_key")
            .map_err(|error| internal_error("model pause role decode failed", &error))?;
        let existing_reason: String = row
            .try_get("reason")
            .map_err(|error| internal_error("model pause reason decode failed", &error))?;
        let existing_model: String = row
            .try_get("required_model")
            .map_err(|error| internal_error("model pause model decode failed", &error))?;
        let existing_reviewer: String = row
            .try_get("reviewer_model")
            .map_err(|error| internal_error("model pause reviewer decode failed", &error))?;
        let matches = existing_role == input.role_key
            && existing_reason == input.reason.as_str()
            && existing_model == required_model.unwrap_or("")
            && existing_reviewer == reviewer_model.unwrap_or("");
        if matches {
            sqlx::query(
                "UPDATE model_availability_pauses \
                 SET worker_name = $2, role_name = $3, team_id = $4, agent_id = $5, updated_at = $6 \
                 WHERE id = $1",
            )
            .bind(existing_id)
            .bind(input.worker_name)
            .bind(&role_name)
            .bind(input.team_id)
            .bind(input.agent_id)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            return Ok(existing_id);
        }
        sqlx::query(
            "UPDATE model_availability_pauses \
             SET status = 'resolved', resolved_at = $2, updated_at = $2 \
             WHERE command_id = $1 AND worker_id = $3 AND status = 'active'",
        )
        .bind(input.command_id)
        .bind(now)
        .bind(input.worker_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    }

    let pause_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO model_availability_pauses \
         (id, project_id, task_id, command_id, worker_id, worker_name, role_key, role_name, \
          team_id, agent_id, required_model, reviewer_model, reason, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, 'active', $14, $14)",
    )
    .bind(pause_id)
    .bind(input.project_id)
    .bind(input.task_id)
    .bind(input.command_id)
    .bind(input.worker_id)
    .bind(input.worker_name)
    .bind(input.role_key)
    .bind(&role_name)
    .bind(input.team_id)
    .bind(input.agent_id)
    .bind(required_model)
    .bind(reviewer_model)
    .bind(input.reason.as_str())
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;

    let recipients: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT DISTINCT a.id, \
                CASE WHEN LOWER(COALESCE(p.preferences->>'locale', 'en')) = 'cs' \
                     THEN 'cs' ELSE 'en' END AS locale \
         FROM accounts a \
         LEFT JOIN project_memberships m ON m.account_id = a.id AND m.project_id = $1 \
         LEFT JOIN account_preferences p ON p.account_id = a.id \
         WHERE a.status = 'active' \
           AND (a.global_role IN ('owner', 'admin') OR m.role = 'manager') \
         ORDER BY a.id ASC",
    )
    .bind(input.project_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    for (account_id, locale) in recipients {
        let (title, summary) = model_notification_text(
            &locale,
            &role_name,
            input.worker_name,
            required_model,
            input.task_title,
            input.reason,
        );
        create_notification_in_tx(
            tx,
            &NewNotification {
                account_id,
                project_id: Some(input.project_id),
                task_id: Some(input.task_id),
                run_id: None,
                round_id: None,
                capture_id: None,
                kind: NotificationKind::System,
                title,
                summary,
                dedupe_key: Some(format!("model_unavailable:{pause_id}")),
                now,
            },
        )
        .await?;
    }

    let record = AuditRecord::custom(
        AuditActor::worker(input.worker_id),
        "model.availability.paused",
    )
    .with_outcome(AuditOutcome::Success)
    .with_project_id(input.project_id)
    .with_target_ref("task", input.task_id)
    .with_metadata(json!({
        "pause_id": pause_id,
        "task_id": input.task_id,
        "command_id": input.command_id,
        "worker_id": input.worker_id,
        "worker_name": input.worker_name,
        "role_key": input.role_key,
        "role_name": role_name,
        "team_id": input.team_id,
        "agent_id": input.agent_id,
        "required_model": required_model,
        "reviewer_model": reviewer_model,
        "reason": input.reason.as_str(),
    }));
    AuditRepository::record_in_tx(tx, &record)
        .await
        .map_err(|error| internal_error("model availability audit failed", &error))?;
    Ok(pause_id)
}

/// Closes active pauses when a command is claimed or cancelled, preserving the reporting
/// worker in metadata and attributing the resolution to the actor who performed it.
///
/// # Errors
///
/// Returns database/internal errors when persistence or audit writes fail.
pub(crate) async fn resolve_command_pauses_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
    actor: AuditActor,
    now: OffsetDateTime,
) -> ApiResult<u64> {
    let rows = sqlx::query(
        "UPDATE model_availability_pauses \
         SET status = 'resolved', resolved_at = $2, updated_at = $2 \
         WHERE command_id = $1 AND status = 'active' \
         RETURNING id, project_id, task_id, role_key, role_name, worker_id, worker_name, \
                   required_model, reason",
    )
    .bind(command_id)
    .bind(now)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let resolved = u64::try_from(rows.len()).unwrap_or(0);
    for row in rows {
        let id: Uuid = row
            .try_get("id")
            .map_err(|error| internal_error("model pause id decode failed", &error))?;
        let project_id: Uuid = row
            .try_get("project_id")
            .map_err(|error| internal_error("model pause project decode failed", &error))?;
        let task_id: Uuid = row
            .try_get("task_id")
            .map_err(|error| internal_error("model pause task decode failed", &error))?;
        let role_key: String = row
            .try_get("role_key")
            .map_err(|error| internal_error("model pause role decode failed", &error))?;
        let role_name: String = row
            .try_get("role_name")
            .map_err(|error| internal_error("model pause role name decode failed", &error))?;
        let worker_id: Option<Uuid> = row
            .try_get("worker_id")
            .map_err(|error| internal_error("model pause worker decode failed", &error))?;
        let worker_name: String = row
            .try_get("worker_name")
            .map_err(|error| internal_error("model pause worker name decode failed", &error))?;
        let required_model: Option<String> = row
            .try_get("required_model")
            .map_err(|error| internal_error("model pause model decode failed", &error))?;
        let reason: String = row
            .try_get("reason")
            .map_err(|error| internal_error("model pause reason decode failed", &error))?;
        let record = AuditRecord::custom(actor.clone(), "model.availability.resolved")
            .with_outcome(AuditOutcome::Success)
            .with_project_id(project_id)
            .with_target_ref("task", task_id)
            .with_metadata(json!({
                "pause_id": id,
                "command_id": command_id,
                "task_id": task_id,
                "worker_id": worker_id,
                "worker_name": worker_name,
                "role_key": role_key,
                "role_name": role_name,
                "required_model": required_model,
                "reason": reason,
            }));
        AuditRepository::record_in_tx(tx, &record)
            .await
            .map_err(|error| {
                internal_error("model availability resolution audit failed", &error)
            })?;
    }
    Ok(resolved)
}

/// Lists model availability pauses for a project (active only unless `include_resolved`).
///
/// # Errors
///
/// Returns database/internal errors when the query or timestamp conversion fails.
pub(crate) async fn list_project_pauses(
    conn: &mut PgConnection,
    project_id: Uuid,
    team_ids: &[Uuid],
    include_resolved: bool,
    now: OffsetDateTime,
) -> ApiResult<ModelAvailabilityView> {
    let rows = sqlx::query(
        "SELECT p.id, p.project_id, p.task_id, t.title AS task_title, p.team_id, p.agent_id, \
                p.command_id, p.worker_id, p.worker_name, p.role_key, p.role_name, \
                p.required_model, p.reviewer_model, p.reason, p.status, p.created_at, \
                p.updated_at, p.resolved_at \
         FROM model_availability_pauses p \
         JOIN tasks t ON t.id = p.task_id AND t.project_id = p.project_id AND t.deleted_at IS NULL \
         WHERE p.project_id = $1 AND ($2 OR p.status = 'active') \
           AND (cardinality($3::uuid[]) = 0 OR (p.team_id = ANY($3) AND t.team_id = ANY($3))) \
         ORDER BY p.created_at DESC, p.id DESC LIMIT 200",
    )
    .bind(project_id)
    .bind(include_resolved)
    .bind(team_ids)
    .fetch_all(conn)
    .await
    .map_err(|error| database_error(&error))?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let id: Uuid = row
            .try_get("id")
            .map_err(|error| internal_error("model pause id decode failed", &error))?;
        let task_id: Uuid = row
            .try_get("task_id")
            .map_err(|error| internal_error("model pause task decode failed", &error))?;
        let task_title: String = row
            .try_get("task_title")
            .map_err(|error| internal_error("model pause task title decode failed", &error))?;
        let team_id: Option<Uuid> = row
            .try_get("team_id")
            .map_err(|error| internal_error("model pause team_id decode failed", &error))?;
        let agent_id: Option<Uuid> = row
            .try_get("agent_id")
            .map_err(|error| internal_error("model pause agent_id decode failed", &error))?;
        let command_id: Option<Uuid> = row
            .try_get("command_id")
            .map_err(|error| internal_error("model pause command decode failed", &error))?;
        let worker_id: Option<Uuid> = row
            .try_get("worker_id")
            .map_err(|error| internal_error("model pause worker decode failed", &error))?;
        let worker_name: String = row
            .try_get("worker_name")
            .map_err(|error| internal_error("model pause worker name decode failed", &error))?;
        let role_key: String = row
            .try_get("role_key")
            .map_err(|error| internal_error("model pause role decode failed", &error))?;
        let role_name: String = row
            .try_get("role_name")
            .map_err(|error| internal_error("model pause role name decode failed", &error))?;
        let required_model: Option<String> = row
            .try_get("required_model")
            .map_err(|error| internal_error("model pause model decode failed", &error))?;
        let reviewer_model: Option<String> = row
            .try_get("reviewer_model")
            .map_err(|error| internal_error("model pause reviewer decode failed", &error))?;
        let reason_raw: String = row
            .try_get("reason")
            .map_err(|error| internal_error("model pause reason decode failed", &error))?;
        let status_raw: String = row
            .try_get("status")
            .map_err(|error| internal_error("model pause status decode failed", &error))?;
        let created_at: OffsetDateTime = row
            .try_get("created_at")
            .map_err(|error| internal_error("model pause created_at decode failed", &error))?;
        let updated_at: OffsetDateTime = row
            .try_get("updated_at")
            .map_err(|error| internal_error("model pause updated_at decode failed", &error))?;
        let resolved_at: Option<OffsetDateTime> = row
            .try_get("resolved_at")
            .map_err(|error| internal_error("model pause resolved_at decode failed", &error))?;
        items.push(ModelAvailabilityPauseView {
            id: id.to_string(),
            project_id: ProjectId::from_uuid(project_id),
            task_id: TaskId::from_uuid(task_id),
            task_title: Some(task_title).filter(|value| !value.trim().is_empty()),
            team_id: team_id.map(|value| value.to_string()),
            agent_id: agent_id.map(|value| value.to_string()),
            command_id: command_id.map(CommandId::from_uuid),
            worker_id: worker_id.map(WorkerId::from_uuid),
            worker_name,
            role_key,
            role_name,
            required_model,
            reviewer_model,
            reason: ModelAvailabilityReason::parse(&reason_raw)
                .ok_or_else(ApiError::internal_error)?,
            status: ModelAvailabilityStatus::parse(&status_raw)
                .ok_or_else(ApiError::internal_error)?,
            created_at: timestamp_from_datetime(created_at)?,
            updated_at: timestamp_from_datetime(updated_at)?,
            resolved_at: resolved_at.map(timestamp_from_datetime).transpose()?,
        });
    }
    Ok(ModelAvailabilityView {
        project_id: ProjectId::from_uuid(project_id),
        generated_at: timestamp_from_datetime(now)?,
        items,
    })
}
