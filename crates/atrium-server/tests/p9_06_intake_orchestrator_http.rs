//! P9 follow-up tests: unified Talk-to-Aria intake (attachments + queueing + worker download)
//! and transactional orchestrator goal-plan completion (child task creation/queueing).

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::orchestrator::{
    OrchestratorDisposition, OrchestratorPlanPayload, OrchestratorTaskDraft,
};
use atrium_contracts::worker::{RunTaskResult, WORKER_PROTOCOL_VERSION};
use atrium_core::{TaskKind, TaskStatus};
use atrium_server::queue::{
    ClaimContext, CommandCompletionStatus, CommandKind, CompleteCommandRequest, CreateTaskInput,
    QueueActor, QueueService, QueueTaskRequest, TaskTransitionInput, lock_task_in_tx,
    transition_task_in_tx,
};
use axum::http::{Method, StatusCode};
use base64::Engine;
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, login, seed_account, seed_project,
    seed_worker, send, send_json,
};
use support::db::migrated_test_db_or_skip;

fn dt(value: &str) -> OffsetDateTime {
    let ts = atrium_contracts::time::Timestamp::parse(value).expect("parse timestamp");
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
        .expect("convert timestamp")
}

async fn seed_roles(pool: &PgPool, project: Uuid) {
    // Exercise the same shared roles and default team a new project receives.
    let active: Vec<String> = sqlx::query_scalar(
        "SELECT r.key FROM roles r JOIN agent_instances a ON a.role_id=r.id AND a.project_id=r.project_id
         WHERE r.project_id=$1 AND r.team_id IS NULL AND r.status='active' AND a.status='active'
         ORDER BY r.key",
    )
    .bind(project)
    .fetch_all(pool)
    .await
    .expect("load default roster");
    assert_eq!(
        active,
        ["designer", "orchestrator", "programmer", "qa", "reviewer"]
    );
    sqlx::query("UPDATE projects SET verify_command = 'cargo test' WHERE id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("set verify command");
}

#[tokio::test]
async fn membership_approval_holds_intake_until_designated_user_queues_it() {
    let Some(db) = migrated_test_db_or_skip("intake_approval").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-12-16T12:00:00.000Z"));
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "author@example.test", "member").await;
    let other = seed_account(&app.pool, "other@example.test", "member").await;
    let project = seed_project(&app.pool, "approval", "Approval", owner).await;
    let normal = seed_project(&app.pool, "normal", "Normal", owner).await;
    add_membership(&app.pool, normal, member, "member", owner).await;
    add_membership(&app.pool, project, other, "member", owner).await;
    let admin = login(&app, "owner@example.test").await;
    let added = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/memberships"),
        admin.mutation_headers(),
        Some(&json!({"account_id":member,"role":"member","require_task_approval":true})),
    )
    .await;
    assert_eq!(added.status, StatusCode::OK, "{}", added.text);
    let author = login(&app, "author@example.test").await;
    let colleague = login(&app, "other@example.test").await;
    for (id, status) in [(normal, "ready"), (project, "backlog")] {
        let response = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{id}/intake"),
            author.mutation_headers(),
            Some(&json!({"message":"Review this request"})),
        )
        .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.text);
        assert_eq!(response.body["task"]["status"], status);
    }
    let task: Uuid = sqlx::query_scalar(
        "SELECT id FROM tasks WHERE project_id=$1 AND status='backlog' AND created_by=$2",
    )
    .bind(project)
    .bind(member)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let read = async |path: String| {
        let response = send_json(&app, Method::GET, &path, admin.read_headers(), None).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    };
    let detail = format!("/api/v1/tasks/{task}");
    let board = format!("/api/v1/projects/{project}/board?expanded={task}");
    let list = format!("/api/v1/projects/{project}/tasks");
    let check_submission = |view: &Value, id: Uuid| {
        assert_eq!(view["id"], id.to_string());
        assert_eq!(view["created_by_name"], "User author@example.test");
        assert_eq!(view["pending_approver_id"], owner.to_string());
    };
    check_submission(&read(detail.clone()).await, task);
    check_submission(&read(list).await["items"][0], task);
    check_submission(&read(board.clone()).await["items"][0], task);
    let waiting = read(format!("{board}&tab=backlog")).await;
    check_submission(&waiting["items"][0], task);
    assert_eq!(waiting["counts"]["backlog"], 1);
    assert_eq!(waiting["counts"]["queued"], 0);
    assert_eq!(
        read(format!("{board}&tab=queued")).await["items"],
        json!([])
    );
    let path = format!("/api/v1/tasks/{task}/queue");
    for user in [&author, &colleague] {
        let denied = send_json(
            &app,
            Method::POST,
            &path,
            user.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(denied.status, StatusCode::FORBIDDEN, "{}", denied.text);
    }
    let count = || {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM worker_commands WHERE task_id=$1")
            .bind(task)
            .fetch_one(&app.pool)
    };
    assert_eq!(count().await.unwrap(), 0);
    let ok = send_json(
        &app,
        Method::POST,
        &path,
        admin.mutation_headers(),
        Some(&json!({"expected_revision":1})),
    )
    .await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
    assert_eq!(ok.body["task"]["status"], "ready");
    assert_eq!(count().await.unwrap(), 1);
    let approved = read(detail).await;
    assert_eq!(approved["created_by_name"], "User author@example.test");
    assert!(approved.get("pending_approver_id").is_none());
    let admitted = read(format!("{board}&tab=queued")).await;
    assert_eq!(admitted["items"][0]["id"], task.to_string());
    assert_eq!(admitted["counts"]["backlog"], 0);
    assert_eq!(admitted["counts"]["queued"], 1);
    let child = Uuid::now_v7();
    let system = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, parent_id, title, created_by, pending_approver_id) \
         VALUES ($1,$2,$3,'Submission',$4,$5), ($6,$2,$3,'System',NULL,NULL)",
    )
    .bind(child)
    .bind(project)
    .bind(task)
    .bind(member)
    .bind(owner)
    .bind(system)
    .execute(&app.pool)
    .await
    .unwrap();
    let expanded = read(board).await;
    let root = &expanded["items"][0];
    assert!(root.get("pending_approver_id").is_none());
    let children = read(format!("/api/v1/tasks/{task}/children")).await;
    for items in [&root["children"], &children["items"]] {
        let items = items.as_array().unwrap();
        assert_eq!(items.len(), 2);
        check_submission(&items[0], child);
        assert_eq!(items[1]["id"], system.to_string());
        assert!(items[1].get("created_by_name").is_none());
        assert!(items[1].get("pending_approver_id").is_none());
    }
    let system_task = read(format!("/api/v1/tasks/{system}")).await;
    assert!(system_task.get("created_by_name").is_none());
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn intake_creates_queued_aria_goal_with_attachment_and_worker_can_download_it() {
    let Some(db) = migrated_test_db_or_skip("p906_intake_goal_attachment").await else {
        return;
    };
    let now = dt("2026-12-16T12:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p906-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p906-intake", "Intake Project", owner).await;
    add_membership(&app.pool, project, owner, "manager", owner).await;
    seed_roles(&app.pool, project).await;
    let session = login(&app, "p906-owner@example.test").await;

    let encoded = base64::engine::general_purpose::STANDARD.encode(b"hello attachment");
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/intake"),
        session.mutation_headers(),
        Some(&json!({
            "message": "Build invoice export\nInclude PDF totals and tax lines.",
            "attachments": [
                { "filename": "receipt note.txt", "data_base64": encoded },
                { "filename": "../unsafe-notes.txt", "data_base64": "dW5zYWZl" }
            ]
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::CREATED, "{}", response.text);
    assert_eq!(response.body["task"]["title"], "Build invoice export");
    assert_eq!(response.body["task"]["role_key"], "orchestrator");
    assert_eq!(response.body["task"]["kind"], "implementation");
    assert_eq!(response.body["task"]["status"], "ready");
    assert_eq!(response.body["task"]["priority"], 0);
    assert!(
        response.body["task"]["acceptance_criteria"]
            .as_str()
            .is_some_and(|text| text.contains("Aria"))
    );
    assert_eq!(
        response.body["artifacts"]
            .as_array()
            .expect("artifacts")
            .len(),
        2
    );
    assert_eq!(
        response.body["artifacts"][0]["filename"],
        "receipt note.txt"
    );
    assert_eq!(response.body["artifacts"][0]["kind"], "intake_attachment");
    assert_eq!(
        response.body["artifacts"][1]["filename"],
        "unsafe-notes.txt"
    );
    let task_id =
        Uuid::parse_str(response.body["task"]["id"].as_str().expect("task id")).expect("uuid");
    let artifact_id = response.body["artifacts"][0]["id"]
        .as_str()
        .expect("artifact id")
        .to_owned();
    assert_eq!(
        response.body["task"]["description"],
        "Build invoice export\nInclude PDF totals and tax lines."
    );

    let status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(&app.pool)
        .await
        .expect("task status");
    assert_eq!(status, "ready");
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' AND status = 'queued'",
    )
    .bind(task_id)
    .fetch_one(&app.pool)
    .await
    .expect("queued count");
    assert_eq!(queued, 1);
    let artifact_task: Option<Uuid> =
        sqlx::query_scalar("SELECT task_id FROM artifacts WHERE id = $1")
            .bind(Uuid::parse_str(&artifact_id).expect("artifact uuid"))
            .fetch_one(&app.pool)
            .await
            .expect("artifact task");
    assert_eq!(artifact_task, Some(task_id));

    // Worker token can download the intake attachment through the worker route.
    let (worker_token, token_id) = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &["worker:execute", "worker:register"],
        None,
    )
    .await;
    let downloaded = send(
        &app,
        Method::GET,
        &format!("/api/v1/worker/artifacts/{artifact_id}"),
        bearer_headers(&worker_token),
        None,
    )
    .await;
    assert_eq!(downloaded.status, StatusCode::OK, "{}", downloaded.text);
    assert_eq!(downloaded.text, "hello attachment");

    let other = Uuid::now_v7();
    sqlx::query("INSERT INTO teams (id,project_id,name,slug) VALUES($1,$2,'Remote','remote')")
        .bind(other)
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO agent_token_teams(token_id,team_id,created_at) VALUES($1,$2,now())")
        .bind(token_id)
        .bind(other)
        .execute(&app.pool)
        .await
        .unwrap();
    let download = || async {
        send(
            &app,
            Method::GET,
            &format!("/api/v1/worker/artifacts/{artifact_id}"),
            bearer_headers(&worker_token),
            None,
        )
        .await
    };
    let denied = download().await;
    assert_eq!(denied.status, StatusCode::NOT_FOUND);
    assert!(!denied.text.contains("hello attachment"));
    sqlx::query("UPDATE tasks SET team_id=$2 WHERE id=$1")
        .bind(task_id)
        .bind(other)
        .execute(&app.pool)
        .await
        .unwrap();
    let permitted = download().await;
    assert_eq!(permitted.status, StatusCode::OK);
    assert_eq!(permitted.text, "hello attachment");

    // Direct specialist intake is queued without creating an orchestrator goal.
    let direct = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/intake"),
        session.mutation_headers(),
        Some(&json!({
            "message": "Write the release notes",
            "role_key": "programmer",
            "kind": "implementation",
            "priority": 5,
            "acceptance_criteria": "Notes list every merged PR."
        })),
    )
    .await;
    assert_eq!(direct.status, StatusCode::CREATED, "{}", direct.text);
    assert_eq!(direct.body["task"]["role_key"], "programmer");
    assert_eq!(direct.body["task"]["priority"], 5);
    assert_eq!(direct.body["task"]["status"], "ready");
    assert_eq!(
        direct.body["task"]["acceptance_criteria"],
        "Notes list every merged PR."
    );

    // Oversized/invalid intake payloads are rejected cleanly.
    let too_many = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/intake"),
        session.mutation_headers(),
        Some(&json!({
            "message": "Too many",
            "attachments": (0..6).map(|i| json!({ "filename": format!("f{i}.txt"), "data_base64": "aGk=" })).collect::<Vec<_>>()
        })),
    )
    .await;
    assert_eq!(
        too_many.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        too_many.text
    );
}

