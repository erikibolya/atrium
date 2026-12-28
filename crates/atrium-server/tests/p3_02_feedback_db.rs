//! P3-02 repository/DB tests for transactional split goal creation, idempotent replay,
//! concurrency, rollback atomicity, cycle/project validation and unblock preconditions.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::type_complexity,
    clippy::too_many_arguments
)]

mod p2_07_support;
mod support;

use atrium_contracts::domain::{
    ReviewFinding as WireFinding, ReviewFindingSeverity as WireSeverity,
};
use atrium_contracts::feedback::{SplitChildDraftRequest, SplitTaskRequest, UnblockRequest};
use atrium_contracts::ids::TaskId;
use atrium_core::{TaskKind, TaskStatus};
use atrium_server::feedback::{FeedbackError, FeedbackService, task_view_from_record};
use atrium_server::queue::{
    CancelCommandRequest, CreateTaskInput, QueueActor, QueueService, QueueTaskRequest,
    TaskTransitionInput, transition_task_in_tx,
};
use serde_json::json;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{TestApp, seed_account, seed_project};
use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("fixed timestamp")
}

async fn create_parent_task(
    pool: &PgPool,
    project: Uuid,
    owner: Uuid,
    title: &str,
    priority: i32,
    now: OffsetDateTime,
) -> Uuid {
    QueueService::new(pool.clone())
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: title.to_owned(),
            description: Some("Parent goal description".to_owned()),
            kind: TaskKind::Implementation,
            priority,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: Some("Goal acceptance".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create parent task")
        .id
}

async fn create_blocked_task(
    pool: &PgPool,
    project: Uuid,
    owner: Uuid,
    title: &str,
    now: OffsetDateTime,
) -> Uuid {
    let service = QueueService::new(pool.clone());
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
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
        .expect("create task");
    let queued = service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("queue task");
    let mut tx = pool.begin().await.expect("tx");
    transition_task_in_tx(
        &mut tx,
        &TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(TaskStatus::Ready),
            expected_revision: Some(queued.task.revision),
            to: TaskStatus::Blocked,
            reason: Some("manual_block".to_owned()),
            attempt_budget: None,
            actor: QueueActor::User(owner),
            now,
        },
    )
    .await
    .expect("block task");
    tx.commit().await.expect("commit");
    service
        .cancel_command(&CancelCommandRequest {
            command_id: queued.command.id,
            reason: Some("test setup".to_owned()),
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("cancel command");
    task.id
}

fn child_draft(key: &str, title: &str) -> SplitChildDraftRequest {
    SplitChildDraftRequest {
        key: Some(key.to_owned()),
        title: title.to_owned(),
        description: Some("Child description".to_owned()),
        acceptance_criteria: Some("Child acceptance".to_owned()),
        kind: None,
        priority: None,
        parent_id: None,
        draft_id: None,
    }
}

async fn child_count(pool: &PgPool, parent_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM tasks WHERE parent_id = $1")
        .bind(parent_id)
        .fetch_one(pool)
        .await
        .expect("child count")
}

async fn event_count(pool: &PgPool, event_type: &str, task_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM events WHERE type = $1 AND task_id = $2")
        .bind(event_type)
        .bind(task_id)
        .fetch_one(pool)
        .await
        .expect("event count")
}

async fn audit_count(pool: &PgPool, action: &str, target_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE action = $1 AND target_id = $2")
        .bind(action)
        .bind(target_id)
        .fetch_one(pool)
        .await
        .expect("audit count")
}

async fn assert_no_secret(pool: &PgPool, secret: &str) {
    let events: Vec<String> = sqlx::query_scalar("SELECT payload::text FROM events")
        .fetch_all(pool)
        .await
        .expect("events");
    for row in events {
        assert!(!row.contains(secret), "event leaked secret: {row}");
    }
    let audits: Vec<String> = sqlx::query_scalar("SELECT metadata::text FROM audit_events")
        .fetch_all(pool)
        .await
        .expect("audit");
    for row in audits {
        assert!(!row.contains(secret), "audit leaked secret: {row}");
    }
    let tasks: Vec<String> = sqlx::query_scalar(
        "SELECT title || ' ' || description || ' ' || COALESCE(retry_guidance, '') \
         FROM tasks",
    )
    .fetch_all(pool)
    .await
    .expect("tasks");
    for row in tasks {
        assert!(!row.contains(secret), "task leaked secret: {row}");
    }
}

#[tokio::test]
async fn split_service_persists_ordered_children_idempotent_replay_and_conflicts() {
    let Some(db) = migrated_test_db_or_skip("p302_split_service_idempotency").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-split-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p302-split", owner).await;
    let other_project = seed_project(&pool, "p302-split-other", owner).await;
    let parent_id = create_parent_task(&pool, project, owner, "Parent goal", 5, at(0)).await;
    let existing_child = QueueService::new(pool.clone())
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: Some(parent_id),
            title: "Existing child".to_owned(),
            description: None,
            kind: TaskKind::Implementation,
            priority: 5,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now: at(1),
        })
        .await
        .expect("existing child")
        .id;
    assert_eq!(child_count(&pool, parent_id).await, 1);
    let secret = "TEST_p302_split_secret";
    let token_secret = "atr_pat_TEST_p302_split_token_0123456789abcdefghij";
    let service = FeedbackService::new(pool.clone());
    let request = SplitTaskRequest {
        children: vec![
            SplitChildDraftRequest {
                description: Some(format!("Use password={secret} cautiously")),
                ..child_draft("b-child", &format!("Second {token_secret}"))
            },
            SplitChildDraftRequest {
                key: Some("A-Ch1ld".to_owned()),
                title: "First child".to_owned(),
                description: None,
                acceptance_criteria: None,
                kind: Some(atrium_contracts::domain::TaskKind::VisualTask),
                priority: Some(9),
                parent_id: Some(TaskId::from_uuid(parent_id)),
                draft_id: None,
            },
        ],
        findings: Vec::new(),
        expected_revision: None,
    };
    let parent_before = QueueService::new(pool.clone())
        .get_task(parent_id)
        .await
        .unwrap()
        .unwrap();
    let outcome = service
        .split_task(
            parent_id,
            &request,
            QueueActor::User(owner),
            None,
            Some("split-key-1"),
            at(2),
        )
        .await
        .expect("split");
    assert!(!outcome.replayed);
    assert_eq!(outcome.parent.status, TaskStatus::Backlog);
    assert_eq!(outcome.parent_derived_status, TaskStatus::Backlog);
    assert_eq!(outcome.parent_status_after, TaskStatus::Backlog);
    assert_eq!(outcome.children.len(), 2);
    assert_eq!(outcome.children[0].0, "a-ch1ld");
    assert_eq!(outcome.children[1].0, "b-child");
    for (_, child) in &outcome.children {
        assert_eq!(child.status, TaskStatus::Backlog);
        assert_eq!(child.project_id, project);
        assert_eq!(child.parent_id, Some(parent_id));
        assert_eq!(child.role_key.as_deref(), Some("programmer"));
    }
    assert_eq!(outcome.children[0].1.priority, 9);
    assert_eq!(outcome.children[0].1.kind, TaskKind::VisualTask);
    assert_eq!(outcome.children[1].1.priority, 5);
    assert!(outcome.children[1].1.title.contains("[REDACTED]"));
    assert!(!outcome.children[1].1.title.contains(token_secret));
    let description = outcome.children[1].1.description.clone();
    assert!(description.contains("[REDACTED]"));
    assert!(!description.contains(secret));
    assert_eq!(child_count(&pool, parent_id).await, 3);
    assert_eq!(event_count(&pool, "task.split", parent_id).await, 1);
    assert_eq!(audit_count(&pool, "task.split_created", parent_id).await, 1);
    let child_created_events = event_count(&pool, "task.created", outcome.children[0].1.id).await
        + event_count(&pool, "task.created", outcome.children[1].1.id).await;
    assert_eq!(child_created_events, 2);
    let parent_after = QueueService::new(pool.clone())
        .get_task(parent_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(parent_after.revision, parent_before.revision + 1);
    assert_eq!(outcome.parent.revision, parent_after.revision);
    assert!(existing_child != outcome.children[0].1.id);
    assert_no_secret(&pool, secret).await;
    assert_no_secret(&pool, token_secret).await;

    // Same key + same body returns the same result without new rows/events/audit.
    let replay = service
        .split_task(
            parent_id,
            &request,
            QueueActor::User(owner),
            None,
            Some("split-key-1"),
            at(3),
        )
        .await
        .expect("replay split");
    assert!(replay.replayed);
    assert_eq!(replay.parent.revision, parent_after.revision);
    assert_eq!(replay.children.len(), 2);
    assert_eq!(replay.children[0].1.id, outcome.children[0].1.id);
    assert_eq!(replay.children[1].1.id, outcome.children[1].1.id);
    assert_eq!(child_count(&pool, parent_id).await, 3);
    assert_eq!(event_count(&pool, "task.split", parent_id).await, 1);
    assert_eq!(audit_count(&pool, "task.split_created", parent_id).await, 1);

    // Same key + different body conflicts and changes nothing.
    let different = SplitTaskRequest {
        children: vec![child_draft("only", "Different body")],
        findings: Vec::new(),
        expected_revision: None,
    };
    let conflict = service
        .split_task(
            parent_id,
            &different,
            QueueActor::User(owner),
            None,
            Some("split-key-1"),
            at(4),
        )
        .await
        .expect_err("idempotency conflict");
    assert!(matches!(conflict, FeedbackError::IdempotencyConflict(_)));
    assert_eq!(child_count(&pool, parent_id).await, 3);

    // Stale revision conflicts.
    let stale = service
        .split_task(
            parent_id,
            &different,
            QueueActor::User(owner),
            Some(parent_after.revision + 5),
            Some("split-key-2"),
            at(5),
        )
        .await
        .expect_err("stale revision");
    match stale {
        FeedbackError::RevisionConflict { current } => {
            assert_eq!(current, parent_after.revision);
        }
        other => panic!("unexpected error: {other:?}"),
    }
    assert_eq!(child_count(&pool, parent_id).await, 3);

    // Findings split produces stable sorted keys and redacts secrets.
    let finding_request = SplitTaskRequest {
        children: Vec::new(),
        findings: vec![
            WireFinding {
                file: "src/b.rs".to_owned(),
                line: Some(2),
                severity: WireSeverity::Minor,
                message: format!("Minor tweak {token_secret}"),
            },
            WireFinding {
                file: "src/a.rs".to_owned(),
                line: Some(1),
                severity: WireSeverity::Blocker,
                message: format!("Blocking bug password={secret}"),
            },
        ],
        expected_revision: None,
    };
    let findings_outcome = service
        .split_task(
            parent_id,
            &finding_request,
            QueueActor::User(owner),
            None,
            None,
            at(6),
        )
        .await
        .expect("findings split");
    assert_eq!(findings_outcome.children.len(), 2);
    let keys: Vec<&str> = findings_outcome
        .children
        .iter()
        .map(|(key, _)| key.as_str())
        .collect();
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    assert_eq!(keys, sorted);
    assert!(keys.iter().all(|key| key.starts_with("finding-")));
    assert_eq!(child_count(&pool, parent_id).await, 5);
    assert_no_secret(&pool, secret).await;
    assert_no_secret(&pool, token_secret).await;

    // Cross-project lineage (simulated legacy corruption) is rejected and rolls back cleanly.
    let corrupt_parent =
        create_parent_task(&pool, project, owner, "Corrupt lineage", 0, at(7)).await;
    let other_task =
        create_parent_task(&pool, other_project, owner, "Other project task", 0, at(8)).await;
    sqlx::query("UPDATE tasks SET parent_id = $1 WHERE id = $2")
        .bind(other_task)
        .bind(corrupt_parent)
        .execute(&pool)
        .await
        .expect("corrupt lineage");
    let error = service
        .split_task(
            corrupt_parent,
            &SplitTaskRequest {
                children: vec![child_draft("x", "Should not exist")],
                findings: Vec::new(),
                expected_revision: None,
            },
            QueueActor::User(owner),
            None,
            None,
            at(9),
        )
        .await
        .expect_err("cross-project lineage rejected");
    assert!(matches!(error, FeedbackError::Validation(_)));
    assert_eq!(child_count(&pool, corrupt_parent).await, 0);
    assert_eq!(event_count(&pool, "task.split", corrupt_parent).await, 0);

    // Draft self-parent/cycle and DesignStudy child are rejected before persistence.
    let valid_parent = create_parent_task(&pool, project, owner, "Cycle parent", 0, at(10)).await;
    let self_parent = SplitTaskRequest {
        children: vec![SplitChildDraftRequest {
            draft_id: Some(TaskId::from_uuid(Uuid::now_v7())),
            parent_id: None,
            ..child_draft("self", "Self")
        }],
        findings: Vec::new(),
        expected_revision: None,
    };
    // draft_id != parent_id is valid; now make it self-parent.
    let mut bad = self_parent;
    let draft_id = bad.children[0].draft_id.expect("draft id");
    bad.children[0].parent_id = Some(draft_id);
    let error = service
        .split_task(
            valid_parent,
            &bad,
            QueueActor::User(owner),
            None,
            None,
            at(11),
        )
        .await
        .expect_err("self parent");
    assert!(matches!(error, FeedbackError::Validation(_)));
    assert_eq!(child_count(&pool, valid_parent).await, 0);
    let design_child = SplitTaskRequest {
        children: vec![SplitChildDraftRequest {
            kind: Some(atrium_contracts::domain::TaskKind::DesignStudy),
            ..child_draft("design", "Design child")
        }],
        findings: Vec::new(),
        expected_revision: None,
    };
    let error = service
        .split_task(
            valid_parent,
            &design_child,
            QueueActor::User(owner),
            None,
            None,
            at(12),
        )
        .await
        .expect_err("design child");
    assert!(matches!(error, FeedbackError::Validation(_)));
    let duplicate = SplitTaskRequest {
        children: vec![child_draft("dup", "One"), child_draft("DUP", "Two")],
        findings: Vec::new(),
        expected_revision: None,
    };
    let error = service
        .split_task(
            valid_parent,
            &duplicate,
            QueueActor::User(owner),
            None,
            None,
            at(13),
        )
        .await
        .expect_err("duplicate keys");
    assert!(matches!(error, FeedbackError::Validation(_)));
    assert_eq!(child_count(&pool, valid_parent).await, 0);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn split_and_unblock_transaction_rolls_back_everything() {
    let Some(db) = migrated_test_db_or_skip("p302_split_unblock_rollback_atomicity").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-rollback-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p302-rollback", owner).await;
    let parent_id = create_parent_task(&pool, project, owner, "Rollback goal", 0, at(0)).await;
    let request = SplitTaskRequest {
        children: vec![child_draft("rolled-back", "Never persisted")],
        findings: Vec::new(),
        expected_revision: None,
    };
    let mut tx = pool.begin().await.expect("tx");
    let outcome = FeedbackService::split_task_in_tx(
        &mut tx,
        parent_id,
        &request,
        QueueActor::User(owner),
        None,
        Some("rollback-key"),
        at(1),
    )
    .await
    .expect("split in tx");
    assert_eq!(outcome.children.len(), 1);
    tx.rollback().await.expect("rollback");
    assert_eq!(child_count(&pool, parent_id).await, 0);
    assert_eq!(event_count(&pool, "task.split", parent_id).await, 0);
    assert_eq!(audit_count(&pool, "task.split_created", parent_id).await, 0);
    let rolled_back_ids: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks WHERE id = ANY($1)")
        .bind(vec![outcome.children[0].1.id])
        .fetch_one(&pool)
        .await
        .expect("rolled back children");
    assert_eq!(rolled_back_ids, 0);

    let blocked_id = create_blocked_task(&pool, project, owner, "Rollback unblock", at(2)).await;
    let blocked = QueueService::new(pool.clone())
        .get_task(blocked_id)
        .await
        .unwrap()
        .unwrap();
    let mut tx = pool.begin().await.expect("tx");
    let unblocked = FeedbackService::unblock_task_in_tx(
        &mut tx,
        blocked_id,
        &UnblockRequest::default(),
        QueueActor::User(owner),
        Some(blocked.revision),
        Some("rollback-unblock-key"),
        at(3),
    )
    .await
    .expect("unblock in tx");
    assert_eq!(unblocked.task.status, TaskStatus::Ready);
    tx.rollback().await.expect("rollback");
    let still_blocked = QueueService::new(pool.clone())
        .get_task(blocked_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(still_blocked.status, TaskStatus::Blocked);
    assert_eq!(still_blocked.revision, blocked.revision);
    assert_eq!(event_count(&pool, "task.unblocked", blocked_id).await, 0);
    assert_eq!(audit_count(&pool, "task.unblocked", blocked_id).await, 0);
    let active_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(blocked_id)
    .fetch_one(&pool)
    .await
    .expect("commands");
    assert_eq!(active_commands, 0);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn split_concurrent_same_key_creates_one_batch_and_unblock_rejects_invalid_inputs() {
    let Some(db) = migrated_test_db_or_skip("p302_split_concurrency_and_unblock_validation").await
    else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-concurrent-split-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p302-concurrent-split", owner).await;
    let parent_id = create_parent_task(&pool, project, owner, "Concurrent split", 0, at(0)).await;
    let request = SplitTaskRequest {
        children: vec![
            child_draft("one", "Child one"),
            child_draft("two", "Child two"),
        ],
        findings: Vec::new(),
        expected_revision: None,
    };
    let service_a = FeedbackService::new(pool.clone());
    let service_b = FeedbackService::new(pool.clone());
    let (left, right) = tokio::join!(
        service_a.split_task(
            parent_id,
            &request,
            QueueActor::User(owner),
            None,
            Some("concurrent-split-key"),
            at(1),
        ),
        service_b.split_task(
            parent_id,
            &request,
            QueueActor::User(owner),
            None,
            Some("concurrent-split-key"),
            at(1),
        )
    );
    let left = left.expect("left split");
    let right = right.expect("right split");
    assert_eq!(usize::from(left.replayed) + usize::from(right.replayed), 1);
    assert_eq!(left.children.len(), 2);
    assert_eq!(right.children.len(), 2);
    assert_eq!(left.children[0].1.id, right.children[0].1.id);
    assert_eq!(left.children[1].1.id, right.children[1].1.id);
    assert_eq!(child_count(&pool, parent_id).await, 2);
    assert_eq!(event_count(&pool, "task.split", parent_id).await, 1);
    assert_eq!(audit_count(&pool, "task.split_created", parent_id).await, 1);

    // Unblock validation and state preconditions.
    let parent = QueueService::new(pool.clone())
        .get_task(parent_id)
        .await
        .unwrap()
        .unwrap();
    let not_blocked = service_a
        .unblock_task(
            parent_id,
            &UnblockRequest::default(),
            QueueActor::User(owner),
            Some(parent.revision),
            None,
            at(2),
        )
        .await
        .expect_err("not blocked");
    assert!(matches!(not_blocked, FeedbackError::Conflict(_)));

    let blocked_id = create_blocked_task(&pool, project, owner, "Unblock validation", at(3)).await;
    let blocked = QueueService::new(pool.clone())
        .get_task(blocked_id)
        .await
        .unwrap()
        .unwrap();
    let too_many = UnblockRequest {
        grant_extra_attempts: 26,
        ..UnblockRequest::default()
    };
    let error = service_a
        .unblock_task(
            blocked_id,
            &too_many,
            QueueActor::User(owner),
            Some(blocked.revision),
            None,
            at(4),
        )
        .await
        .expect_err("too many extra attempts");
    assert!(matches!(error, FeedbackError::Validation(_)));
    let stale = service_a
        .unblock_task(
            blocked_id,
            &UnblockRequest::default(),
            QueueActor::User(owner),
            Some(blocked.revision + 9),
            None,
            at(5),
        )
        .await
        .expect_err("stale revision");
    match stale {
        FeedbackError::RevisionConflict { current } => assert_eq!(current, blocked.revision),
        other => panic!("unexpected error: {other:?}"),
    }

    // Archived project is rejected for both mutations even on trusted service calls.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&pool)
        .await
        .expect("archive");
    let archived_split = service_a
        .split_task(
            parent_id,
            &request,
            QueueActor::User(owner),
            None,
            None,
            at(6),
        )
        .await
        .expect_err("archived split");
    assert!(matches!(archived_split, FeedbackError::Conflict(_)));
    let archived_unblock = service_a
        .unblock_task(
            blocked_id,
            &UnblockRequest::default(),
            QueueActor::User(owner),
            None,
            None,
            at(7),
        )
        .await
        .expect_err("archived unblock");
    assert!(matches!(archived_unblock, FeedbackError::Conflict(_)));
    let task = QueueService::new(pool.clone())
        .get_task(blocked_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(task.status, TaskStatus::Blocked);
    let view = task_view_from_record(&task).expect("task view");
    assert_eq!(view.status, atrium_contracts::domain::TaskStatus::Blocked);
    let row = sqlx::query("SELECT status FROM tasks WHERE id = $1")
        .bind(blocked_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(row.get::<String, _>("status"), "blocked");
    db.cleanup().await.expect("cleanup");
}
