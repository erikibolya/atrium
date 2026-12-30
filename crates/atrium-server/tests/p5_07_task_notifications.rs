//! P5-07: task notifications must commit with their domain transitions.

#![allow(clippy::too_many_lines)]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::capture::RoundArtifactKind;
use atrium_contracts::visual::NotificationKind;
use atrium_core::{RunStatus, TaskKind, TaskStatus};
use atrium_server::queue::{
    QueueActor, QueueService, RunTransitionInput, TaskTransitionInput, transition_run_in_tx,
};
use atrium_server::visual::{
    NewNotification, ProofRoundArtifactInput, ProofRoundInput, create_notification_in_tx,
    create_proof_round_in_tx,
};
use axum::http::{Method, StatusCode};
use p2_07_support::{add_membership, login, seed_account, seed_project, send_json};
use p5_support::*;
use serde_json::json;
use sqlx::{PgPool, Row};
use support::db::migrated_test_db_or_skip;
use time::OffsetDateTime;
use uuid::Uuid;

const PRIVATE: &str = "private task text 69421";

fn task_step(task_id: Uuid, to: TaskStatus) -> TaskTransitionInput {
    TaskTransitionInput {
        task_id,
        expected_status: None,
        expected_revision: None,
        to,
        reason: Some(PRIVATE.into()),
        attempt_budget: None,
        actor: QueueActor::System,
        now: OffsetDateTime::now_utc(),
    }
}

fn run_step(run_id: Uuid, to: RunStatus) -> RunTransitionInput {
    RunTransitionInput {
        run_id,
        expected_status: None,
        expected_revision: None,
        to,
        failure_reason: None,
        failure_feedback: None,
        failure_message: None,
        actor: QueueActor::System,
        now: OffsetDateTime::now_utc(),
    }
}

async fn running(pool: &PgPool, project: Uuid, author: Uuid) -> (Uuid, Uuid) {
    let task = create_task(pool, project, author, TaskKind::VisualTask, PRIVATE).await;
    queue_task(pool, task, author).await;
    let worker = seed_worker(pool, &format!("worker-{task}")).await;
    let run = claim_task(pool, project, worker).await.run.unwrap();
    assert_eq!(run.task_id, task);
    if run.status == RunStatus::Starting {
        QueueService::new(pool.clone())
            .transition_run(&run_step(run.id, RunStatus::Running))
            .await
            .unwrap();
    }
    (task, run.id)
}

async fn recipients(pool: &PgPool, task: Uuid, kind: &str, expected: &[Uuid]) {
    let rows = sqlx::query(
        "SELECT n.*, e.stream_id, e.project_id AS event_project, e.payload AS event_payload
         FROM notifications n LEFT JOIN events e ON e.type='notification.created'
           AND e.payload->>'notification_id'=n.id::text
         WHERE n.task_id=$1 AND n.kind=$2 ORDER BY n.account_id",
    )
    .bind(task)
    .bind(kind)
    .fetch_all(pool)
    .await
    .unwrap();
    let mut ids = expected.to_vec();
    ids.sort_unstable();
    assert_eq!(
        rows.iter()
            .map(|r| r.get::<Uuid, _>("account_id"))
            .collect::<Vec<_>>(),
        ids,
        "{kind}"
    );
    for row in rows {
        let account: Uuid = row.get("account_id");
        assert_eq!(
            row.get::<String, _>("stream_id"),
            format!("account:{account}")
        );
        assert!(row.get::<Option<Uuid>, _>("event_project").is_none());
        assert_eq!(
            row.get::<serde_json::Value, _>("event_payload"),
            json!({"account_id":account, "notification_id":row.get::<Uuid,_>("id"),
                   "project_id":row.get::<Uuid,_>("project_id"), "kind":kind})
        );
        assert_ne!(row.get::<String, _>("dedupe_key"), "");
        assert!(row.get::<Option<OffsetDateTime>, _>("read_at").is_none());
        for field in ["title", "summary"] {
            assert!(!row.get::<String, _>(field).contains(PRIVATE));
        }
        assert!(
            !row.get::<serde_json::Value, _>("payload")
                .to_string()
                .contains(PRIVATE)
        );
    }
}

