//! Transactional completion hook for Aria orchestrator goal runs.
//!
//! Wraps the shared audit/updates completion chain. When a `run_task` result belongs to an
//! `implementation` task assigned to the canonical `orchestrator` role, the hook validates the
//! strict [`OrchestratorPlanPayload`], persists run evidence and reusable rule proposals, and
//! queues specialists or blocks the goal pending acceptance or further input.
//! Everything runs inside the queue completion transaction.

use std::sync::Arc;

use atrium_contracts::orchestrator::{ORCHESTRATOR_ROLE_KEY, OrchestratorDisposition};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::RunTaskResult;
use atrium_core::{FailureReason, RunStatus, TaskKind, TaskStatus};
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::audit_tasks::AuditReportCompletionHook;
use crate::queue::{
    CommandCompletionHook, CommandCompletionStatus, CommandKind, CompletionContext,
    CompletionHookFuture, CreateTaskInput, EnqueueRunTaskRequest, NewEvent, QueueActor, QueueError,
    RunTransitionInput, TaskTransitionInput, append_event_in_tx,
    create_task_with_dependencies_in_tx, enqueue_run_task_in_tx, lock_run_in_tx, lock_task_in_tx,
    record_audit_in_tx, transition_run_in_tx, transition_task_in_tx,
};
use crate::runs::evidence::{
    append_run_event_in_tx, persist_run_task_evidence_in_tx, redact_bounded,
};
use crate::runs::failure::apply_configuration_block_in_tx;
use crate::runs::result::parse_stored_result;

/// Completion hook wrapper implementing Aria goal planning.
pub struct OrchestratorCompletionHook {
    chain: Arc<dyn CommandCompletionHook>,
}

struct ValidatePlan {
    inner: Arc<dyn CommandCompletionHook>,
}

impl std::fmt::Debug for OrchestratorCompletionHook {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("OrchestratorCompletionHook")
    }
}

impl OrchestratorCompletionHook {
    /// Settle once before plan or audit validation can consume the receipt.
    /// Publish the checkout sync job only after a successful merge transition.
    #[must_use]
    pub fn new() -> Self {
        let runs = Arc::new(crate::runs::RunsCompletionHook::new());
        let audit = AuditReportCompletionHook::with_inner(runs);
        let planning = ValidatePlan {
            inner: Arc::new(audit),
        };
        let settled = crate::budgets::BudgetSpendCompletionHook::wrapping(planning);
        Self {
            chain: Arc::new(crate::updates::UpdatesCompletionHook::wrapping(settled)),
        }
    }

    /// Wraps an explicit inner completion hook. The caller owns settlement.
    #[must_use]
    pub fn with_inner(inner: Arc<dyn CommandCompletionHook>) -> Self {
        Self {
            chain: Arc::new(ValidatePlan { inner }),
        }
    }
}

impl Default for OrchestratorCompletionHook {
    fn default() -> Self {
        Self::new()
    }
}

fn stored_envelope_has_error(context: &CompletionContext) -> bool {
    context
        .stored_result
        .get("error")
        .is_some_and(|value| !value.is_null())
}

async fn resolve_role_key(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    team_id: Option<Uuid>,
    requested: &str,
) -> Result<Option<String>, QueueError> {
    let rows = sqlx::query(
        "SELECT key, name FROM roles WHERE project_id = $1 AND status = 'active'
            AND (team_id IS NULL OR team_id=$2) ORDER BY key ASC",
    )
    .bind(project_id)
    .bind(team_id)
    .fetch_all(tx.as_mut())
    .await?;
    let needle = requested.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return Ok(None);
    }
    for row in &rows {
        let key: String = sqlx::Row::try_get(row, "key")?;
        let name: String = sqlx::Row::try_get(row, "name")?;
        if key.eq_ignore_ascii_case(&needle) || name.to_ascii_lowercase() == needle {
            if key == ORCHESTRATOR_ROLE_KEY || key == "reviewer" {
                return Ok(None);
            }
            return Ok(Some(key));
        }
    }
    Ok(None)
}