#[tokio::test]
async fn orchestrator_plan_creates_and_queues_child_tasks_transactionally() {
    let Some(db) = migrated_test_db_or_skip("p906_orchestrator_plan").await else {
        return;
    };
    let now = dt("2026-12-16T12:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p906-orch@example.test", "owner").await;
    let project = seed_project(&app.pool, "p906-orch", "Orchestrator Project", owner).await;
    add_membership(&app.pool, project, owner, "manager", owner).await;
    seed_roles(&app.pool, project).await;
    let worker = seed_worker(&app.pool, "p906-orchestrator-worker").await;
    let service = QueueService::new(app.pool.clone());

    let goal = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: "Build invoice export".to_owned(),
            description: Some("Export invoices with totals and tax lines.".to_owned()),
            kind: TaskKind::Implementation,
            priority: 1,
            role_key: Some("orchestrator".to_owned()),
            acceptance_criteria: Some("Invoices export as PDF with totals.".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create goal");
    let queued = service
        .queue_task(&QueueTaskRequest {
            task_id: goal.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("queue goal");
    assert_eq!(queued.command.kind, CommandKind::RunTask);

    let claimed = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: dt("2026-12-16T12:00:05.000Z"),
        })
        .await
        .expect("claim")
        .expect("claimed command");
    let run_id = claimed.run.as_ref().expect("run").id;
    let plan = OrchestratorPlanPayload {
        schema_version: 1,
        disposition: OrchestratorDisposition::Work,
        summary: "Split into backend PDF work and UI review.".to_owned(),
        evidence: String::new(),
        tasks: vec![
            OrchestratorTaskDraft {
                role: "programmer".to_owned(),
                title: "Implement PDF invoice export".to_owned(),
                description: "Add PDF export with totals and tax lines.".to_owned(),
                acceptance_criteria: "Tests cover totals and tax lines.".to_owned(),
                priority: 4,
                max_attempts: 5,
                depends_on: Vec::new(),
            },
            OrchestratorTaskDraft {
                role: "designer".to_owned(),
                title: "Review invoice export layout".to_owned(),
                description: "Polish the invoice PDF layout.".to_owned(),
                acceptance_criteria: "Layout matches the invoice design.".to_owned(),
                priority: 3,
                max_attempts: 3,
                depends_on: Vec::new(),
            },
        ],
    };
    let result = RunTaskResult {
        branch_name: None,
        base_branch: None,
        base_commit: None,
        head_commit: None,
        commits: Vec::new(),
        changed_files: Vec::new(),
        diff_stat: None,
        diff_summary: None,
        verify: None,
        agent: None,
        reviewer: None,
        failure: None,
        dirty_tree: false,
        summary: Some(plan.summary.clone()),
        audit_report: None,
        orchestrator_plan: Some(plan),
        artifacts: Vec::new(),
    };
    let completion_time = dt("2026-12-16T12:00:20.000Z");
    let outcome = service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: worker,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: Some(claimed.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::to_value(&result).expect("result json")),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: claimed.command.started_at.or(Some(now)),
                finished_at: Some(completion_time),
                now: completion_time,
            },
            app.state.worker_completion_hook(),
        )
        .await
        .expect("complete orchestrator run");
    assert!(!outcome.replayed);

    let goal_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(goal.id)
        .fetch_one(&app.pool)
        .await
        .expect("goal status");
    assert_eq!(goal_status, "backlog");
    let run_status: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(&app.pool)
        .await
        .expect("run status");
    assert_eq!(run_status, "succeeded");

    let children = sqlx::query(
        "SELECT id, title, role_key, status, priority, max_attempts, acceptance_criteria, parent_id \
         FROM tasks WHERE parent_id = $1 AND deleted_at IS NULL ORDER BY created_at ASC, id ASC",
    )
    .bind(goal.id)
    .fetch_all(&app.pool)
    .await
    .expect("children");
    assert_eq!(children.len(), 2);
    assert_eq!(children[0].get::<String, _>("role_key"), "programmer");
    assert_eq!(
        children[0].get::<String, _>("title"),
        "Implement PDF invoice export"
    );
    assert_eq!(children[0].get::<String, _>("status"), "ready");
    assert_eq!(children[0].get::<i32, _>("priority"), 4);
    assert_eq!(children[0].get::<i32, _>("max_attempts"), 5);
    assert_eq!(
        children[0]
            .get::<Option<String>, _>("acceptance_criteria")
            .as_deref(),
        Some("Tests cover totals and tax lines.")
    );
    assert_eq!(children[1].get::<String, _>("role_key"), "designer");
    assert_eq!(children[1].get::<String, _>("status"), "ready");
    assert_eq!(
        children[0].get::<Option<Uuid>, _>("parent_id"),
        Some(goal.id)
    );

    // Both children are automatically queued for workers.
    let child_ids: Vec<Uuid> = children.iter().map(|row| row.get("id")).collect();
    for child_id in &child_ids {
        let queued_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' AND status = 'queued'",
        )
        .bind(child_id)
        .fetch_one(&app.pool)
        .await
        .expect("child queue count");
        assert_eq!(queued_count, 1);
    }
    let event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'task.orchestrator_planned' AND task_id = $1",
    )
    .bind(goal.id)
    .fetch_one(&app.pool)
    .await
    .expect("orchestrator event");
    assert_eq!(event_count, 1);

    // A non-work disposition closes the goal without creating child tasks.
    // Cancel the first goal's queued child commands so the next claim targets this goal.
    for child_id in &child_ids {
        sqlx::query("UPDATE worker_commands SET status = 'cancelled' WHERE task_id = $1 AND status = 'queued'")
            .bind(child_id)
            .execute(&app.pool)
            .await
            .expect("cancel child queue entries");
    }
    let done_goal = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: "Already done".to_owned(),
            description: Some("Check existing invoice export.".to_owned()),
            kind: TaskKind::Implementation,
            priority: 0,
            role_key: Some("orchestrator".to_owned()),
            acceptance_criteria: Some("Verified already implemented.".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create done goal");
    service
        .queue_task(&QueueTaskRequest {
            task_id: done_goal.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("queue done goal");
    let claim2 = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: dt("2026-12-16T12:01:00.000Z"),
        })
        .await
        .expect("claim")
        .expect("claimed");
    let plan2 = OrchestratorPlanPayload {
        schema_version: 1,
        disposition: OrchestratorDisposition::AlreadyDone,
        summary: "Export already exists.".to_owned(),
        evidence: "src/export.rs and tests/export_test.rs".to_owned(),
        tasks: Vec::new(),
    };
    let result2 = RunTaskResult {
        orchestrator_plan: Some(plan2),
        summary: Some("Export already exists.".to_owned()),
        ..result
    };
    let t2 = dt("2026-12-16T12:01:10.000Z");
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claim2.command.id,
                worker_id: worker,
                lease_id: claim2.lease_id,
                lease_token: claim2.lease_token.clone(),
                idempotency_key: Some(claim2.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::to_value(&result2).expect("result json")),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: claim2.command.started_at.or(Some(t2)),
                finished_at: Some(t2),
                now: t2,
            },
            app.state.worker_completion_hook(),
        )
        .await
        .expect("complete non-work");
    let done_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(done_goal.id)
        .fetch_one(&app.pool)
        .await
        .expect("done goal status");
    assert_eq!(done_status, "done");
    let child_count: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks WHERE parent_id = $1")
        .bind(done_goal.id)
        .fetch_one(&app.pool)
        .await
        .expect("child count");
    assert_eq!(child_count, 0);
    let _ = WORKER_PROTOCOL_VERSION;
}