async fn audit_count(pool: &PgPool, id: Uuid, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE target_id=$1 AND action=$2")
        .bind(id)
        .bind(action)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn human_review_and_success_follow_real_run_transitions_and_rollback() {
    let Some(db) = migrated_test_db_or_skip("p507_run_alerts").await else {
        return;
    };
    let app = default_app(&db);
    let pool = &app.pool;
    let admin = seed_account(pool, "admin@example.test", "owner").await;
    let project = seed_project(pool, "run-alerts", admin).await;
    let author = seed_account(pool, "author@example.test", "member").await;
    let manager = seed_account(pool, "manager@example.test", "member").await;
    let other = seed_account(pool, "other@example.test", "member").await;
    add_membership(pool, project, author, "member", admin).await;
    add_membership(pool, project, manager, "manager", admin).await;
    add_membership(pool, project, other, "member", admin).await;
    let service = QueueService::new(pool.clone());
    let (task, run) = running(pool, project, author).await;
    service
        .transition_task(&task_step(task, TaskStatus::Review))
        .await
        .unwrap();
    recipients(pool, task, "review_ready", &[]).await;
    let waiting = run_step(run, RunStatus::WaitingForApproval);
    let before = audit_count(pool, run, "run.status_changed").await;
    let mut tx = pool.begin().await.unwrap();
    transition_run_in_tx(&mut tx, &waiting).await.unwrap();
    let inside: i64 = sqlx::query_scalar("SELECT count(*) FROM notifications WHERE run_id=$1")
        .bind(run)
        .fetch_one(tx.as_mut())
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(inside, 2);
    assert_eq!(audit_count(pool, run, "run.status_changed").await, before);
    recipients(pool, task, "review_ready", &[]).await;
    service.transition_run(&waiting).await.unwrap();
    assert!(service.transition_run(&waiting).await.is_err());
    recipients(pool, task, "review_ready", &[author, manager]).await;
    assert_eq!(
        audit_count(pool, run, "run.status_changed").await,
        before + 1
    );
    service
        .transition_run(&run_step(run, RunStatus::Running))
        .await
        .unwrap();
    let success = run_step(run, RunStatus::Succeeded);
    service.transition_run(&success).await.unwrap();
    assert!(service.transition_run(&success).await.is_err());
    // Replay the same domain identity through the insert path, independently
    // of the state machine's refusal of the second terminal transition.
    let mut tx = pool.begin().await.unwrap();
    let replay = create_notification_in_tx(
        &mut tx,
        &NewNotification {
            account_id: author,
            project_id: Some(project),
            task_id: Some(task),
            run_id: Some(run),
            round_id: None,
            capture_id: None,
            kind: NotificationKind::AgentFinished,
            title: "Agent run succeeded".into(),
            summary: String::new(),
            dedupe_key: Some(format!("agent_finished:{run}")),
            now: success.now,
        },
    )
    .await
    .unwrap();
    assert!(replay.is_none());
    tx.commit().await.unwrap();
    recipients(pool, task, "agent_finished", &[author]).await;
    let events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE type='notification.created'")
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(events, 3);
    let session = login(&app, "author@example.test").await;
    let inbox = send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications",
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(inbox.status, StatusCode::OK);
    let items = inbox.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|n| n["run_id"] == run.to_string()));
    sqlx::query("DELETE FROM project_memberships WHERE account_id=$1")
        .bind(author)
        .execute(pool)
        .await
        .unwrap();
    let count = send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications/unread-count",
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(count.body["unread_count"], 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn new_blocks_include_parent_and_only_active_actionable_recipients() {
    let Some(db) = migrated_test_db_or_skip("p507_block_alerts").await else {
        return;
    };
    let app = default_app(&db);
    let pool = &app.pool;
    let owner = seed_account(pool, "owner@example.test", "owner").await;
    let project = seed_project(pool, "block-alerts", owner).await;
    let author = seed_account(pool, "author@example.test", "member").await;
    let manager = seed_account(pool, "manager@example.test", "member").await;
    let disabled = seed_account(pool, "disabled@example.test", "member").await;
    add_membership(pool, project, author, "member", owner).await;
    add_membership(pool, project, manager, "manager", owner).await;
    add_membership(pool, project, disabled, "manager", owner).await;
    sqlx::query("UPDATE accounts SET status='disabled' WHERE id=$1")
        .bind(disabled)
        .execute(pool)
        .await
        .unwrap();
    let service = QueueService::new(pool.clone());
    let task = create_task(pool, project, author, TaskKind::VisualTask, PRIVATE).await;
    queue_task(pool, task, author).await;
    let block = task_step(task, TaskStatus::Blocked);
    service.transition_task(&block).await.unwrap();
    assert!(service.transition_task(&block).await.is_err());
    recipients(pool, task, "needs_attention", &[author, manager]).await;
    service
        .transition_task(&task_step(task, TaskStatus::Ready))
        .await
        .unwrap();
    sqlx::query("UPDATE project_memberships SET role='viewer' WHERE account_id=$1")
        .bind(author)
        .execute(pool)
        .await
        .unwrap();
    service.transition_task(&block).await.unwrap();
    recipients(pool, task, "needs_attention", &[author, manager, manager]).await;
    let parent = create_task(pool, project, manager, TaskKind::Implementation, PRIVATE).await;
    let child = create_task(pool, project, manager, TaskKind::Implementation, PRIVATE).await;
    sqlx::query("UPDATE tasks SET parent_id=$1 WHERE id=$2")
        .bind(parent)
        .bind(child)
        .execute(pool)
        .await
        .unwrap();
    cancel_task_service(pool, child, manager, PRIVATE).await;
    recipients(pool, parent, "needs_attention", &[manager]).await;
    assert_eq!(audit_count(pool, parent, "task.status_changed").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn proof_and_success_only_go_to_an_author_with_current_read_access() {
    let Some(db) = migrated_test_db_or_skip("p507_proof_alerts").await else {
        return;
    };
    let app = default_app(&db);
    let pool = &app.pool;
    let owner = seed_account(pool, "owner@example.test", "owner").await;
    let project = seed_project(pool, "proof-alerts", owner).await;
    let author = seed_account(pool, "author@example.test", "member").await;
    add_membership(pool, project, author, "member", owner).await;
    add_membership(pool, project, owner, "manager", owner).await;
    let (task, run) = running(pool, project, author).await;
    let session = login(&app, "owner@example.test").await;
    let mut meta = screenshot_metadata(320, 200, vec![]);
    meta["task_id"] = json!(task);
    let shot = png_bytes(320, 200, 0);
    let response = upload_capture(
        &app,
        project,
        &session.mutation_headers(),
        &meta,
        Some(&shot),
        None,
        None,
        "shot.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let capture = Uuid::parse_str(response.body["capture"]["id"].as_str().unwrap()).unwrap();
    let (artifact_id, _, _) =
        seed_artifact_for_proof(&app, project, Some(task), owner, &png_bytes(320, 200, 2)).await;
    let input = ProofRoundInput {
        project_id: project,
        task_id: task,
        run_id: run,
        capture_id: capture,
        actor_kind: "user".into(),
        actor_id: owner.to_string(),
        created_by_account_id: Some(owner),
        summary: Some(PRIVATE.into()),
        source_client: Some("desktop".into()),
        artifacts: vec![ProofRoundArtifactInput {
            kind: RoundArtifactKind::Screenshot,
            artifact_id,
        }],
    };
    sqlx::query("UPDATE project_memberships SET role='viewer' WHERE account_id=$1")
        .bind(author)
        .execute(pool)
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    let round = create_proof_round_in_tx(&mut tx, &input, OffsetDateTime::now_utc())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    recipients(pool, task, "proof_ready", &[author]).await;
    let refs: (Uuid, Uuid, Uuid) = sqlx::query_as(
        "SELECT run_id,round_id,capture_id FROM notifications WHERE kind='proof_ready'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(refs, (run, round.round.id.as_uuid(), capture));
    assert_eq!(audit_count(pool, refs.1, "round.created").await, 1);
    sqlx::query("DELETE FROM project_memberships WHERE account_id=$1")
        .bind(author)
        .execute(pool)
        .await
        .unwrap();
    let service = QueueService::new(pool.clone());
    service
        .transition_task(&task_step(task, TaskStatus::Review))
        .await
        .unwrap();
    service
        .transition_run(&run_step(run, RunStatus::Succeeded))
        .await
        .unwrap();
    recipients(pool, task, "agent_finished", &[]).await;
    recipients(pool, task, "review_ready", &[]).await;
    db.cleanup().await.unwrap();
}
