//! Task notification recipients are selected at the domain write, in its transaction.

use atrium_contracts::visual::NotificationKind;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{NewNotification, create_notification_in_tx};
use crate::authz::{AccessPolicy, Capability, ProjectAccess};
use crate::projects::{parse_global_role, parse_project_role, parse_project_status};
use crate::queue::{QueueError, TaskRecord};

#[derive(Clone, Copy)]
pub(crate) enum TaskNotice {
    Blocked {
        revision: u64,
    },
    Review {
        run: Uuid,
        revision: u64,
    },
    Finished {
        run: Uuid,
    },
    Proof {
        run: Uuid,
        round: Uuid,
        capture: Uuid,
    },
}

pub(crate) async fn notify_block_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    previous: atrium_core::TaskStatus,
    task: &TaskRecord,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if previous != task.status && task.status == atrium_core::TaskStatus::Blocked {
        let notice = TaskNotice::Blocked {
            revision: task.revision,
        };
        notify_in_tx(tx, task.project_id, task.id, notice, now).await?;
    }
    Ok(())
}

pub(crate) async fn notify_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    task: Uuid,
    notice: TaskNotice,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let (kind, title, capability, identity) = match notice {
        TaskNotice::Blocked { revision } => (
            NotificationKind::NeedsAttention,
            "Task blocked",
            Capability::TaskWrite,
            format!("{task}:{revision}"),
        ),
        TaskNotice::Review { run, revision } => (
            NotificationKind::ReviewReady,
            "Ready for review",
            Capability::TaskReview,
            format!("{run}:{revision}"),
        ),
        TaskNotice::Finished { run } => (
            NotificationKind::AgentFinished,
            "Agent run succeeded",
            Capability::TaskRead,
            run.to_string(),
        ),
        TaskNotice::Proof { round, .. } => (
            NotificationKind::ProofReady,
            "Visual proof ready",
            Capability::TaskRead,
            round.to_string(),
        ),
    };
    let (run_id, round_id, capture_id) = match notice {
        TaskNotice::Blocked { .. } => (None, None, None),
        TaskNotice::Review { run, .. } | TaskNotice::Finished { run } => (Some(run), None, None),
        TaskNotice::Proof {
            run,
            round,
            capture,
        } => (Some(run), Some(round), Some(capture)),
    };
    let actionable = matches!(
        notice,
        TaskNotice::Blocked { .. } | TaskNotice::Review { .. }
    );
    // UNION collapses a manager who also submitted the task. Global privileges
    // can authorize an author, but never expand the recipient list. Submission
    // approvers govern queueing only (0043); reviewer_agent_id is not an account.
    let candidates: Vec<(Uuid, String, Option<String>, String)> = sqlx::query_as(
        "SELECT a.id, a.global_role, m.role, p.status
         FROM tasks t JOIN projects p ON p.id=t.project_id
         CROSS JOIN LATERAL (
             SELECT t.created_by AS id
             UNION
             SELECT account_id FROM project_memberships
             WHERE $3 AND project_id=t.project_id AND role='manager'
         ) candidate
         JOIN accounts a ON a.id=candidate.id AND a.status='active'
         LEFT JOIN project_memberships m ON m.project_id=t.project_id AND m.account_id=a.id
         WHERE t.id=$1 AND t.project_id=$2 AND t.deleted_at IS NULL AND p.deleted_at IS NULL
           AND t.kind<>'design_study'
         ORDER BY a.id",
    )
    .bind(task)
    .bind(project)
    .bind(actionable)
    .fetch_all(tx.as_mut())
    .await?;
    for (account_id, global, membership, status) in candidates {
        let global = parse_global_role(&global).ok_or(QueueError::CorruptRow("global_role"))?;
        let role = membership.as_deref().and_then(parse_project_role);
        let status =
            parse_project_status(&status).ok_or(QueueError::CorruptRow("project.status"))?;
        if AccessPolicy::authorize(global, role, status, capability) != ProjectAccess::Allow {
            continue;
        }
        create_notification_in_tx(
            tx,
            &NewNotification {
                account_id,
                project_id: Some(project),
                task_id: Some(task),
                run_id,
                round_id,
                capture_id,
                kind,
                title: title.into(),
                summary: String::new(),
                dedupe_key: Some(format!("{}:{identity}", kind.as_str())),
                now,
            },
        )
        .await?;
    }
    Ok(())
}
