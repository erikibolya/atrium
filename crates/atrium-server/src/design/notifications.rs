use atrium_contracts::visual::NotificationKind;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::model::StudyRecord;
use crate::authz::{AccessPolicy, Capability, ProjectAccess};
use crate::projects::{parse_global_role, parse_project_role, parse_project_status};
use crate::queue::QueueError;
use crate::visual::{NewNotification, create_notification_in_tx};

/// Recheck the creator at completion, holding their grants through the delivery commit.
pub(super) async fn decision_pending(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    round_id: Uuid,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let access: Option<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT a.global_role, p.status,
                (SELECT m.role FROM project_memberships m
                 WHERE m.project_id=p.id AND m.account_id=a.id FOR SHARE)
         FROM accounts a CROSS JOIN projects p
         WHERE a.id=$1 AND a.status='active' AND p.id=$2 AND p.deleted_at IS NULL
         FOR SHARE OF a,p",
    )
    .bind(study.created_by)
    .bind(study.project_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some((global, status, role)) = access else {
        return Ok(());
    };
    let (Some(global), Some(status)) = (parse_global_role(&global), parse_project_status(&status))
    else {
        return Ok(());
    };
    let role = role.as_deref().and_then(parse_project_role);
    if AccessPolicy::authorize(global, role, status, Capability::DesignDecide)
        != ProjectAccess::Allow
    {
        return Ok(());
    }

    // Notification round_id is a visual_rounds FK. Only the dedupe key uses design IDs.
    create_notification_in_tx(
        tx,
        &NewNotification {
            account_id: study.created_by,
            project_id: Some(study.project_id),
            task_id: None,
            run_id: None,
            round_id: None,
            capture_id: None,
            kind: NotificationKind::DesignDecisionPending,
            title: "Design decision pending".to_owned(),
            summary: "Review the new variants in Design Studio.".to_owned(),
            dedupe_key: Some(format!("design_decision_pending:{}:{round_id}", study.id)),
            now,
        },
    )
    .await?;
    Ok(())
}
