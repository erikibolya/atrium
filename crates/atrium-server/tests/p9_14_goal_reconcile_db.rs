//! Regression: closing the last child of a goal reconciles persisted ancestor goal statuses.

#![allow(clippy::too_many_lines)]

mod p2_07_support;
mod support;

use atrium_core::{TaskKind, TaskStatus};
use atrium_server::queue::{
    CancelTaskRequest, CreateTaskInput, QueueActor, QueueService, TaskTransitionInput,
    lock_task_in_tx, transition_task_in_tx,
};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{seed_account, seed_project};
use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("fixed timestamp")
}

async fn create_task(
    service: &QueueService,
    project: Uuid,
    parent_id: Option<Uuid>,
    title: &str,
    owner: Uuid,
    now: OffsetDateTime,
) -> Uuid {
    service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id,
            title: title.to_owned(),
            description: None,
            kind: TaskKind::Implementation,
            priority: 0,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create task")
        .id
}

async fn transition(
    pool: &PgPool,
    task_id: Uuid,
    from: TaskStatus,
    to: TaskStatus,
    owner: Uuid,
    now: OffsetDateTime,
) {
    let mut tx = pool.begin().await.expect("tx");
    let task = lock_task_in_tx(&mut tx, task_id)
        .await
        .expect("lock task")
        .expect("task exists");
    assert_eq!(task.status, from, "unexpected source status");
    transition_task_in_tx(
        &mut tx,
        &TaskTransitionInput {
            task_id,
            expected_status: Some(from),
            expected_revision: Some(task.revision),
            to,
            reason: None,
            attempt_budget: None,
            actor: QueueActor::User(owner),
            now,
        },
    )
    .await
    .expect("transition task");
    tx.commit().await.expect("commit");
}

async fn persisted_status(pool: &PgPool, task_id: Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(pool)
        .await
        .expect("task status")
}

#[tokio::test]
async fn closing_last_child_completes_ancestor_goals_and_emits_events() {
    let Some(db) = migrated_test_db_or_skip("closing_last_child_completes_ancestor_goals").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "goal-reconcile@example.test", "owner").await;
    let project = seed_project(&pool, "goal-reconcile", owner).await;
    let service = QueueService::new(pool.clone());

    let grandparent = create_task(&service, project, None, "Top goal", owner, at(0)).await;
    let parent = create_task(
        &service,
        project,
        Some(grandparent),
        "Parent goal",
        owner,
        at(1),
    )
    .await;
    let first = create_task(&service, project, Some(parent), "First child", owner, at(2)).await;
    let second = create_task(
        &service,
        project,
        Some(parent),
        "Second child",
        owner,
        at(3),
    )
    .await;

    // First child completes through the normal review path.
    transition(
        &pool,
        first,
        TaskStatus::Backlog,
        TaskStatus::Ready,
        owner,
        at(10),
    )
    .await;
    transition(
        &pool,
        first,
        TaskStatus::Ready,
        TaskStatus::Running,
        owner,
        at(11),
    )
    .await;
    transition(
        &pool,
        first,
        TaskStatus::Running,
        TaskStatus::Review,
        owner,
        at(12),
    )
    .await;
    transition(
        &pool,
        first,
        TaskStatus::Review,
        TaskStatus::Done,
        owner,
        at(13),
    )
    .await;

    // One open sibling keeps both ancestor goals open.
    assert_eq!(persisted_status(&pool, parent).await, "backlog");
    assert_eq!(persisted_status(&pool, grandparent).await, "backlog");

    // Cancelling the last open child completes the parent goal and then the grandparent.
    service
        .cancel_task(&CancelTaskRequest {
            task_id: second,
            expected_revision: None,
            reason: Some("superseded".to_owned()),
            actor: QueueActor::User(owner),
            now: at(20),
        })
        .await
        .expect("cancel child");
    assert_eq!(persisted_status(&pool, second).await, "cancelled");
    assert_eq!(persisted_status(&pool, parent).await, "done");
    assert_eq!(persisted_status(&pool, grandparent).await, "done");

    let events: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT task_id, payload->>'trigger_status' \
         FROM events \
         WHERE type = 'task.status_changed' AND payload->>'reason' = 'child_closed' \
           AND task_id = ANY($1) ORDER BY seq ASC",
    )
    .bind(vec![parent, grandparent])
    .fetch_all(&pool)
    .await
    .expect("reconcile events");
    assert_eq!(
        events,
        vec![
            (parent, "cancelled".to_owned()),
            (grandparent, "done".to_owned())
        ]
    );

    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE action = 'task.status_changed' AND target_id = ANY($1) \
           AND metadata->>'reason' = 'child_closed'",
    )
    .bind(vec![parent, grandparent])
    .fetch_one(&pool)
    .await
    .expect("audit rows");
    assert_eq!(audits, 2);

    db.cleanup().await.expect("cleanup");
}