impl CommandCompletionHook for OrchestratorCompletionHook {
    fn on_completed<'a>(
        &'a self,
        context: &'a CompletionContext,
        tx: &'a mut Transaction<'_, Postgres>,
    ) -> CompletionHookFuture<'a> {
        self.chain.on_completed(context, tx)
    }
}

impl CommandCompletionHook for ValidatePlan {
    #[allow(clippy::too_many_lines)]
    fn on_completed<'a>(
        &'a self,
        context: &'a CompletionContext,
        tx: &'a mut Transaction<'_, Postgres>,
    ) -> CompletionHookFuture<'a> {
        Box::pin(async move {
            if context.kind != CommandKind::RunTask {
                return self.inner.on_completed(context, tx).await;
            }
            let task_meta: Option<(Option<String>, String)> = sqlx::query_as(
                "SELECT role_key, kind FROM tasks WHERE id = $1 AND deleted_at IS NULL",
            )
            .bind(context.task_id)
            .fetch_optional(tx.as_mut())
            .await?;
            let Some((role_key, kind)) = task_meta else {
                return self.inner.on_completed(context, tx).await;
            };
            if role_key.as_deref() != Some(ORCHESTRATOR_ROLE_KEY)
                || kind != TaskKind::Implementation.as_str()
            {
                return self.inner.on_completed(context, tx).await;
            }
            if context.status != CommandCompletionStatus::Succeeded
                || stored_envelope_has_error(context)
            {
                return self.inner.on_completed(context, tx).await;
            }
            let Some(result_value) = context
                .stored_result
                .get("result")
                .filter(|value| !value.is_null())
                .cloned()
            else {
                let actor = context
                    .worker_id
                    .map_or(QueueActor::System, QueueActor::Worker);
                let run_id = context
                    .run_id
                    .ok_or(QueueError::Validation("run_task result requires a run id."))?;
                apply_configuration_block_in_tx(
                    tx,
                    run_id,
                    context.task_id,
                    FailureReason::ConfigurationFailed,
                    Some("Orchestrator result is missing its result payload."),
                    actor,
                    context.recorded_at,
                )
                .await?;
                return Ok(());
            };
            let result: RunTaskResult = if let Ok(result) = serde_json::from_value(result_value) {
                result
            } else {
                let actor = context
                    .worker_id
                    .map_or(QueueActor::System, QueueActor::Worker);
                let run_id = context
                    .run_id
                    .ok_or(QueueError::Validation("run_task result requires a run id."))?;
                apply_configuration_block_in_tx(
                    tx,
                    run_id,
                    context.task_id,
                    FailureReason::ConfigurationFailed,
                    Some("Orchestrator result payload is malformed."),
                    actor,
                    context.recorded_at,
                )
                .await?;
                return Ok(());
            };
            if result.failure.is_some() || result.dirty_tree {
                return self.inner.on_completed(context, tx).await;
            }

            let run_id = context
                .run_id
                .ok_or(QueueError::Validation("run_task result requires a run id."))?;
            let task = lock_task_in_tx(tx, context.task_id)
                .await?
                .ok_or(QueueError::NotFound("task"))?;
            let run = lock_run_in_tx(tx, run_id)
                .await?
                .ok_or(QueueError::NotFound("run"))?;
            if run.task_id != task.id || task.project_id != context.project_id {
                return Err(QueueError::Validation(
                    "Orchestrator result task/run/project mismatch.",
                ));
            }
            if run.status.is_terminal() {
                return Err(QueueError::Conflict("Run already finished."));
            }
            if task.status != TaskStatus::Running {
                return Err(QueueError::Conflict("Task is not running."));
            }
            if !matches!(run.status, RunStatus::Starting | RunStatus::Running) {
                return Err(QueueError::Conflict("Run is not in an executable state."));
            }
            let now = context.recorded_at;
            let actor = context
                .worker_id
                .map_or(QueueActor::System, QueueActor::Worker);
            let run = if run.status == RunStatus::Starting {
                transition_run_in_tx(
                    tx,
                    &RunTransitionInput {
                        run_id: run.id,
                        expected_status: Some(RunStatus::Starting),
                        expected_revision: Some(run.revision),
                        to: RunStatus::Running,
                        failure_reason: None,
                        failure_feedback: None,
                        failure_message: None,
                        actor,
                        now,
                    },
                )
                .await?
            } else {
                run
            };

            let Some(plan) = result.orchestrator_plan.clone() else {
                apply_configuration_block_in_tx(
                    tx,
                    run.id,
                    task.id,
                    FailureReason::ConfigurationFailed,
                    Some("Orchestrator result is missing orchestrator_plan."),
                    actor,
                    now,
                )
                .await?;
                return Ok(());
            };
            let validation_issues = plan.validation_issues();
            if !validation_issues.is_empty() {
                let first = validation_issues.first();
                let message = format!(
                    "Orchestrator plan failed validation at {}: {}",
                    first.map_or("/", |issue| issue.path.as_str()),
                    first.map_or("invalid", |issue| issue.code.as_str()),
                );
                apply_configuration_block_in_tx(
                    tx,
                    run.id,
                    task.id,
                    FailureReason::ConfigurationFailed,
                    Some(&message),
                    actor,
                    now,
                )
                .await?;
                return Ok(());
            }

            if plan.needs_review() {
                let planner = result
                    .agent
                    .as_ref()
                    .and_then(|a| a.session_id.as_deref())
                    .filter(|s| !s.trim().is_empty());
                let reviewed = result.reviewer.as_ref().is_some_and(|r| {
                    r.verdict == Some(atrium_contracts::domain::ReviewVerdict::Approve)
                        && r.failure.is_none()
                        && r.findings.is_empty()
                        && planner.is_some()
                        && r.session_id
                            .as_deref()
                            .is_some_and(|id| !id.trim().is_empty() && Some(id) != planner)
                });
                let grounded = plan.checks.iter().all(|c| {
                    [
                        task.title.as_str(),
                        task.description.as_str(),
                        task.acceptance_criteria.as_deref().unwrap_or(""),
                    ]
                    .iter()
                    .any(|text| text.contains(c.source.trim()))
                });
                let duplicate_ok = if let Some(id) = plan.duplicate_of {
                    // Serialize with the original's closure so a pending duplicate cannot miss
                    // its wake-up. Never create an indirect duplicate cycle or wait on a parent.
                    let original = sqlx::query_scalar::<_,Uuid>("SELECT id FROM tasks WHERE id=$1 AND id<>$2 AND project_id=$3
                        AND team_id IS NOT DISTINCT FROM $4 AND deleted_at IS NULL AND status<>'cancelled' FOR UPDATE")
                        .bind(id.as_uuid()).bind(task.id).bind(task.project_id).bind(task.team_id).fetch_optional(tx.as_mut()).await?;
                    original.is_some() && sqlx::query_scalar::<_,bool>(
                        "WITH RECURSIVE ancestors(id) AS (
                           SELECT parent_id FROM tasks WHERE id=$1 UNION SELECT t.parent_id FROM tasks t JOIN ancestors a ON t.id=a.id)
                         SELECT NOT EXISTS(SELECT FROM ancestors WHERE id=$2)
                           AND NOT EXISTS(SELECT FROM goal_acceptance_plans WHERE task_id=$2 AND duplicate_of IS NOT NULL AND accepted_at IS NULL)")
                        .bind(task.id).bind(id.as_uuid()).fetch_one(tx.as_mut()).await?
                } else {
                    true
                };
                if !reviewed
                    || !grounded
                    || !duplicate_ok
                    || crate::acceptance::has_plan(tx, task.id).await?
                {
                    apply_configuration_block_in_tx(tx,run.id,task.id,FailureReason::ConfigurationFailed,
                        Some("Plan requires independent approval, original sources, an unplanned task and valid project references."),actor,now).await?;
                    return Ok(());
                }
            }
            let mut resolved_tasks = Vec::with_capacity(plan.tasks.len());
            if plan.disposition == OrchestratorDisposition::Work {
                for draft in &plan.tasks {
                    let Some(role_key) =
                        resolve_role_key(tx, task.project_id, task.team_id, &draft.role).await?
                    else {
                        let message = format!(
                            "Orchestrator plan assigned unknown or ineligible role `{}`.",
                            redact_bounded(&draft.role, 80)
                        );
                        apply_configuration_block_in_tx(
                            tx,
                            run.id,
                            task.id,
                            FailureReason::ConfigurationFailed,
                            Some(&message),
                            actor,
                            now,
                        )
                        .await?;
                        return Ok(());
                    };
                    resolved_tasks.push((role_key, draft.clone()));
                }
            }

            let Some(rules) =
                crate::knowledge::learning::prepare_goal_rules(tx, &task, run.id, &plan.rules)
                    .await?
            else {
                apply_configuration_block_in_tx(tx,run.id,task.id,FailureReason::ConfigurationFailed,
                    Some("Future rules must quote the original request, exclude sensitive details and name active roles in this project."),actor,now).await?;
                return Ok(());
            };
            let parsed = parse_stored_result(context)?;
            let run =
                persist_run_task_evidence_in_tx(tx, context, &run, &task, &parsed, actor, now)
                    .await?;
            let updated_run = transition_run_in_tx(
                tx,
                &RunTransitionInput {
                    run_id: run.id,
                    expected_status: Some(run.status),
                    expected_revision: Some(run.revision),
                    to: RunStatus::Succeeded,
                    failure_reason: None,
                    failure_feedback: None,
                    failure_message: None,
                    actor,
                    now,
                },
            )
            .await?;

            let rule_ids =
                crate::knowledge::learning::propose_goal_rules(tx, &task, run.id, &rules, now)
                    .await?;
            let mut child_ids: Vec<Value> = Vec::new();
            let mut created_child_ids: Vec<Uuid> = Vec::new();
            let mut dependency_edge_count = 0_usize;
            let mut parent_task = task.clone();
            match plan.disposition {
                OrchestratorDisposition::Work => {
                    for (role_key, draft) in &resolved_tasks {
                        let dependencies = draft
                            .depends_on
                            .iter()
                            .map(|index| {
                                created_child_ids.get(*index).copied().ok_or(
                                    QueueError::Validation(
                                        "Orchestrator dependency index is out of range.",
                                    ),
                                )
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                        dependency_edge_count += dependencies.len();
                        let mut child = create_task_with_dependencies_in_tx(
                            tx,
                            &CreateTaskInput {
                                project_id: task.project_id,
                                parent_id: Some(task.id),
                                team_id: task.team_id,
                                required_capabilities: Vec::new(),
                                title: draft.title.trim().to_owned(),
                                description: Some(draft.description.trim().to_owned()),
                                kind: TaskKind::Implementation,
                                priority: draft.priority,
                                role_key: Some(role_key.clone()),
                                acceptance_criteria: Some(
                                    draft.acceptance_criteria.trim().to_owned(),
                                ),
                                retry_guidance: None,
                                actor,
                                now,
                            },
                            &dependencies,
                        )
                        .await?;
                        created_child_ids.push(child.id);
                        if draft.max_attempts != child.max_attempts {
                            let row = sqlx::query(
                                "UPDATE tasks SET max_attempts = $2, revision = revision + 1, \
                                 updated_at = $3 WHERE id = $1 RETURNING max_attempts",
                            )
                            .bind(child.id)
                            .bind(i32::try_from(draft.max_attempts).unwrap_or(5))
                            .bind(now)
                            .fetch_one(tx.as_mut())
                            .await?;
                            let _: i32 = sqlx::Row::try_get(&row, "max_attempts")?;
                            child = lock_task_in_tx(tx, child.id)
                                .await?
                                .ok_or(QueueError::NotFound("task"))?;
                        }
                        child = transition_task_in_tx(
                            tx,
                            &TaskTransitionInput {
                                task_id: child.id,
                                expected_status: Some(child.status),
                                expected_revision: Some(child.revision),
                                to: TaskStatus::Ready,
                                reason: Some("orchestrator_plan".to_owned()),
                                attempt_budget: None,
                                actor,
                                now,
                            },
                        )
                        .await?;
                        let admission = enqueue_run_task_in_tx(
                            tx,
                            &EnqueueRunTaskRequest {
                                task_id: child.id,
                                idempotency_key: None,
                                payload: json!({}),
                                priority: None,
                                actor,
                                now,
                            },
                        )
                        .await;
                        // The reviewed plan and its dependency edges must survive
                        // a full budget. The gate already recorded a wait or block
                        // on this child, without creating an unfunded command.
                        match admission {
                            Ok(_) | Err(QueueError::BudgetUnavailable(_)) => {}
                            Err(error) => return Err(error),
                        }
                        child_ids.push(Value::String(child.id.to_string()));
                    }
                    crate::acceptance::save_plan(
                        tx,
                        &task,
                        Some((&plan, run.id)),
                        &created_child_ids,
                        now,
                    )
                    .await?;
                    parent_task = transition_task_in_tx(
                        tx,
                        &TaskTransitionInput {
                            task_id: parent_task.id,
                            expected_status: Some(parent_task.status),
                            expected_revision: Some(parent_task.revision),
                            to: TaskStatus::Ready,
                            reason: Some("orchestrator_planned".to_owned()),
                            attempt_budget: None,
                            actor,
                            now,
                        },
                    )
                    .await?;
                    parent_task = transition_task_in_tx(
                        tx,
                        &TaskTransitionInput {
                            task_id: parent_task.id,
                            expected_status: Some(parent_task.status),
                            expected_revision: Some(parent_task.revision),
                            to: TaskStatus::Backlog,
                            reason: Some("goal_open".to_owned()),
                            attempt_budget: None,
                            actor,
                            now,
                        },
                    )
                    .await?;
                    let event = NewEvent::new(
                        "task.orchestrator_planned",
                        Some(task.project_id),
                        actor,
                        json!({
                            "task_id": task.id,
                            "run_id": run.id,
                            "disposition": plan.disposition.as_str(),
                            "summary": redact_bounded(&plan.summary, 2_000),
                            "child_count": child_ids.len(),
                            "child_task_ids": &child_ids,
                            "rule_document_ids": &rule_ids,
                            "dependency_edge_count": dependency_edge_count,
                        }),
                        now,
                    )
                    .with_links(Some(task.id), Some(run.id), context.worker_id)
                    .with_resource(
                        "task",
                        task.id.to_string(),
                        Some(parent_task.revision),
                    );
                    append_event_in_tx(tx, &event).await?;
                    record_audit_in_tx(
                        tx,
                        actor,
                        "task.orchestrator_planned",
                        Some(task.project_id),
                        "task",
                        task.id,
                        json!({
                            "run_id": run.id,
                            "disposition": "work",
                            "child_count": child_ids.len(),
                            "dependency_edge_count": dependency_edge_count,
                        }),
                    )
                    .await?;
                }
                OrchestratorDisposition::AlreadyDone | OrchestratorDisposition::Duplicate => {
                    crate::acceptance::save_plan(tx, &task, Some((&plan, run.id)), &[], now)
                        .await?;
                    let to_done_reason = if plan.disposition == OrchestratorDisposition::AlreadyDone
                    {
                        "orchestrator_already_done"
                    } else {
                        "orchestrator_duplicate"
                    };
                    parent_task = transition_task_in_tx(
                        tx,
                        &TaskTransitionInput {
                            task_id: parent_task.id,
                            expected_status: Some(parent_task.status),
                            expected_revision: Some(parent_task.revision),
                            to: TaskStatus::Review,
                            reason: Some(to_done_reason.to_owned()),
                            attempt_budget: None,
                            actor,
                            now,
                        },
                    )
                    .await?;
                    parent_task = transition_task_in_tx(
                        tx,
                        &TaskTransitionInput {
                            task_id: parent_task.id,
                            expected_status: Some(parent_task.status),
                            expected_revision: Some(parent_task.revision),
                            to: TaskStatus::Done,
                            reason: Some(to_done_reason.to_owned()),
                            attempt_budget: None,
                            actor,
                            now,
                        },
                    )
                    .await?;
                    let event = NewEvent::new(
                        "task.orchestrator_planned",
                        Some(task.project_id),
                        actor,
                        json!({
                            "task_id": task.id,
                            "run_id": run.id,
                            "disposition": plan.disposition.as_str(),
                            "summary": redact_bounded(&plan.summary, 2_000),
                            "evidence": redact_bounded(&plan.evidence, 2_000),
                            "child_count": 0,
                            "rule_document_ids": &rule_ids,
                        }),
                        now,
                    )
                    .with_links(Some(task.id), Some(run.id), context.worker_id)
                    .with_resource(
                        "task",
                        task.id.to_string(),
                        Some(parent_task.revision),
                    );
                    append_event_in_tx(tx, &event).await?;
                    record_audit_in_tx(
                        tx,
                        actor,
                        "task.orchestrator_planned",
                        Some(task.project_id),
                        "task",
                        task.id,
                        json!({
                            "run_id": run.id,
                            "disposition": plan.disposition.as_str(),
                            "child_count": 0,
                        }),
                    )
                    .await?;
                }
                OrchestratorDisposition::Blocked => {
                    let block_reason = format!(
                        "orchestrator_blocked: {}",
                        redact_bounded(&plan.summary, 900)
                    );
                    parent_task = transition_task_in_tx(
                        tx,
                        &TaskTransitionInput {
                            task_id: parent_task.id,
                            expected_status: Some(parent_task.status),
                            expected_revision: Some(parent_task.revision),
                            to: TaskStatus::Blocked,
                            reason: Some(block_reason),
                            attempt_budget: None,
                            actor,
                            now,
                        },
                    )
                    .await?;
                    let event = NewEvent::new(
                        "task.orchestrator_planned",
                        Some(task.project_id),
                        actor,
                        json!({
                            "task_id": task.id,
                            "run_id": run.id,
                            "disposition": plan.disposition.as_str(),
                            "summary": redact_bounded(&plan.summary, 2_000),
                            "evidence": redact_bounded(&plan.evidence, 2_000),
                            "rule_document_ids": &rule_ids,
                            "child_count": 0,
                        }),
                        now,
                    )
                    .with_links(Some(task.id), Some(run.id), context.worker_id)
                    .with_resource(
                        "task",
                        task.id.to_string(),
                        Some(parent_task.revision),
                    );
                    append_event_in_tx(tx, &event).await?;
                    record_audit_in_tx(
                        tx,
                        actor,
                        "task.orchestrator_planned",
                        Some(task.project_id),
                        "task",
                        task.id,
                        json!({
                            "run_id": run.id,
                            "disposition": plan.disposition.as_str(),
                            "child_count": 0,
                        }),
                    )
                    .await?;
                }
            }
            append_run_event_in_tx(
                tx,
                task.project_id,
                task.id,
                run.id,
                context.worker_id,
                "run.completed",
                json!({
                    "task_status": parent_task.status.as_str(),
                    "run_status": updated_run.status.as_str(),
                    "disposition": plan.disposition.as_str(),
                    "summary": redact_bounded(&plan.summary, 2_000),
                    "child_count": child_ids.len(),
                }),
                actor,
                now,
                Some(updated_run.revision),
            )
            .await?;
            record_audit_in_tx(
                tx,
                actor,
                "run.orchestrator_completed",
                Some(task.project_id),
                "run",
                run.id,
                json!({
                    "task_id": task.id,
                    "disposition": plan.disposition.as_str(),
                    "child_count": child_ids.len(),
                }),
            )
            .await?;
            Ok(())
        })
    }
}

/// Exposed helper for tests to identify orchestrator tasks without duplicating the SQL predicate.
///
/// # Errors
///
/// Returns database errors when the task lookup fails.
pub async fn orchestrator_task_role(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
) -> Result<Option<(Option<String>, String)>, QueueError> {
    Ok(
        sqlx::query_as("SELECT role_key, kind FROM tasks WHERE id = $1 AND deleted_at IS NULL")
            .bind(task_id)
            .fetch_optional(tx.as_mut())
            .await?,
    )
}
