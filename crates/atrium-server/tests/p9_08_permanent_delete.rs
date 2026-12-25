//! P9-08 permanent delete lifecycle on real PostgreSQL:
//! exact name/title confirmation, active work refusals, last-active replacement guard, project
//! isolation, owned-link/artifact cleanup, durable cleanup jobs/worker contract, audit/event
//! evidence, idempotent replay, preserved soft delete and idempotent migration replay.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_03_support;
mod support;

use axum::http::{HeaderMap, Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, create_pat, dt, insert_artifact,
    login, seed_account, seed_command, seed_project, seed_run, seed_task, seed_worker, send_json,
};
use support::db::migrated_test_db_or_skip;

const NOW_TEXT: &str = "2026-12-16T12:00:00.000Z";

fn now() -> OffsetDateTime {
    dt(NOW_TEXT)
}

async fn project_with_manager(app: &TestApp, slug: &str, name: &str, email: &str) -> (Uuid, Uuid) {
    let manager = seed_account(&app.pool, email, "member").await;
    let project = seed_project(&app.pool, slug, name, manager).await;
    add_membership(&app.pool, project, manager, "manager", manager).await;
    (project, manager)
}

async fn post_json(
    app: &TestApp,
    path: &str,
    headers: HeaderMap,
    body: Value,
) -> p7_03_support::TestResponse {
    send_json(app, Method::POST, path, headers, Some(&body)).await
}

async fn receipt_count(pool: &sqlx::PgPool, target_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM delete_receipts WHERE target_id = $1")
        .bind(target_id)
        .fetch_one(pool)
        .await
        .expect("receipt count")
}

async fn soft_delete_project_via(
    app: &TestApp,
    headers: HeaderMap,
    project: Uuid,
) -> p7_03_support::TestResponse {
    p7_03_support::send(
        app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}"),
        headers,
        None,
    )
    .await
}

