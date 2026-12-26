//! A queued question is a request from its author. Re-evaluate the same
//! permissions used by the HTTP discussion before dispatch and publication.

use crate::authz::{AccessPolicy, Capability};
use crate::projects::{parse_global_role, parse_project_role};
use crate::queue::QueueError;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

pub(super) struct Turn {
    pub capture: Uuid,
    pub author: Uuid,
    pub knowledge: bool,
    pub draft: bool,
}

/// The project is already locked for a claim or result. Heartbeats only
/// observe the current permissions, without taking any command or task lock.
pub(super) async fn authorized_turn(
    conn: &mut PgConnection,
    project: Uuid,
    command: Uuid,
    lock: bool,
) -> Result<Option<Turn>, QueueError> {
    let share = if lock { " FOR SHARE" } else { "" };
    let sql = format!(
        "SELECT h.account_id,h.capture_id,t.knowledge,t.draft,a.global_role,
                (SELECT m.role FROM project_memberships m
                  WHERE m.project_id=p.id AND m.account_id=a.id{share}) AS role
           FROM capture_turns t JOIN capture_conversations h ON h.id=t.conversation_id
           JOIN projects p ON p.id=h.project_id AND p.status='active' AND p.deleted_at IS NULL
           JOIN accounts a ON a.id=h.account_id AND a.status='active'
           JOIN visual_captures v ON v.id=h.capture_id AND v.project_id=h.project_id
                AND v.created_by_account_id=h.account_id
          WHERE t.command_id=$1 AND h.project_id=$2{share}"
    );
    let Some(row) = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(command)
        .bind(project)
        .fetch_optional(conn)
        .await?
    else {
        return Ok(None);
    };
    let global = parse_global_role(row.try_get("global_role")?)
        .ok_or(QueueError::CorruptRow("account role"))?;
    let membership = row
        .try_get::<Option<&str>, _>("role")?
        .map(|s| parse_project_role(s).ok_or(QueueError::CorruptRow("project membership")))
        .transpose()?;
    let knowledge = row.try_get("knowledge")?;
    let can = |capability| AccessPolicy::can(global, membership, capability);
    if !can(Capability::CaptureRead)
        || !can(Capability::CaptureWrite)
        || !can(Capability::TaskWrite)
        || (knowledge && !can(Capability::KnowledgeRead))
    {
        return Ok(None);
    }
    Ok(Some(Turn {
        capture: row.try_get("capture_id")?,
        author: row.try_get("account_id")?,
        knowledge,
        draft: row.try_get("draft")?,
    }))
}