#[tokio::test]
async fn orchestrator_plan_with_dependencies_creates_edges_and_gates_claims() {
    let Some(db) = migrated_test_db_or_skip("p906_orchestrator_plan_dependencies").await else {
        return;
    };
    let now = dt("2026-12-16T13:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p906-deps@example.test", "owner").await;
    let project = seed_project(&app.pool, "p906-deps", "Orchestrator Dependencies", owner).await;
    add_membership(&app.pool, project, owner, "manager", owner).await;
    seed_roles(&app.pool, project).await;
    let worker = seed_worker(&app.pool, "p906-deps-worker").await;
    let service = QueueService::new(app.pool.clone());

    let goal = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: "Build invoice export with dependencies".to_owned(),
            description: Some("Export invoices and review their layout.".to_owned()),
            kind: TaskKind::Implementation,
            priority: 1,
            role_key: Some("orchestrator".to_owned()),
            acceptance_criteria: Some("Export and layout are verified.".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create goal");
    service
        .queue_task(&QueueTaskRequest {
            task_id: goal.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("queue goal");
    let claimed = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: dt("2026-12-16T13:00:05.000Z"),
        })
        .await
        .expect("claim")
        .expect("claimed goal command");
    let plan = OrchestratorPlanPayload {
        schema_version: 1,
        disposition: OrchestratorDisposition::Work,
        summary: "Implement export first, then review layout.".to_owned(),
        evidence: String::new(),
        tasks: vec![
            OrchestratorTaskDraft {
                role: "programmer".to_owned(),
                title: "Implement PDF export".to_owned(),
                description: "Add PDF export with totals.".to_owned(),
                acceptance_criteria: "Tests cover PDF totals.".to_owned(),
                priority: 1,
                max_attempts: 5,
                depends_on: Vec::new(),
            },
            OrchestratorTaskDraft {
                role: "designer".to_owned(),
                title: "Review PDF layout".to_owned(),
                description: "Polish the PDF layout.".to_owned(),
                acceptance_criteria: "Layout matches the design.".to_owned(),
                priority: 10,
                max_attempts: 3,
                depends_on: vec![0],
            },
        ],
    };
    let result = RunTaskResult {
        branch_name: None,
        base_branch: None,
        base_commit: None,
        head_commit: None,
        commits: Vec::new(),
        changed_files: Vec::new(),
        diff_stat: None,
        diff_summary: None,
        verify: None,
        agent: None,
        reviewer: None,
        failure: None,
        dirty_tree: false,
        summary: Some(plan.summary.clone()),
        audit_report: None,
        orchestrator_plan: Some(plan),
        artifacts: Vec::new(),
    };
    let completion_time = dt("2026-12-16T13:00:20.000Z");
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: worker,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: Some(claimed.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::to_value(&result).expect("result json")),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: claimed.command.started_at.or(Some(now)),
                finished_at: Some(completion_time),
                now: completion_time,
            },
            app.state.worker_completion_hook(),
        )
        .await
        .expect("complete orchestrator run");

    let implement_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM tasks WHERE parent_id = $1 AND title = 'Implement PDF export'",
    )
    .bind(goal.id)
    .fetch_one(&app.pool)
    .await
    .expect("implement child");
    let review_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM tasks WHERE parent_id = $1 AND title = 'Review PDF layout'",
    )
    .bind(goal.id)
    .fetch_one(&app.pool)
    .await
    .expect("review child");
    let edges = sqlx::query(
        "SELECT task_id, depends_on_task_id FROM task_dependencies \
         WHERE task_id = ANY($1) OR depends_on_task_id = ANY($1)",
    )
    .bind(vec![implement_id, review_id])
    .fetch_all(&app.pool)
    .await
    .expect("dependency edges");
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].get::<Uuid, _>("task_id"), review_id);
    assert_eq!(edges[0].get::<Uuid, _>("depends_on_task_id"), implement_id);

    // Both children are Ready and queued, but only the prerequisite can be claimed even though
    // the dependent has a higher priority.
    let first = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: dt("2026-12-16T13:00:25.000Z"),
        })
        .await
        .expect("claim child")
        .expect("first child claimable");
    assert_eq!(first.command.task_id, Some(implement_id));
    let blocked = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: dt("2026-12-16T13:00:26.000Z"),
        })
        .await
        .expect("claim dependent child");
    assert!(
        blocked.is_none(),
        "dependent orchestrator child was claimed before its prerequisite finished"
    );

    // Finish the prerequisite, then the dependent becomes claimable.
    let mut tx = app.pool.begin().await.expect("tx");
    let running = lock_task_in_tx(&mut tx, implement_id)
        .await
        .expect("lock prerequisite")
        .expect("prerequisite exists");
    let review = transition_task_in_tx(
        &mut tx,
        &TaskTransitionInput {
            task_id: implement_id,
            expected_status: Some(TaskStatus::Running),
            expected_revision: Some(running.revision),
            to: TaskStatus::Review,
            reason: Some("completed".to_owned()),
            attempt_budget: None,
            actor: QueueActor::Worker(worker),
            now: dt("2026-12-16T13:00:30.000Z"),
        },
    )
    .await
    .expect("prerequisite to review");
    transition_task_in_tx(
        &mut tx,
        &TaskTransitionInput {
            task_id: implement_id,
            expected_status: Some(TaskStatus::Review),
            expected_revision: Some(review.revision),
            to: TaskStatus::Done,
            reason: Some("approved".to_owned()),
            attempt_budget: None,
            actor: QueueActor::System,
            now: dt("2026-12-16T13:00:31.000Z"),
        },
    )
    .await
    .expect("prerequisite to done");
    tx.commit().await.expect("commit done");
    let second = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: dt("2026-12-16T13:00:32.000Z"),
        })
        .await
        .expect("claim after prerequisite done")
        .expect("dependent child claimable after prerequisite done");
    assert_eq!(second.command.task_id, Some(review_id));

    let dependency_edge_event: Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE type = 'task.orchestrator_planned' AND task_id = $1",
    )
    .bind(goal.id)
    .fetch_one(&app.pool)
    .await
    .expect("orchestrator event");
    assert_eq!(dependency_edge_event["dependency_edge_count"], 1);

    drop(service);
    drop(app);
    db.cleanup().await.expect("cleanup");
}