#[tokio::test]
async fn task_permanent_delete_requires_confirmation_cleans_links_audits_and_replays_idempotently()
{
    let Some(db) = migrated_test_db_or_skip(
        "task_permanent_delete_requires_confirmation_cleans_links_audits_and_replays_idempotently",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let (project, manager) = project_with_manager(
        &app,
        "p908-task-a",
        "P908 Task Project",
        "p908-task-manager@example.test",
    )
    .await;
    let (other_project, _other_manager) = project_with_manager(
        &app,
        "p908-task-b",
        "P908 Other Project",
        "p908-task-other@example.test",
    )
    .await;
    let outsider_account =
        seed_account(&app.pool, "p908-task-outsider@example.test", "member").await;
    let _ = &outsider_account;
    let outsider_session = login(&app, "p908-task-outsider@example.test").await;
    let viewer = seed_account(&app.pool, "p908-task-viewer@example.test", "member").await;
    add_membership(&app.pool, project, viewer, "viewer", manager).await;
    let viewer_session = login(&app, "p908-task-viewer@example.test").await;
    let manager_session = login(&app, "p908-task-manager@example.test").await;

    let task = seed_task(
        &app.pool,
        project,
        "Purge receipt export",
        "done",
        1,
        0,
        5,
        5,
    )
    .await;
    let prerequisite = seed_task(&app.pool, project, "Prerequisite task", "done", 0, 0, 5, 5).await;
    let dependent = seed_task(&app.pool, project, "Dependent task", "done", 0, 0, 5, 5).await;
    let other_task = seed_task(
        &app.pool,
        other_project,
        "Other project task",
        "done",
        0,
        0,
        5,
        5,
    )
    .await;

    sqlx::query(
        "INSERT INTO task_dependencies (task_id, depends_on_task_id, project_id) VALUES \
         ($1, $2, $3), ($4, $1, $3)",
    )
    .bind(task)
    .bind(prerequisite)
    .bind(project)
    .bind(dependent)
    .execute(&app.pool)
    .await
    .expect("dependency edges");
    // Brief node link, notification and task-scoped budget rows owned by the task.
    let brief_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO brief_documents (id, project_id, title, created_by) VALUES ($1, $2, 'Brief', $3)",
    )
    .bind(brief_id)
    .bind(project)
    .bind(manager)
    .execute(&app.pool)
    .await
    .expect("brief");
    sqlx::query(
        "INSERT INTO brief_node_links (id, brief_id, project_id, revision, node_id, task_id, created_by) \
         VALUES ($1, $2, $3, 1, 'node-1', $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(brief_id)
    .bind(project)
    .bind(task)
    .bind(manager)
    .execute(&app.pool)
    .await
    .expect("brief node link");
    sqlx::query(
        "INSERT INTO notifications (id, account_id, project_id, task_id, kind, title, summary) \
         VALUES ($1, $2, $3, $4, 'system', 'Task notice', 'Task notice summary')",
    )
    .bind(Uuid::now_v7())
    .bind(manager)
    .bind(project)
    .bind(task)
    .execute(&app.pool)
    .await
    .expect("notification");
    sqlx::query(
        "INSERT INTO budget_limits (id, project_id, task_id, scope, limit_micros, created_at, updated_at) \
         VALUES ($1, $2, $3, 'task', 1000000, $4, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(task)
    .bind(now())
    .execute(&app.pool)
    .await
    .expect("task budget limit");
    sqlx::query(
        "INSERT INTO budget_reservations (id, project_id, task_id, reservation_key, cost_micros, tokens, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 0, 0, $5, $5) ON CONFLICT (reservation_key) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(task)
    .bind(format!("p908-res-{}", Uuid::now_v7()))
    .bind(now())
    .execute(&app.pool)
    .await
    .expect("reservation");

    let run = seed_run(&app.pool, task, None, "succeeded", None, None).await;
    sqlx::query("UPDATE runs SET branch_name = $2 WHERE id = $1")
        .bind(run)
        .bind(format!("atrium/task-{task}"))
        .execute(&app.pool)
        .await
        .expect("run branch");
    let (artifact_id, _storage_key, _sha) =
        insert_artifact(&app, project, "evidence.log", b"evidence bytes").await;
    sqlx::query("UPDATE artifacts SET task_id = $2, run_id = $3 WHERE id = $1")
        .bind(artifact_id)
        .bind(task)
        .bind(run)
        .execute(&app.pool)
        .await
        .expect("artifact links");
    let (other_artifact, _other_key, _other_sha) =
        insert_artifact(&app, other_project, "other.log", b"other project bytes").await;

    // Isolation and authorization refusals happen before any state change.
    let outsider = post_json(
        &app,
        &format!("/api/v1/tasks/{task}/permanent-delete"),
        outsider_session.mutation_headers(),
        json!({ "confirmation": "Purge receipt export" }),
    )
    .await;
    outsider.assert_error(StatusCode::NOT_FOUND, "not_found");
    let viewer = post_json(
        &app,
        &format!("/api/v1/tasks/{task}/permanent-delete"),
        viewer_session.mutation_headers(),
        json!({ "confirmation": "Purge receipt export" }),
    )
    .await;
    viewer.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Confirmation is exact (trimmed, case-sensitive); mismatch changes nothing.
    for wrong in [
        "purge receipt export",
        "Purge receipt",
        "Other project task",
    ] {
        let mismatch = post_json(
            &app,
            &format!("/api/v1/tasks/{task}/permanent-delete"),
            manager_session.mutation_headers(),
            json!({ "confirmation": wrong }),
        )
        .await;
        mismatch.assert_error(StatusCode::CONFLICT, "conflict");
        assert_eq!(
            mismatch.body["error"]["details"]["reason"],
            "confirmation_mismatch"
        );
    }
    let still_present: (Option<OffsetDateTime>, Option<OffsetDateTime>) =
        sqlx::query_as("SELECT deleted_at, permanently_deleted_at FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(&app.pool)
            .await
            .expect("task row");
    assert!(still_present.0.is_none() && still_present.1.is_none());
    assert_eq!(receipt_count(&app.pool, task).await, 0);

    let deleted = post_json(
        &app,
        &format!("/api/v1/tasks/{task}/permanent-delete"),
        manager_session.mutation_headers(),
        json!({ "confirmation": "  Purge receipt export  " }),
    )
    .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    assert_eq!(deleted.body["deleted"], true);
    assert_eq!(deleted.body["already_deleted"], false);
    assert_eq!(deleted.body["target_type"], "task");
    assert_eq!(deleted.body["task_id"], task.to_string());
    assert_eq!(deleted.body["project_id"], project.to_string());
    assert_eq!(deleted.body["repository_untouched"], true);
    assert_eq!(deleted.body["summary"]["tasks_tombstoned"], 1);
    assert_eq!(deleted.body["summary"]["dependency_edges_removed"], 2);
    assert_eq!(deleted.body["summary"]["brief_links_removed"], 1);
    assert_eq!(deleted.body["summary"]["notifications_removed"], 1);
    assert_eq!(deleted.body["summary"]["budgets_removed"], 2);
    assert_eq!(deleted.body["summary"]["artifacts_marked_deleted"], 1);
    let receipt_id = deleted.body["receipt_id"]
        .as_str()
        .expect("receipt id")
        .to_owned();
    let job_id = deleted.body["cleanup_job"]["id"]
        .as_str()
        .expect("job id")
        .to_owned();
    assert_eq!(deleted.body["cleanup_job"]["status"], "queued");
    assert_eq!(deleted.body["cleanup_job"]["kind"], "workspace_artifacts");
    assert_eq!(
        deleted.body["cleanup_job"]["inventory"]["repository_untouched"],
        true
    );
    assert_eq!(
        deleted.body["cleanup_job"]["inventory"]["task_ids"],
        json!([task.to_string()])
    );
    assert_eq!(
        deleted.body["cleanup_job"]["inventory"]["run_ids"],
        json!([run.to_string()])
    );
    assert!(
        deleted.body["cleanup_job"]["inventory"]["branches"]
            .as_array()
            .unwrap()
            .iter()
            .any(|branch| branch == &format!("atrium/task-{task}"))
    );
    assert!(
        deleted.body["cleanup_job"]["inventory"]["evidence_directories"]
            .as_array()
            .unwrap()
            .iter()
            .any(|path| path == &format!(".atrium/evidence/{run}"))
    );
    assert!(
        deleted.body["cleanup_job"]["inventory"]["intake_directories"]
            .as_array()
            .unwrap()
            .iter()
            .any(|path| path == &format!(".atrium/intake/{task}"))
    );

    // Persisted state: tombstone, cleaned owned links, retained immutable run/audit/event.
    let task_row = sqlx::query(
        "SELECT deleted_at, permanently_deleted_at, title, revision FROM tasks WHERE id = $1",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .expect("tombstoned task");
    assert!(
        task_row
            .try_get::<Option<OffsetDateTime>, _>("deleted_at")
            .unwrap()
            .is_some()
    );
    assert!(
        task_row
            .try_get::<Option<OffsetDateTime>, _>("permanently_deleted_at")
            .unwrap()
            .is_some()
    );
    assert_eq!(
        task_row.try_get::<String, _>("title").unwrap(),
        "Purge receipt export"
    );
    assert!(task_row.try_get::<i64, _>("revision").unwrap() >= 2);
    let edges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM task_dependencies WHERE task_id = $1 OR depends_on_task_id = $1",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .expect("edges");
    assert_eq!(edges, 0);
    let brief_links: i64 =
        sqlx::query_scalar("SELECT count(*) FROM brief_node_links WHERE task_id = $1")
            .bind(task)
            .fetch_one(&app.pool)
            .await
            .expect("brief links");
    assert_eq!(brief_links, 0);
    let notifications: i64 =
        sqlx::query_scalar("SELECT count(*) FROM notifications WHERE task_id = $1")
            .bind(task)
            .fetch_one(&app.pool)
            .await
            .expect("notifications");
    assert_eq!(notifications, 0);
    let budget_rows: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM budget_limits WHERE task_id = $1) + \
                (SELECT count(*) FROM budget_reservations WHERE task_id = $1)",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .expect("budgets");
    assert_eq!(budget_rows, 0);
    let artifact_deleted_at: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT deleted_at FROM artifacts WHERE id = $1")
            .bind(artifact_id)
            .fetch_one(&app.pool)
            .await
            .expect("artifact deleted_at");
    assert!(artifact_deleted_at.is_some());
    let run_still_retained: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE id = $1")
        .bind(run)
        .fetch_one(&app.pool)
        .await
        .expect("run retained");
    assert_eq!(run_still_retained, 1);

    let receipt = sqlx::query(
        "SELECT target_type, target_name, actor_account_id, project_id, replacement_project_id \
         FROM delete_receipts WHERE id = $1",
    )
    .bind(Uuid::parse_str(&receipt_id).expect("receipt uuid"))
    .fetch_one(&app.pool)
    .await
    .expect("receipt row");
    assert_eq!(receipt.try_get::<String, _>("target_type").unwrap(), "task");
    assert_eq!(
        receipt.try_get::<String, _>("target_name").unwrap(),
        "Purge receipt export"
    );
    assert_eq!(
        receipt
            .try_get::<Option<Uuid>, _>("actor_account_id")
            .unwrap(),
        Some(manager)
    );
    assert_eq!(
        receipt.try_get::<Option<Uuid>, _>("project_id").unwrap(),
        Some(project)
    );
    let job_status: String =
        sqlx::query_scalar("SELECT status FROM delete_cleanup_jobs WHERE id = $1")
            .bind(Uuid::parse_str(&job_id).expect("job uuid"))
            .fetch_one(&app.pool)
            .await
            .expect("job row");
    assert_eq!(job_status, "queued");
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'task.permanently_deleted' \
           AND target_id = $1 AND project_id = $2",
    )
    .bind(task)
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("audit");
    assert_eq!(audit_count, 1);
    let event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'task.permanently_deleted' AND task_id = $1",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .expect("event");
    assert_eq!(event_count, 1);

    // Hidden from reads/board; other task and other project untouched.
    let get_task = p7_03_support::send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    get_task.assert_error(StatusCode::NOT_FOUND, "not_found");
    let board = p7_03_support::send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/board"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(board.status, StatusCode::OK, "{}", board.text);
    assert!(
        board.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["id"] != task.to_string())
    );
    let other_task_exists: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT deleted_at FROM tasks WHERE id = $1")
            .bind(other_task)
            .fetch_one(&app.pool)
            .await
            .expect("other task");
    assert!(other_task_exists.is_none());
    let other_artifact_deleted: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT deleted_at FROM artifacts WHERE id = $1")
            .bind(other_artifact)
            .fetch_one(&app.pool)
            .await
            .expect("other artifact");
    assert!(other_artifact_deleted.is_none());

    // Idempotent replay returns the same receipt/job without duplicating audit/events.
    let replay = post_json(
        &app,
        &format!("/api/v1/tasks/{task}/permanent-delete"),
        manager_session.mutation_headers(),
        json!({ "confirmation": "Purge receipt export" }),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["already_deleted"], true);
    assert_eq!(replay.body["receipt_id"], receipt_id);
    assert_eq!(replay.body["cleanup_job"]["id"], job_id);
    let audit_count_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'task.permanently_deleted' \
           AND target_id = $1",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .expect("audit after replay");
    assert_eq!(audit_count_after, 1);
    assert_eq!(receipt_count(&app.pool, task).await, 1);
    let replay_wrong = post_json(
        &app,
        &format!("/api/v1/tasks/{task}/permanent-delete"),
        manager_session.mutation_headers(),
        json!({ "confirmation": "Purge receipt" }),
    )
    .await;
    replay_wrong.assert_error(StatusCode::CONFLICT, "conflict");

    // Soft delete remains a distinct, non-permanent operation with no receipt/cleanup job.
    let soft_project = seed_project(&app.pool, "p908-soft", "P908 Soft Project", manager).await;
    add_membership(&app.pool, soft_project, manager, "manager", manager).await;
    let soft_task = seed_task(&app.pool, soft_project, "Soft task", "backlog", 0, 0, 5, 5).await;
    let soft_task_delete = p7_03_support::send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tasks/{soft_task}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(
        soft_task_delete.status,
        StatusCode::OK,
        "{}",
        soft_task_delete.text
    );
    let soft_row: (Option<OffsetDateTime>, Option<OffsetDateTime>) =
        sqlx::query_as("SELECT deleted_at, permanently_deleted_at FROM tasks WHERE id = $1")
            .bind(soft_task)
            .fetch_one(&app.pool)
            .await
            .expect("soft row");
    assert!(soft_row.0.is_some());
    assert!(soft_row.1.is_none());
    assert_eq!(receipt_count(&app.pool, soft_task).await, 0);
    let soft_project_delete =
        soft_delete_project_via(&app, manager_session.mutation_headers(), soft_project).await;
    assert_eq!(
        soft_project_delete.status,
        StatusCode::OK,
        "{}",
        soft_project_delete.text
    );
    let soft_project_row: (Option<OffsetDateTime>, Option<OffsetDateTime>) =
        sqlx::query_as("SELECT deleted_at, permanently_deleted_at FROM projects WHERE id = $1")
            .bind(soft_project)
            .fetch_one(&app.pool)
            .await
            .expect("soft project");
    assert!(soft_project_row.0.is_some());
    assert!(soft_project_row.1.is_none());
    assert_eq!(receipt_count(&app.pool, soft_project).await, 0);

    let _ = outsider;

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn permanent_delete_refuses_active_runs_leases_and_pending_commands_for_task_and_project() {
    let Some(db) = migrated_test_db_or_skip(
        "permanent_delete_refuses_active_runs_leases_and_pending_commands_for_task_and_project",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let (project, manager) = project_with_manager(
        &app,
        "p908-refuse",
        "P908 Refusal Project",
        "p908-refuse@example.test",
    )
    .await;
    let session = login(&app, "p908-refuse@example.test").await;
    let worker = seed_worker(&app.pool, "p908-refuse-worker").await;

    // Parent goal with an active child refuses permanent delete.
    let goal = seed_task(
        &app.pool,
        project,
        "Goal with children",
        "backlog",
        0,
        0,
        5,
        5,
    )
    .await;
    let child = seed_task(&app.pool, project, "Child task", "done", 0, 0, 5, 5).await;
    sqlx::query("UPDATE tasks SET parent_id = $2 WHERE id = $1")
        .bind(child)
        .bind(goal)
        .execute(&app.pool)
        .await
        .expect("parent link");
    let goal_refused = post_json(
        &app,
        &format!("/api/v1/tasks/{goal}/permanent-delete"),
        session.mutation_headers(),
        json!({ "confirmation": "Goal with children" }),
    )
    .await;
    goal_refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        goal_refused.body["error"]["details"]["reason"],
        "goal_has_children"
    );

    // Active run refusal for a task.
    let run_task = seed_task(
        &app.pool,
        project,
        "Task with active run",
        "done",
        0,
        0,
        5,
        5,
    )
    .await;
    let active_run = seed_run(&app.pool, run_task, None, "running", None, None).await;
    let run_refused = post_json(
        &app,
        &format!("/api/v1/tasks/{run_task}/permanent-delete"),
        session.mutation_headers(),
        json!({ "confirmation": "Task with active run" }),
    )
    .await;
    run_refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(run_refused.body["error"]["details"]["reason"], "active_run");
    assert_eq!(
        run_refused.body["error"]["details"]["run_id"],
        active_run.to_string()
    );
    let still_visible: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT permanently_deleted_at FROM tasks WHERE id = $1")
            .bind(run_task)
            .fetch_one(&app.pool)
            .await
            .expect("task visible");
    assert!(still_visible.is_none());

    // Live lease refusal from a claimed/running worker command.
    let lease_task = seed_task(
        &app.pool,
        project,
        "Task with live lease",
        "done",
        0,
        0,
        5,
        5,
    )
    .await;
    let running_cmd = seed_command(
        &app.pool,
        project,
        lease_task,
        None,
        Some(worker),
        "running",
        Some(now() + time::Duration::seconds(60)),
        Some(&"a".repeat(64)),
    )
    .await;
    let lease_refused = post_json(
        &app,
        &format!("/api/v1/tasks/{lease_task}/permanent-delete"),
        session.mutation_headers(),
        json!({ "confirmation": "Task with live lease" }),
    )
    .await;
    lease_refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        lease_refused.body["error"]["details"]["reason"],
        "live_lease"
    );
    assert_eq!(
        lease_refused.body["error"]["details"]["command_id"],
        running_cmd.to_string()
    );

    // Expired lease still blocks as a pending command (never silently deleted).
    sqlx::query("UPDATE worker_commands SET lease_expires_at = $2 WHERE id = $1")
        .bind(running_cmd)
        .bind(now() - time::Duration::seconds(60))
        .execute(&app.pool)
        .await
        .expect("expire lease");
    let expired_cmd_refused = post_json(
        &app,
        &format!("/api/v1/tasks/{lease_task}/permanent-delete"),
        session.mutation_headers(),
        json!({ "confirmation": "Task with live lease" }),
    )
    .await;
    expired_cmd_refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        expired_cmd_refused.body["error"]["details"]["reason"],
        "pending_commands"
    );
    sqlx::query("DELETE FROM worker_commands WHERE id = $1")
        .bind(running_cmd)
        .execute(&app.pool)
        .await
        .expect("remove command");

    // Queued command refusal.
    let queued_task = seed_task(
        &app.pool,
        project,
        "Task with queued command",
        "ready",
        0,
        0,
        5,
        5,
    )
    .await;
    let queued_cmd = seed_command(
        &app.pool,
        project,
        queued_task,
        None,
        None,
        "queued",
        None,
        None,
    )
    .await;
    let queued_refused = post_json(
        &app,
        &format!("/api/v1/tasks/{queued_task}/permanent-delete"),
        session.mutation_headers(),
        json!({ "confirmation": "Task with queued command" }),
    )
    .await;
    queued_refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        queued_refused.body["error"]["details"]["reason"],
        "pending_commands"
    );
    assert_eq!(
        queued_refused.body["error"]["details"]["command_id"],
        queued_cmd.to_string()
    );

    // Project-level refusals on a clean project: live lease, pending command, active run.
    let (project2, project2_manager) = project_with_manager(
        &app,
        "p908-refuse-project",
        "P908 Refusal Project Two",
        "p908-refuse2@example.test",
    )
    .await;
    let session2 = login(&app, "p908-refuse2@example.test").await;
    let project_task = seed_task(
        &app.pool,
        project2,
        "Project refusal task",
        "done",
        0,
        0,
        5,
        5,
    )
    .await;
    let project_cmd = seed_command(
        &app.pool,
        project2,
        project_task,
        None,
        Some(worker),
        "running",
        Some(now() + time::Duration::seconds(60)),
        Some(&"b".repeat(64)),
    )
    .await;
    let project_lease_refused = post_json(
        &app,
        &format!("/api/v1/projects/{project2}/permanent-delete"),
        session2.mutation_headers(),
        json!({ "confirmation": "P908 Refusal Project Two" }),
    )
    .await;
    project_lease_refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        project_lease_refused.body["error"]["details"]["reason"],
        "live_lease"
    );
    sqlx::query("UPDATE worker_commands SET lease_expires_at = $2 WHERE id = $1")
        .bind(project_cmd)
        .bind(now() - time::Duration::seconds(60))
        .execute(&app.pool)
        .await
        .expect("expire project lease");
    let project_pending = post_json(
        &app,
        &format!("/api/v1/projects/{project2}/permanent-delete"),
        session2.mutation_headers(),
        json!({ "confirmation": "P908 Refusal Project Two" }),
    )
    .await;
    project_pending.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        project_pending.body["error"]["details"]["reason"],
        "pending_commands"
    );
    sqlx::query("UPDATE worker_commands SET status = 'failed', finished_at = now() WHERE id = $1")
        .bind(project_cmd)
        .execute(&app.pool)
        .await
        .expect("finish project command");
    let project_run = seed_run(
        &app.pool,
        project_task,
        None,
        "waiting_for_approval",
        None,
        None,
    )
    .await;
    let project_active_run = post_json(
        &app,
        &format!("/api/v1/projects/{project2}/permanent-delete"),
        session2.mutation_headers(),
        json!({ "confirmation": "P908 Refusal Project Two" }),
    )
    .await;
    project_active_run.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        project_active_run.body["error"]["details"]["reason"],
        "active_run"
    );
    assert_eq!(
        project_active_run.body["error"]["details"]["run_id"],
        project_run.to_string()
    );
    let _ = (project2_manager, queued_cmd, active_run);

    // No refusal mutated rows or created receipts/jobs.
    let receipts: i64 = sqlx::query_scalar("SELECT count(*) FROM delete_receipts")
        .fetch_one(&app.pool)
        .await
        .expect("receipts");
    assert_eq!(receipts, 0);
    let jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM delete_cleanup_jobs")
        .fetch_one(&app.pool)
        .await
        .expect("jobs");
    assert_eq!(jobs, 0);
    let _ = manager;

    // Task status Running/Review also refuses even without a run/command.
    let review_task = seed_task(&app.pool, project, "Task in review", "review", 0, 0, 5, 5).await;
    let review_refused = post_json(
        &app,
        &format!("/api/v1/tasks/{review_task}/permanent-delete"),
        session.mutation_headers(),
        json!({ "confirmation": "Task in review" }),
    )
    .await;
    review_refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        review_refused.body["error"]["details"]["reason"],
        "task_in_review"
    );

    // The permanent-delete endpoint must leave a durable gap in the goal too.
    let removed = post_json(
        &app,
        &format!("/api/v1/tasks/{child}/permanent-delete"),
        session.mutation_headers(),
        json!({ "confirmation": "Child task" }),
    )
    .await;
    assert_eq!(removed.status, StatusCode::OK, "{}", removed.text);
    let replay = post_json(
        &app,
        &format!("/api/v1/tasks/{child}/permanent-delete"),
        session.mutation_headers(),
        json!({ "confirmation": "Child task" }),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE task_id=$1 AND payload->>'reason'='child_deleted'",
    )
    .bind(goal)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(events, 1, "receipt replay must not restart goal acceptance");
    let parent: (String, Option<String>, Option<Vec<Uuid>>) = sqlx::query_as(
        "SELECT t.status,t.needs_attention_reason,a.children FROM tasks t
         LEFT JOIN goal_acceptance_plans a ON a.task_id=t.id WHERE t.id=$1",
    )
    .bind(goal)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        parent,
        (
            "blocked".into(),
            Some("goal_scope_incomplete".into()),
            Some(vec![child])
        )
    );

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn project_permanent_delete_requires_replacement_cleans_project_and_replays_as_receipt_actor()
{
    let Some(db) = migrated_test_db_or_skip(
        "project_permanent_delete_requires_replacement_cleans_project_and_replays_as_receipt_actor",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let manager = seed_account(&app.pool, "p908-proj-manager@example.test", "member").await;
    let viewer = seed_account(&app.pool, "p908-proj-viewer@example.test", "member").await;
    let outsider = seed_account(&app.pool, "p908-proj-outsider@example.test", "member").await;
    let project = seed_project(&app.pool, "p908-proj-a", "P908 Primary Project", manager).await;
    add_membership(&app.pool, project, manager, "manager", manager).await;
    add_membership(&app.pool, project, viewer, "viewer", manager).await;
    let replacement = seed_project(
        &app.pool,
        "p908-proj-b",
        "P908 Replacement Project",
        manager,
    )
    .await;
    add_membership(&app.pool, replacement, manager, "manager", manager).await;
    let outsider_project =
        seed_project(&app.pool, "p908-proj-c", "P908 Outsider Project", outsider).await;
    add_membership(&app.pool, outsider_project, outsider, "manager", outsider).await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = $2 WHERE id = $1")
        .bind(replacement)
        .bind(now())
        .execute(&app.pool)
        .await
        .expect("archive replacement");

    // Make outsider_project archived too so replacement is the only archived candidate; target is
    // last active project.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = $2 WHERE id = $1")
        .bind(outsider_project)
        .bind(now())
        .execute(&app.pool)
        .await
        .expect("archive outsider project");

    let manager_session = login(&app, "p908-proj-manager@example.test").await;
    let viewer_session = login(&app, "p908-proj-viewer@example.test").await;
    let outsider_session = login(&app, "p908-proj-outsider@example.test").await;

    let task_a = seed_task(&app.pool, project, "Project task", "done", 1, 0, 5, 5).await;
    let task_b = seed_task(
        &app.pool,
        project,
        "Second project task",
        "done",
        0,
        0,
        5,
        5,
    )
    .await;
    sqlx::query(
        "INSERT INTO task_dependencies (task_id, depends_on_task_id, project_id) VALUES ($1, $2, $3)",
    )
    .bind(task_b)
    .bind(task_a)
    .bind(project)
    .execute(&app.pool)
    .await
    .expect("project dependency edge");
    let run_a = seed_run(&app.pool, task_a, None, "succeeded", None, None).await;
    sqlx::query("UPDATE runs SET branch_name = $2 WHERE id = $1")
        .bind(run_a)
        .bind(format!("atrium/task-{task_a}"))
        .execute(&app.pool)
        .await
        .expect("run branch");
    let (artifact_a, _, _) = insert_artifact(&app, project, "a.log", b"project artifact").await;
    sqlx::query("UPDATE artifacts SET task_id = $2, run_id = $3 WHERE id = $1")
        .bind(artifact_a)
        .bind(task_a)
        .bind(run_a)
        .execute(&app.pool)
        .await
        .expect("artifact links");
    let task_other = seed_task(
        &app.pool,
        replacement,
        "Replacement task",
        "done",
        0,
        0,
        5,
        5,
    )
    .await;
    let (artifact_b, _, _) =
        insert_artifact(&app, replacement, "b.log", b"replacement artifact").await;
    sqlx::query("UPDATE artifacts SET task_id = $2 WHERE id = $1")
        .bind(artifact_b)
        .bind(task_other)
        .execute(&app.pool)
        .await
        .expect("replacement artifact link");
    let _pat = create_pat(
        &app.pool,
        manager,
        &[project],
        &["project:read"],
        false,
        "p908-project-pat",
    )
    .await;
    let _agent =
        create_agent_token(&app.pool, manager, &[project], &["worker:execute"], None).await;
    sqlx::query(
        "INSERT INTO project_artifact_quotas (project_id, max_bytes, max_count, updated_at) \
         VALUES ($1, 1000, 10, $2)",
    )
    .bind(project)
    .bind(now())
    .execute(&app.pool)
    .await
    .expect("quota");

    // Authorization/isolation.
    let outsider = post_json(
        &app,
        &format!("/api/v1/projects/{project}/permanent-delete"),
        outsider_session.mutation_headers(),
        json!({ "confirmation": "P908 Primary Project" }),
    )
    .await;
    outsider.assert_error(StatusCode::NOT_FOUND, "not_found");
    let viewer_refused = post_json(
        &app,
        &format!("/api/v1/projects/{project}/permanent-delete"),
        viewer_session.mutation_headers(),
        json!({ "confirmation": "P908 Primary Project" }),
    )
    .await;
    viewer_refused.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Confirmation mismatch and last-active replacement rules.
    let mismatch = post_json(
        &app,
        &format!("/api/v1/projects/{project}/permanent-delete"),
        manager_session.mutation_headers(),
        json!({ "confirmation": "p908 primary project" }),
    )
    .await;
    mismatch.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        mismatch.body["error"]["details"]["reason"],
        "confirmation_mismatch"
    );

    let no_replacement = post_json(
        &app,
        &format!("/api/v1/projects/{project}/permanent-delete"),
        manager_session.mutation_headers(),
        json!({ "confirmation": "P908 Primary Project" }),
    )
    .await;
    no_replacement.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        no_replacement.body["error"]["details"]["reason"],
        "replacement_required"
    );
    let self_replacement = post_json(
        &app,
        &format!("/api/v1/projects/{project}/permanent-delete"),
        manager_session.mutation_headers(),
        json!({
            "confirmation": "P908 Primary Project",
            "replacement_project_id": project
        }),
    )
    .await;
    self_replacement.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        self_replacement.body["error"]["details"]["reason"],
        "replacement_invalid"
    );
    let deleted_target_replacement = post_json(
        &app,
        &format!("/api/v1/projects/{project}/permanent-delete"),
        manager_session.mutation_headers(),
        json!({
            "confirmation": "P908 Primary Project",
            "replacement_project_id": Uuid::now_v7()
        }),
    )
    .await;
    deleted_target_replacement.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        deleted_target_replacement.body["error"]["details"]["reason"],
        "replacement_invalid"
    );

    let deleted = post_json(
        &app,
        &format!("/api/v1/projects/{project}/permanent-delete"),
        manager_session.mutation_headers(),
        json!({
            "confirmation": "P908 Primary Project",
            "replacement_project_id": replacement
        }),
    )
    .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    assert_eq!(deleted.body["deleted"], true);
    assert_eq!(deleted.body["already_deleted"], false);
    assert_eq!(deleted.body["target_type"], "project");
    assert_eq!(deleted.body["project_id"], project.to_string());
    assert_eq!(
        deleted.body["replacement_project_id"],
        replacement.to_string()
    );
    assert_eq!(deleted.body["repository_untouched"], true);
    assert_eq!(deleted.body["summary"]["tasks_tombstoned"], 2);
    assert_eq!(deleted.body["summary"]["dependency_edges_removed"], 1);
    assert_eq!(deleted.body["summary"]["artifacts_marked_deleted"], 1);
    assert_eq!(deleted.body["summary"]["membership_links_removed"], 6);
    assert_eq!(deleted.body["cleanup_job"]["status"], "queued");
    let inventory = &deleted.body["cleanup_job"]["inventory"];
    assert_eq!(inventory["repository_untouched"], true);
    assert_eq!(inventory["task_ids"].as_array().unwrap().len(), 2);
    assert!(
        inventory["task_ids"]
            .as_array()
            .unwrap()
            .iter()
            .any(|id| id == &task_a.to_string())
    );
    assert!(
        inventory["evidence_directories"]
            .as_array()
            .unwrap()
            .iter()
            .any(|path| path == &format!(".atrium/evidence/{run_a}"))
    );
    let receipt_id = deleted.body["receipt_id"]
        .as_str()
        .expect("receipt")
        .to_owned();
    let job_id = deleted.body["cleanup_job"]["id"]
        .as_str()
        .expect("job")
        .to_owned();

    // Replacement restored to active; target tombstoned; memberships/token/quota links cleaned.
    let replacement_row: (String, Option<OffsetDateTime>, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, archived_at, permanently_deleted_at FROM projects WHERE id = $1",
    )
    .bind(replacement)
    .fetch_one(&app.pool)
    .await
    .expect("replacement row");
    assert_eq!(replacement_row.0, "active");
    assert!(replacement_row.1.is_none());
    assert!(replacement_row.2.is_none());
    let project_row: (String, Option<OffsetDateTime>, Option<OffsetDateTime>, Option<OffsetDateTime>) =
        sqlx::query_as(
            "SELECT status, archived_at, deleted_at, permanently_deleted_at FROM projects WHERE id = $1",
        )
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .expect("deleted project row");
    assert!(project_row.2.is_some());
    assert!(project_row.3.is_some());
    let task_rows: (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE deleted_at IS NOT NULL AND permanently_deleted_at IS NOT NULL), \
                count(*) FROM tasks WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("task rows");
    assert_eq!(task_rows, (2, 2));
    let memberships: i64 =
        sqlx::query_scalar("SELECT count(*) FROM project_memberships WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("memberships");
    assert_eq!(memberships, 0);
    let token_links: i64 =
        sqlx::query_scalar("SELECT count(*) FROM agent_token_projects WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("token links");
    assert_eq!(token_links, 0);
    let quota_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM project_artifact_quotas WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("quotas");
    assert_eq!(quota_rows, 0);
    let edges: i64 =
        sqlx::query_scalar("SELECT count(*) FROM task_dependencies WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("edges");
    assert_eq!(edges, 0);
    let artifacts_deleted: (Option<OffsetDateTime>, Option<OffsetDateTime>) =
        sqlx::query_as("SELECT deleted_at, purged_at FROM artifacts WHERE id = $1")
            .bind(artifact_a)
            .fetch_one(&app.pool)
            .await
            .expect("artifact");
    assert!(artifacts_deleted.0.is_some());
    // Project isolation: replacement project data stays active/untouched.
    let replacement_artifact: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT deleted_at FROM artifacts WHERE id = $1")
            .bind(artifact_b)
            .fetch_one(&app.pool)
            .await
            .expect("replacement artifact");
    assert!(replacement_artifact.is_none());
    let replacement_task: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT deleted_at FROM tasks WHERE id = $1")
            .bind(task_other)
            .fetch_one(&app.pool)
            .await
            .expect("replacement task");
    assert!(replacement_task.is_none());
    let other_project_get = p7_03_support::send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{replacement}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        other_project_get.status,
        StatusCode::OK,
        "{}",
        other_project_get.text
    );
    let deleted_project_get = p7_03_support::send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    deleted_project_get.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Receipt + audit + event evidence persisted.
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'project.permanently_deleted' \
           AND target_id = $1 AND project_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("audit");
    assert_eq!(audit_count, 1);
    let event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'project.permanently_deleted' AND project_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("event");
    assert_eq!(event_count, 1);
    let receipt_replacement: Option<Uuid> =
        sqlx::query_scalar("SELECT replacement_project_id FROM delete_receipts WHERE id = $1")
            .bind(Uuid::parse_str(&receipt_id).expect("receipt uuid"))
            .fetch_one(&app.pool)
            .await
            .expect("receipt");
    assert_eq!(receipt_replacement, Some(replacement));

    // Idempotent replay works for the receipt actor even after memberships were cleaned.
    let replay = post_json(
        &app,
        &format!("/api/v1/projects/{project}/permanent-delete"),
        manager_session.mutation_headers(),
        json!({ "confirmation": "P908 Primary Project" }),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["already_deleted"], true);
    assert_eq!(replay.body["receipt_id"], receipt_id);
    assert_eq!(replay.body["cleanup_job"]["id"], job_id);
    let replay_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'project.permanently_deleted' \
           AND target_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("audit replay");
    assert_eq!(replay_audit, 1);
    // Outsider still gets 404 on replay.
    let replay_outsider = post_json(
        &app,
        &format!("/api/v1/projects/{project}/permanent-delete"),
        outsider_session.mutation_headers(),
        json!({ "confirmation": "P908 Primary Project" }),
    )
    .await;
    replay_outsider.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Sole active project with no other project refuses with last_active_project.
    let sole = seed_project(&app.pool, "p908-sole", "P908 Sole Project", manager).await;
    add_membership(&app.pool, sole, manager, "manager", manager).await;
    // Hide other active projects for the guard by archiving replacement/outsider_project; the
    // target is the only active project and no replacement project exists at all only if none
    // other exists, so use a dedicated fresh database-style check with archived replacements.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = $2 WHERE id = $1")
        .bind(replacement)
        .bind(now())
        .execute(&app.pool)
        .await
        .expect("archive replacement again");
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = $2 WHERE id = $1")
        .bind(outsider_project)
        .bind(now())
        .execute(&app.pool)
        .await
        .expect("archive outsider again");
    let sole_refused = post_json(
        &app,
        &format!("/api/v1/projects/{sole}/permanent-delete"),
        manager_session.mutation_headers(),
        json!({ "confirmation": "P908 Sole Project" }),
    )
    .await;
    sole_refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        sole_refused.body["error"]["details"]["reason"],
        "replacement_required"
    );
    // Archived sole target is not the last active project and can be deleted without replacement.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = $2 WHERE id = $1")
        .bind(sole)
        .bind(now())
        .execute(&app.pool)
        .await
        .expect("archive sole");
    let archived_sole = post_json(
        &app,
        &format!("/api/v1/projects/{sole}/permanent-delete"),
        manager_session.mutation_headers(),
        json!({ "confirmation": "P908 Sole Project" }),
    )
    .await;
    assert_eq!(
        archived_sole.status,
        StatusCode::OK,
        "{}",
        archived_sole.text
    );
    assert_eq!(archived_sole.body["already_deleted"], false);

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_delete_cleanup_claim_and_result_contract_is_leased_idempotent_and_audited() {
    let Some(db) = migrated_test_db_or_skip(
        "worker_delete_cleanup_claim_and_result_contract_is_leased_idempotent_and_audited",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let (project, manager) = project_with_manager(
        &app,
        "p908-worker",
        "P908 Worker Project",
        "p908-worker-manager@example.test",
    )
    .await;
    let session = login(&app, "p908-worker-manager@example.test").await;
    let task = seed_task(
        &app.pool,
        project,
        "Worker cleanup task",
        "done",
        0,
        0,
        5,
        5,
    )
    .await;
    let run = seed_run(&app.pool, task, None, "succeeded", None, None).await;
    sqlx::query("UPDATE runs SET branch_name = $2 WHERE id = $1")
        .bind(run)
        .bind(format!("atrium/task-{task}"))
        .execute(&app.pool)
        .await
        .expect("branch");
    let deleted = post_json(
        &app,
        &format!("/api/v1/tasks/{task}/permanent-delete"),
        session.mutation_headers(),
        json!({ "confirmation": "Worker cleanup task" }),
    )
    .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    let job_id = deleted.body["cleanup_job"]["id"]
        .as_str()
        .expect("job id")
        .to_owned();

    let worker = seed_worker(&app.pool, "p908-cleanup-worker").await;
    let (token, token_id) = create_agent_token(
        &app.pool,
        manager,
        &[project],
        &["worker:execute"],
        Some(worker),
    )
    .await;
    let headers = bearer_headers(&token);

    let restrict = || async {
        sqlx::query(
            "INSERT INTO agent_token_teams(token_id,team_id)
            SELECT $1,id FROM teams WHERE project_id=$2 AND is_default",
        )
        .bind(token_id)
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    };
    let restore = || async {
        sqlx::query("DELETE FROM agent_token_teams WHERE token_id=$1")
            .bind(token_id)
            .execute(&app.pool)
            .await
            .unwrap();
    };
    restrict().await;
    let skipped = post_json(
        &app,
        "/api/v1/worker/delete-cleanup/claim",
        headers.clone(),
        json!({"worker_id":worker}),
    )
    .await;
    assert_eq!(skipped.status, StatusCode::NO_CONTENT);
    restore().await;
    let claim = post_json(
        &app,
        "/api/v1/worker/delete-cleanup/claim",
        headers.clone(),
        json!({ "worker_id": worker }),
    )
    .await;
    assert_eq!(claim.status, StatusCode::OK, "{}", claim.text);
    assert_eq!(claim.body["job"]["job_id"], job_id);
    assert_eq!(claim.body["job"]["project_id"], project.to_string());
    assert_eq!(claim.body["job"]["inventory"]["repository_untouched"], true);
    assert_eq!(
        claim.body["job"]["inventory"]["task_ids"],
        json!([task.to_string()])
    );
    let lease_id = claim.body["job"]["lease_id"]
        .as_str()
        .expect("lease id")
        .to_owned();
    let lease_token = claim.body["job"]["lease_token"]
        .as_str()
        .expect("lease token")
        .to_owned();
    let job_row =
        sqlx::query("SELECT status, attempts, worker_id FROM delete_cleanup_jobs WHERE id = $1")
            .bind(Uuid::parse_str(&job_id).expect("job uuid"))
            .fetch_one(&app.pool)
            .await
            .expect("job row");
    assert_eq!(job_row.try_get::<String, _>("status").unwrap(), "running");
    assert_eq!(job_row.try_get::<i32, _>("attempts").unwrap(), 1);
    assert_eq!(
        job_row.try_get::<Option<Uuid>, _>("worker_id").unwrap(),
        Some(worker)
    );

    let no_more = post_json(
        &app,
        "/api/v1/worker/delete-cleanup/claim",
        headers.clone(),
        json!({ "worker_id": worker }),
    )
    .await;
    assert_eq!(no_more.status, StatusCode::NO_CONTENT, "{}", no_more.text);

    let wrong_lease = post_json(
        &app,
        &format!("/api/v1/worker/delete-cleanup/{job_id}/result"),
        headers.clone(),
        json!({
            "worker_id": worker,
            "lease_id": lease_id,
            "lease_token": "wrong-token",
            "status": "succeeded",
            "removed_task_ids": [task],
            "removed_branches": [format!("atrium/task-{task}")]
        }),
    )
    .await;
    wrong_lease.assert_error(StatusCode::CONFLICT, "lease_lost");

    restrict().await;
    let result_url = format!("/api/v1/worker/delete-cleanup/{job_id}/result");
    let result_body = json!({
        "worker_id": worker,
        "lease_id": lease_id,
        "lease_token": lease_token,
        "status": "succeeded",
        "removed_task_ids": [task],
        "removed_branches": [format!("atrium/task-{task}")]
    });
    let submit = |body| post_json(&app, &result_url, headers.clone(), body);
    let denied = submit(result_body.clone()).await;
    assert_eq!(denied.status, StatusCode::NOT_FOUND);
    restore().await;
    let result = post_json(
        &app,
        &format!("/api/v1/worker/delete-cleanup/{job_id}/result"),
        headers.clone(),
        json!({
            "worker_id": worker,
            "lease_id": lease_id,
            "lease_token": lease_token,
            "status": "succeeded",
            "removed_task_ids": [task],
            "removed_branches": [format!("atrium/task-{task}")],
            "preserved": []
        }),
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    assert_eq!(result.body["status"], "succeeded");
    assert_eq!(result.body["replayed"], false);
    assert_eq!(result.body["job"]["status"], "succeeded");
    let job_row = sqlx::query(
        "SELECT status, finished_at, result, last_error_code FROM delete_cleanup_jobs WHERE id = $1",
    )
    .bind(Uuid::parse_str(&job_id).expect("job uuid"))
    .fetch_one(&app.pool)
    .await
    .expect("job row");
    assert_eq!(job_row.try_get::<String, _>("status").unwrap(), "succeeded");
    assert!(
        job_row
            .try_get::<Option<OffsetDateTime>, _>("finished_at")
            .unwrap()
            .is_some()
    );
    let result_json: serde_json::Value = job_row.try_get("result").unwrap();
    assert_eq!(result_json["status"], "succeeded");
    let cleanup_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'delete.cleanup_succeeded' \
           AND target_id = $1 AND project_id = $2",
    )
    .bind(task)
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("cleanup audit");
    assert_eq!(cleanup_audit, 1);

    let mut invalid = result_body.clone();
    invalid["lease_token"] = json!("wrong-token");
    let invalid_replay = submit(invalid).await;
    invalid_replay.assert_error(StatusCode::CONFLICT, "lease_lost");
    let mut changed = result_body.clone();
    changed["removed_branches"] = json!([]);
    submit(changed)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    let replay = submit(result_body.clone()).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["job"]["status"], "succeeded");

    sqlx::query("DELETE FROM agent_token_projects WHERE token_id=$1")
        .bind(token_id)
        .execute(&app.pool)
        .await
        .unwrap();
    let removed = submit(result_body).await;
    assert_eq!(removed.status, StatusCode::NOT_FOUND);
    assert!(!removed.text.contains(&task.to_string()));
    let persisted: (Value, i64) = sqlx::query_as(
        "SELECT result, (SELECT count(*) FROM audit_events WHERE action='delete.cleanup_succeeded'
                         AND target_id=$2) FROM delete_cleanup_jobs WHERE id=$1",
    )
    .bind(Uuid::parse_str(&job_id).unwrap())
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(persisted, (result_json, 1));

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn permanent_delete_migration_reapplies_idempotently_and_preserves_soft_delete_contract() {
    let Some(db) = migrated_test_db_or_skip(
        "permanent_delete_migration_reapplies_idempotently_and_preserves_soft_delete_contract",
    )
    .await
    else {
        return;
    };
    sqlx::raw_sql(include_str!(
        "../migrations/0031_permanent_delete_lifecycle.sql"
    ))
    .execute(db.pool())
    .await
    .expect("reapply 0031_permanent_delete_lifecycle.sql");
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_name::text, column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND column_name = 'permanently_deleted_at' \
           AND table_name IN ('projects', 'tasks') ORDER BY table_name",
    )
    .fetch_all(db.pool())
    .await
    .expect("permanent delete columns");
    assert_eq!(
        columns,
        vec![
            ("projects".to_owned(), "permanently_deleted_at".to_owned()),
            ("tasks".to_owned(), "permanently_deleted_at".to_owned()),
        ]
    );
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables \
         WHERE table_schema = 'public' AND table_name IN ('delete_receipts', 'delete_cleanup_jobs') \
         ORDER BY table_name",
    )
    .fetch_all(db.pool())
    .await
    .expect("permanent delete tables");
    assert_eq!(
        tables,
        vec![
            "delete_cleanup_jobs".to_owned(),
            "delete_receipts".to_owned()
        ]
    );
    db.cleanup().await.expect("cleanup");
}
