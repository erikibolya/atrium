//! P9 follow-up tests: unified Talk-to-Aria intake (attachments + queueing + worker download)
//! and transactional orchestrator goal-plan completion (child task creation/queueing).

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "support/goal_merge.rs"]
mod goal_merge;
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
    QueueActor, QueueService, QueueTaskRequest,
};
use axum::http::{Method, StatusCode};
use base64::Engine;
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, login, seed_account, seed_project,
    seed_worker_at, send, send_json,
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
async fn queue_rechecks_membership_after_the_project_lock() {
    let Some(db) = migrated_test_db_or_skip("intake_queue_access").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-12-16T12:00:00.000Z"));
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let manager = seed_account(&app.pool, "admin@example.test", "member").await;
    let project = seed_project(&app.pool, "withdrawn", "Withdrawn", owner).await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    let user = login(&app, "admin@example.test").await;
    let task = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, created_by)
                 VALUES ($1,$2,'Waiting for approval',$3)",
    )
    .bind(task)
    .bind(project)
    .bind(owner)
    .execute(&app.pool)
    .await
    .unwrap();
    let mut edit = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM projects WHERE id=$1 FOR UPDATE")
        .bind(project)
        .fetch_one(edit.as_mut())
        .await
        .unwrap();
    sqlx::query("DELETE FROM project_memberships WHERE project_id=$1 AND account_id=$2")
        .bind(project)
        .bind(manager)
        .execute(edit.as_mut())
        .await
        .unwrap();
    let path = format!("/api/v1/tasks/{task}/queue");
    let body = json!({"expected_revision":1});
    let (response, ()) = tokio::join!(
        send_json(
            &app,
            Method::POST,
            &path,
            user.mutation_headers(),
            Some(&body)
        ),
        async {
            support::db::wait_for_lock_wait(
                &app.pool,
                "FROM projects",
                Some(false),
                "queue membership",
            )
            .await;
            edit.commit().await.unwrap();
        }
    );
    assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", response.text);
    let held: bool = sqlx::query_scalar(
        "SELECT status='backlog' AND revision=1 AND attempts_used=0
         AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1)
         AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=$1)
         FROM tasks WHERE id=$1",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(held);
    db.cleanup().await.unwrap();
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
    let app = TestApp::new_with_providers(
        &db,
        now,
        atrium_server::environments::EnvironmentProviderRegistry::with_fake(),
    );
    let owner = seed_account(&app.pool, "p906-orch@example.test", "owner").await;
    let project = seed_project(&app.pool, "p906-orch", "Orchestrator Project", owner).await;
    add_membership(&app.pool, project, owner, "manager", owner).await;
    seed_roles(&app.pool, project).await;
    let mut tx = app.pool.begin().await.unwrap();
    atrium_server::knowledge::seed_default_guidelines_in_tx(&mut tx, project, now)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let worker = seed_worker_at(&app.pool, "p906-orchestrator-worker", now, &["run_task"]).await;
    let service = QueueService::new(app.pool.clone());

    let goal = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: "Build invoice export".to_owned(),
            description: Some("Export invoices with totals and tax lines. U všech dalších exportů kontroluj daň. All invoice amounts must match the ledger.".to_owned()),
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
    let session = login(&app, "p906-orch@example.test").await;
    let changed = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/tasks/{}", goal.id),
        session.mutation_headers(),
        Some(&json!({"description":"A different goal while planning."})),
    )
    .await;
    assert_eq!(
        changed.status, 409,
        "running request must be immutable: {}",
        changed.text
    );
    let plan = OrchestratorPlanPayload {
        schema_version: 2,
        rules: serde_json::from_value(json!([
            {"source":"U všech dalších exportů kontroluj daň.","applies_to":"Planning and reviewing invoice exports",
             "rule":"Include a tax comparison in every export plan.","targets":["orchestrator","reviewer","qa"]},
            {"source":"All invoice amounts must match the ledger.","applies_to":"Invoice amounts",
             "rule":"Compare invoice amounts with the ledger.","targets":["project"]}
        ])).unwrap(),
        duplicate_of: None,
        checks:serde_json::from_value(json!([{"key":"export","source":"invoice","initial":"Saved invoice","expected":"PDF including tax","test":"Read PDF","owners":[0,1]}])).unwrap(),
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
        agent: Some(serde_json::from_value(json!({"session_id":"plan"})).unwrap()),
        reviewer: Some(
            serde_json::from_value(
                json!({"session_id":"independent","verdict":"approve","summary":"Covered"}),
            )
            .unwrap(),
        ),
        failure: None,
        dirty_tree: false,
        summary: Some(plan.summary.clone()),
        audit_report: None,
        orchestrator_plan: Some(plan),
        artifacts: Vec::new(),
    };
    let completion_time = dt("2026-12-16T12:00:20.000Z");
    let mut reported = serde_json::to_value(&result).expect("result json");
    reported["agent"]["stats"] = json!({"ai_usage":{
        "agent":{"input_tokens":10,"output_tokens":5,"cost_micros":15},
        "reviewer":{"input_tokens":6,"output_tokens":1,"cost_micros":7}
    }});
    let completion = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some(claimed.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(reported),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: claimed.command.started_at.or(Some(now)),
        finished_at: Some(completion_time),
        now: completion_time,
    };
    let outcome = service
        .complete_command(&completion, app.state.worker_completion_hook())
        .await
        .expect("complete orchestrator run");
    assert!(!outcome.replayed);
    let replay = service
        .complete_command(&completion, app.state.worker_completion_hook())
        .await
        .unwrap();
    assert!(replay.replayed);
    let usage: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT source,cost_micros,tokens_in+tokens_out FROM spend_ledger
         WHERE run_id=$1 AND task_id=$2 AND cost_known AND tokens_known ORDER BY source",
    )
    .bind(run_id)
    .bind(goal.id)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        usage,
        vec![
            ("reviewer_usage".into(), 7, 7),
            ("run_usage".into(), 15, 15)
        ]
    );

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
    for (id, patch) in [
        (goal.id, json!({"title":"Redefine original goal"})),
        (child_ids[0], json!({"parent_id":null})),
        (
            child_ids[0],
            json!({"acceptance_criteria":"Assume all data already exists"}),
        ),
        (child_ids[1], json!({"depends_on_task_ids":[child_ids[0]]})),
    ] {
        let changed = send_json(
            &app,
            Method::PATCH,
            &format!("/api/v1/tasks/{id}"),
            session.mutation_headers(),
            Some(&patch),
        )
        .await;
        assert_eq!(changed.status, 409, "scope: {}", changed.text);
    }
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
    check_rule_approval(&app, project, goal.id, run_id).await;

    // Both specialists and their reviewers receive the original request and joint checks.
    let (token, _) = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &["worker:claim", "worker:execute"],
        Some(worker),
    )
    .await;
    app.set_now(dt("2026-12-16T12:00:45.000Z"));
    for role in ["programmer", "designer"] {
        let (child, payload) = claim_task_payload(&app, worker, &token).await;
        assert!(child_ids.contains(&child));
        assert_eq!(payload.task.role_key.as_deref(), Some(role));
        for prompt in [&payload.agent_prompt, &payload.reviewer_template.prompt] {
            assert!(prompt.text.contains("Build invoice export"));
            assert!(prompt.text.contains("PDF including tax"));
            assert!(prompt.text.contains("Read PDF"));
            assert!(
                prompt
                    .text
                    .contains("Compare invoice amounts with the ledger.")
            );
            assert!(prompt.text.contains(&run_id.to_string()));
        }
        p7_03_support::cancel_running_task(&app, &session, child).await;
    }
    let cancelled: String =
        sqlx::query_scalar("SELECT needs_attention_reason FROM tasks WHERE id=$1")
            .bind(goal.id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(cancelled, "goal_scope_incomplete");
    // A non-work disposition requests acceptance without creating child tasks.
    let done_goal = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: "Already done".to_owned(),
            description: Some(
                "Check existing invoice export. All invoice amounts must match the ledger. U všech dalších exportů kontroluj daň."
                    .to_owned(),
            ),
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
    let first_rules = &result.orchestrator_plan.as_ref().unwrap().rules;
    let mut repeated_qa = first_rules[0].clone();
    repeated_qa.targets = vec!["qa".into()];
    let mut revised = first_rules[0].clone();
    revised.targets = vec!["reviewer".into()];
    "Compare each individual tax line.".clone_into(&mut revised.rule);
    let plan2 = OrchestratorPlanPayload {
        schema_version: 2,
        rules: vec![first_rules[1].clone(), repeated_qa, revised],
        duplicate_of: None,
        checks:serde_json::from_value(json!([
            {"key":"source","source":"invoice","initial":"Empty target","expected":"Two source lines","test":"Read real lines","owners":[],"service":{"environment":"alpha","operation":"ledger.read","import":true}},
            {"key":"export","source":"invoice","initial":"Empty folder","expected":"Readable invoice","test":"Read PDF","owners":[]}
        ])).unwrap(),
        disposition: OrchestratorDisposition::AlreadyDone,
        summary: "Export already exists.".to_owned(),
        evidence: "src/export.rs and tests/export_test.rs".to_owned(),
        tasks: Vec::new(),
    };
    let result2 = RunTaskResult {
        head_commit: Some("a".repeat(40)),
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
    assert_eq!(done_status, "blocked");
    let child_count: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks WHERE parent_id = $1")
        .bind(done_goal.id)
        .fetch_one(&app.pool)
        .await
        .expect("child count");
    assert_eq!(child_count, 0);
    let rule_count: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(DISTINCT document_id), count(*),
                count(*) FILTER (WHERE d.status='rejected' AND d.role_key='qa'),
                count(*) FILTER (WHERE d.supersedes_id IS NOT NULL AND d.status='proposed')
         FROM goal_rule_sources s JOIN knowledge_documents d ON d.id=s.document_id WHERE d.project_id=$1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        rule_count,
        (5, 7, 2, 1),
        "repeat proposals must respect the approved, rejected and human-revised documents"
    );
    check_acceptance(&app, project, owner, done_goal.id, t2).await;
    check_next_prompt(&app, project, worker, &token).await;
    check_rule_capacity(&app, project, run_id).await;
    drop(app);
    db.cleanup().await.expect("cleanup");
    let _ = WORKER_PROTOCOL_VERSION;
}

async fn check_rule_approval(app: &TestApp, project: Uuid, goal: Uuid, run: Uuid) {
    let session = login(app, "p906-orch@example.test").await;
    let base = format!("/api/v1/projects/{project}/knowledge");
    let team: Uuid = sqlx::query_scalar("SELECT team_id FROM tasks WHERE id=$1")
        .bind(goal)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let forged=send_json(app,Method::POST,&format!("{base}/proposals"),session.mutation_headers(),
        Some(&json!({"scope":"project","title":"Fake planner rule","body":"Made up","stable_key":"goal-rule-spoof"}))).await;
    assert!(
        forged.status.is_client_error() && forged.text.contains("reserved_key"),
        "{}",
        forged.text
    );
    let docs: Vec<(Uuid, String, Option<String>, String, Value)> = sqlx::query_as(
        "SELECT d.id,d.status,d.role_key,d.body,d.citations FROM knowledge_documents d
        JOIN goal_rule_sources s ON s.document_id=d.id WHERE s.run_id=$1 AND d.project_id=$2",
    )
    .bind(run)
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(docs.len(), 4);
    let before = send_json(
        app,
        Method::GET,
        &format!("{base}/active?role_key=orchestrator&team_id={team}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(before.status, 200, "{}", before.text);
    assert!(!before.text.contains("tax comparison"));
    assert!(!before.text.contains("Compare invoice amounts"));
    for (doc, status, role, body, citations) in docs {
        assert_eq!(status, "proposed");
        assert!(citations.to_string().contains(&goal.to_string()));
        assert!(citations.to_string().contains(&run.to_string()));
        if role.is_some() {
            let rewrite = send_json(
                app,
                Method::PATCH,
                &format!("{base}/{doc}"),
                session.mutation_headers(),
                Some(&json!({"body":"Silently rewrite the rule","expected_revision":1})),
            )
            .await;
            assert_eq!(rewrite.status, 409, "{}", rewrite.text);
            assert!(
                citations
                    .to_string()
                    .contains("U všech dalších exportů kontroluj daň.")
            );
            assert!(!body.contains("U všech dalších"));
        }
        let action = if role.as_deref() == Some("qa") {
            "reject"
        } else {
            "approve"
        };
        let decision = send_json(
            app,
            Method::POST,
            &format!("{base}/{doc}/{action}"),
            session.mutation_headers(),
            Some(&json!({"note":"Reviewed scope against original task"})),
        )
        .await;
        assert_eq!(decision.status, 200, "{}", decision.text);
        assert_eq!(decision.body["team_id"], team.to_string());
        if role.as_deref() == Some("reviewer") {
            for change in [
                json!({"citations":[]}),
                json!({"title":"Apply to all workflows"}),
                json!({"summary":"Use for unrelated tasks"}),
                json!({"role_key":"qa"}),
                json!({"scope":"project","role_key":null}),
                json!({"body":"a".repeat(1201)}),
            ] {
                let invalid = send_json(
                    app,
                    Method::POST,
                    &format!("{base}/{doc}/supersede"),
                    session.mutation_headers(),
                    Some(&change),
                )
                .await;
                assert_eq!(invalid.status, 409, "{}", invalid.text);
            }
            let revised = send_json(
                app,
                Method::POST,
                &format!("{base}/{doc}/supersede"),
                session.mutation_headers(),
                Some(&json!({"body":"Compare each individual tax line."})),
            )
            .await;
            assert_eq!(revised.status, 200, "{}", revised.text);
            assert_eq!(revised.body["status"], "proposed");
            assert_eq!(revised.body["citations"], citations);
            assert_eq!(revised.body["role_key"], "reviewer");
            assert_eq!(revised.body["team_id"], team.to_string());
        }
    }
    let global = send_json(
        app,
        Method::GET,
        &format!("{base}/active?role_key=orchestrator"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(global.status, 200);
    assert!(
        !global.text.contains("tax comparison") && !global.text.contains("Compare invoice amounts")
    );
    let other_team = Uuid::now_v7();
    sqlx::query("INSERT INTO teams (id,project_id,name,slug) VALUES($1,$2,'Isolated','isolated')")
        .bind(other_team)
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let isolated = send_json(
        app,
        Method::GET,
        &format!("{base}/active?role_key=reviewer&team_id={other_team}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(isolated.status, 200);
    assert!(
        !isolated.text.contains("tax comparison")
            && !isolated.text.contains("Compare invoice amounts")
    );
    for role in ["orchestrator", "reviewer", "programmer", "qa", "designer"] {
        let slice = send_json(
            app,
            Method::GET,
            &format!("{base}/active?role_key={role}&team_id={team}"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(slice.status, 200, "{}", slice.text);
        assert!(
            slice.text.contains("Compare invoice amounts"),
            "missing project rule for {role}"
        );
        assert_eq!(
            slice.text.contains("tax comparison"),
            matches!(role, "orchestrator" | "reviewer")
        );
        let entries = slice.body["documents"].as_array().unwrap();
        let shared = entries
            .iter()
            .find(|entry| entry["stable_key"] == "project-guidelines")
            .unwrap();
        assert!(shared.get("team_id").is_none());
        let rules: Vec<_> = entries
            .iter()
            .filter(|entry| {
                entry["stable_key"]
                    .as_str()
                    .is_some_and(|key| key.starts_with("goal-rule-"))
            })
            .collect();
        assert_eq!(
            rules.len(),
            1 + usize::from(matches!(role, "orchestrator" | "reviewer"))
        );
        for rule in rules {
            assert_eq!(rule["team_id"], team.to_string(), "active rule for {role}");
        }
    }
}

async fn check_rule_capacity(app: &TestApp, project: Uuid, run: Uuid) {
    let session = login(app, "p906-orch@example.test").await;
    let base = format!("/api/v1/projects/{project}/knowledge");
    let (reviewer,team):(Uuid,Uuid)=sqlx::query_as(
        "SELECT d.id,d.team_id FROM knowledge_documents d JOIN goal_rule_sources s ON s.document_id=d.id
         WHERE s.run_id=$1 AND d.role_key='reviewer'").bind(run).fetch_one(&app.pool).await.unwrap();
    // Fill only the reviewer's reserved slice. An approval must never silently evict an active rule.
    sqlx::query("INSERT INTO knowledge_documents
          (id, project_id, team_id, stable_key, scope, role_key, status, origin, title, body, citations,
           content_bytes, content_hash, caps, version, revision, approved_by, approved_at, created_at, updated_at)
         SELECT candidate,project_id,team_id,'goal-rule-'||i,scope,role_key,status,origin,title,
           repeat('Test one. ',112),citations,1120 + octet_length(title),content_hash,caps,1,1,
           approved_by,approved_at,created_at,updated_at
         FROM knowledge_documents CROSS JOIN unnest($2::uuid[]) WITH ORDINALITY AS seeds(candidate,i) WHERE id=$1")
        .bind(reviewer).bind((0..12).map(|_|Uuid::now_v7()).collect::<Vec<_>>()).execute(&app.pool).await.unwrap();
    let proposed = send_json(
        app,
        Method::POST,
        &format!("{base}/{reviewer}/supersede"),
        session.mutation_headers(),
        Some(&json!({"body":"Check tax. ".repeat(100)})),
    )
    .await;
    assert_eq!(proposed.status, 200, "{}", proposed.text);
    let id = proposed.body["id"].as_str().unwrap();
    let path = format!("{base}/{id}/approve");
    let approve = || send_json(app, Method::POST, &path, session.mutation_headers(), None);
    let denied = approve().await;
    assert_eq!(denied.status, 409, "{}", denied.text);
    assert_eq!(
        denied.body["error"]["details"]["reason_code"],
        "rule_capacity"
    );
    let statuses: Vec<String> = sqlx::query_scalar(
        "SELECT status FROM knowledge_documents WHERE id=$1 OR id=$2 ORDER BY status",
    )
    .bind(reviewer)
    .bind(Uuid::parse_str(id).unwrap())
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(statuses, ["active", "proposed"]);
    let old: Uuid = sqlx::query_scalar(
        "SELECT id FROM knowledge_documents WHERE team_id=$1 AND stable_key='goal-rule-1'",
    )
    .bind(team)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let disabled = send_json(
        app,
        Method::POST,
        &format!("{base}/{old}/disable"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(disabled.status, 200, "{}", disabled.text);
    let ok = approve().await;
    assert_eq!(ok.status, 200, "{}", ok.text);
    let invalid = send_json(
        app,
        Method::POST,
        &format!("{base}/{old}/enable"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(invalid.status, 409, "{}", invalid.text);
    assert_eq!(
        invalid.body["error"]["details"]["reason_code"],
        "rule_capacity"
    );
    // Archive the disabled rule and enable it while it is still archived. Restoration
    // must recheck the complete slice and roll back visibility on overflow.
    for (action, expected) in [("archive", 200), ("enable", 200), ("restore", 409)] {
        let response = send_json(
            app,
            Method::POST,
            &format!("{base}/{old}/{action}"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(response.status, expected, "{action}: {}", response.text);
        if expected == 409 {
            assert_eq!(
                response.body["error"]["details"]["reason_code"],
                "rule_capacity"
            );
        }
    }
    let archived: bool = sqlx::query_scalar(
        "SELECT archived_at IS NOT NULL AND disabled_at IS NULL FROM knowledge_documents WHERE id=$1",
    ).bind(old).fetch_one(&app.pool).await.unwrap();
    assert!(archived);
}

async fn claim_task_payload(
    app: &TestApp,
    worker: Uuid,
    token: &str,
) -> (Uuid, atrium_contracts::worker::RunTaskPayload) {
    let mut headers = bearer_headers(token);
    headers.insert("x-atrium-protocol", "1".parse().unwrap());
    let claim=send_json(app,Method::POST,"/api/v1/worker/claim",headers,
        Some(&json!({"worker_id":worker,"available_slots":1,"supported_kinds":["run_task"],"wait_ms":0}))).await;
    assert_eq!(claim.status, 200, "{}", claim.text);
    let envelope: atrium_contracts::worker::ClaimResponse =
        serde_json::from_value(claim.body).unwrap();
    let atrium_contracts::worker::CommandPayload::RunTask(payload) = envelope.command.payload
    else {
        panic!("expected run task")
    };
    (envelope.command.task_id.unwrap().as_uuid(), payload)
}

async fn check_next_prompt(app: &TestApp, project: Uuid, worker: Uuid, token: &str) {
    let session = login(app, "p906-orch@example.test").await;
    let base = format!("/api/v1/projects/{project}/knowledge");
    for n in 0..5 {
        let proposal=send_json(app,Method::POST,&format!("{base}/proposals"),session.mutation_headers(),
            Some(&json!({"scope":"role","role_key":"orchestrator","title":format!("Older context {n}"),"body":"Invoice note. ".repeat(150)}))).await;
        assert_eq!(proposal.status, 200, "{}", proposal.text);
        let id = proposal.body["id"].as_str().unwrap();
        let approval = send_json(
            app,
            Method::POST,
            &format!("{base}/{id}/approve"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(approval.status, 200, "{}", approval.text);
    }
    let intake = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/intake"),
        session.mutation_headers(),
        Some(&json!({"message":format!("Add a new invoice export. {}From now on include the warranty number.", "Invoice detail. ".repeat(340))})),
    )
    .await;
    assert_eq!(intake.status, 201, "{}", intake.text);
    for role in ["orchestrator", "programmer", "qa"] {
        let task = if role == "orchestrator" {
            intake.body["task"]["id"].clone()
        } else {
            let response=send_json(app,Method::POST,&format!("/api/v1/projects/{project}/intake"),session.mutation_headers(),
            Some(&json!({"message":"Read the new export","role_key":role,"kind":"implementation"}))).await;
            assert_eq!(response.status, 201, "{}", response.text);
            response.body["task"]["id"].clone()
        };
        let (claimed, payload) = claim_task_payload(app, worker, token).await;
        assert_eq!(json!(claimed), task);
        assert_eq!(payload.task.role_key.as_deref(), Some(role));
        if role == "orchestrator" {
            for prompt in [&payload.agent_prompt, &payload.reviewer_template.prompt] {
                assert!(
                    prompt
                        .text
                        .contains("From now on include the warranty number.")
                );
            }
            assert!(payload.agent_prompt.text.contains("(done): Already done"));
            assert!(
                payload
                    .reviewer_template
                    .prompt
                    .text
                    .contains("Available roles")
            );
            assert!(
                !payload
                    .reviewer_template
                    .prompt
                    .text
                    .contains("=== VERDICT CONTRACT ===")
            );
        }
        for (text, targeted) in [
            (payload.agent_prompt.text, role == "orchestrator"),
            (payload.reviewer_template.prompt.text, true),
        ] {
            assert_eq!(
                text.contains("Include a tax comparison in every export plan."),
                targeted
            );
            assert!(text.contains("Compare invoice amounts with the ledger."));
            assert!(text.contains("title=Project guidelines"));
            assert!(text.contains("role guidelines"));
            assert!(
                !text.contains("U všech dalších"),
                "raw quotation is only a citation"
            );
        }
        p7_03_support::cancel_running_task(
            app,
            &session,
            Uuid::parse_str(task.as_str().unwrap()).unwrap(),
        )
        .await;
    }
}

#[tokio::test]
async fn invalid_rule_and_non_independent_review_write_nothing_and_duplicate_waits_for_evidence() {
    let Some(db) = migrated_test_db_or_skip("p906_plan_integrity").await else {
        return;
    };
    let now = dt("2026-12-16T13:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "planning-integrity@example.test", "owner").await;
    let project = seed_project(&app.pool, "planning-integrity", "Planning", owner).await;
    add_membership(&app.pool, project, owner, "manager", owner).await;
    seed_roles(&app.pool, project).await;
    let other = seed_project(&app.pool, "planning-other", "Other", owner).await;
    let worker = seed_worker_at(&app.pool, "planning-worker", now, &["run_task"]).await;
    let service = QueueService::new(app.pool.clone());
    let input = CreateTaskInput {
        project_id: project,
        parent_id: None,
        team_id: None,
        required_capabilities: vec![],
        title: "Invoice export".into(),
        description: Some("Always check the invoice total.".into()),
        kind: TaskKind::Implementation,
        priority: 0,
        role_key: Some("orchestrator".into()),
        acceptance_criteria: None,
        retry_guidance: None,
        actor: QueueActor::User(owner),
        now,
    };
    let original = service.create_task(&input).await.unwrap();
    let foreign = service
        .create_task(&CreateTaskInput {
            project_id: other,
            ..input.clone()
        })
        .await
        .unwrap();
    let mut waiting = None;
    for mode in [
        "source", "secret", "review", "inactive", "foreign", "wait", "original",
    ] {
        let task = if mode == "original" {
            original.id
        } else {
            service.create_task(&input).await.unwrap().id
        };
        service
            .queue_task(&QueueTaskRequest {
                task_id: task,
                expected_revision: None,
                payload: None,
                priority: None,
                actor: QueueActor::User(owner),
                now,
            })
            .await
            .unwrap();
        let claim = service
            .claim_next(&ClaimContext {
                worker_id: worker,
                allowed_project_ids: vec![project],
                supported_kinds: vec![CommandKind::RunTask],
                available_slots: 1,
                now,
            })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(claim.command.task_id, Some(task));
        let mut plan = json!({"schema_version":2,"disposition":"already_done","summary":"Export","evidence":"export.rs",
            "checks":[{"key":"read","source":"Invoice export","initial":"Saved","expected":"Visible","test":"Read PDF","owners":[]}],
            "rules":[{"source":"Always check the invoice total.","applies_to":"Invoices","rule":"Compare totals.","targets":["qa"]}]});
        match mode {
            "source" => plan["rules"][0]["source"] = json!("Invented quote"),
            "secret" => plan["rules"][0]["rule"] = json!("Check a [REDACTED] value"),
            "inactive" => {
                sqlx::query("UPDATE roles SET status='disabled' WHERE project_id=$1 AND key='qa'")
                    .bind(project)
                    .execute(&app.pool)
                    .await
                    .unwrap();
                plan["rules"][0]["targets"] = json!(["orchestrator", "qa"]);
            }
            "wait" | "foreign" => {
                plan["rules"] = json!([]);
                plan["disposition"] = json!("duplicate");
                plan["duplicate_of"] = json!(if mode == "wait" {
                    original.id
                } else {
                    foreign.id
                });
            }
            "original" => plan["rules"] = json!([]),
            _ => {}
        }
        let result = json!({"head_commit":"d".repeat(40),"agent":{"session_id":"planner",
            "usage":{"input_tokens":12,"output_tokens":6,"cost_micros":18}},
            "reviewer":{"session_id":if mode=="review" {"planner"} else {"independent"},"verdict":"approve","summary":"Coverage checked."},
            "orchestrator_plan":plan,"dirty_tree":false,"changed_files":[],"commits":[],"artifacts":[]});
        let _: RunTaskResult = serde_json::from_value(result.clone()).unwrap();
        service
            .complete_command(
                &CompleteCommandRequest {
                    command_id: claim.command.id,
                    worker_id: worker,
                    lease_id: claim.lease_id,
                    lease_token: claim.lease_token.clone(),
                    idempotency_key: Some(claim.command.idempotency_key.clone()),
                    status: CommandCompletionStatus::Succeeded,
                    result: Some(result),
                    error: None,
                    usage: None,
                    artifacts: vec![],
                    started_at: Some(now),
                    finished_at: Some(now),
                    now,
                },
                app.state.worker_completion_hook(),
            )
            .await
            .unwrap();
        let settlement: (i64, i64, i64) = sqlx::query_as(
            "SELECT count(*),coalesce(sum(cost_micros),0)::bigint,
             (SELECT count(*) FROM budget_reservations WHERE task_id=$1 AND status='active')
             FROM spend_ledger WHERE task_id=$1 AND run_id=$2",
        )
        .bind(task)
        .bind(claim.command.run_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert_eq!(settlement, (1, 18, 0), "settle planner even for {mode}");
        let state: (String, Option<String>, i64, i64) = sqlx::query_as(
            "SELECT status,needs_attention_reason,
            (SELECT count(*) FROM goal_acceptance_plans WHERE task_id=$1),
            (SELECT count(*) FROM goal_rule_sources) FROM tasks WHERE id=$1",
        )
        .bind(task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert_eq!(state.0, "blocked", "{mode}");
        assert_eq!(state.3, 0, "{mode}");
        if mode == "wait" {
            assert_eq!(state.1.as_deref(), Some("goal_duplicate_pending"));
            waiting = Some(task);
        } else if mode == "original" {
            assert_eq!(state.1.as_deref(), Some("goal_evidence_missing"));
        } else {
            assert_eq!(state.2, 0, "{mode}");
        }
    }
    let duplicate = waiting.unwrap();
    let (token, _) = p7_03_support::create_pat(
        &app.pool,
        owner,
        &[project],
        &["acceptance:verify"],
        false,
        "verify",
    )
    .await;
    for task in [original.id, duplicate] {
        let (version,revision,reason,build):(Uuid,i64,String,String)=sqlx::query_as(
            "SELECT a.version,t.revision,t.needs_attention_reason,a.build_commit FROM tasks t JOIN goal_acceptance_plans a ON t.id=a.task_id WHERE t.id=$1 AND t.status='blocked'")
            .bind(task).fetch_one(&app.pool).await.unwrap();
        assert_eq!(reason, "goal_evidence_missing");
        assert_eq!(build, "d".repeat(40));
        let accepted=send_json(&app,Method::POST,&format!("/api/v1/tasks/{task}/acceptance"),bearer_headers(&token),
            Some(&json!({"version":version,"expected_revision":revision,"build_commit":build,"check_key":"read",
            "observed_at_ms":now.unix_timestamp()*1000,"result":"passed","assertions":1,"evidence":format!("sha256:{}","b".repeat(64))}))).await;
        assert_eq!(accepted.body["status"], "done", "{}", accepted.text);
    }
    db.cleanup().await.unwrap();
}

async fn check_acceptance(
    app: &TestApp,
    project: Uuid,
    owner: Uuid,
    goal: Uuid,
    now: OffsetDateTime,
) {
    app.set_now(now);
    let path = format!("/api/v1/tasks/{goal}/acceptance");
    let list = format!("/api/v1/projects/{project}/acceptance");
    let (token, token_id) = p7_03_support::create_pat(
        &app.pool,
        owner,
        &[project],
        &["acceptance:verify"],
        false,
        "verifier",
    )
    .await;
    let (normal, _) = p7_03_support::create_pat(
        &app.pool,
        owner,
        &[project],
        &["task:read", "task:review"],
        false,
        "review",
    )
    .await;
    let items = send_json(app, Method::GET, &list, bearer_headers(&token), None).await;
    assert_eq!(items.status, 200, "{}", items.text);
    let unrelated = send_json(
        app,
        Method::GET,
        "/api/v1/auth/me",
        bearer_headers(&token),
        None,
    )
    .await;
    assert_eq!(unrelated.status, 403);
    let item = items.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["task_id"] == json!(goal))
        .unwrap();
    assert_eq!(item["reason"], "goal_external_dependency");
    assert_eq!(item["build_commit"], "a".repeat(40));
    assert_eq!(item["checks"].as_array().unwrap().len(), 2);
    let ms = now.unix_timestamp() * 1000;
    let mut observation = json!({
        "version":item["version"],"expected_revision":item["revision"],"build_commit":item["build_commit"],
        "check_key":"source","observed_at_ms":ms,"data_at_ms":ms,"service":item["checks"][0]["service"],
        "result":"passed","assertions":2,"evidence":format!("sha256:{}","b".repeat(64)),
        "source_count":2,"initial_count":0,"matched_count":2
    });
    for (name, projects, read_only) in [
        ("foreign", vec![Uuid::now_v7()], false),
        ("readonly", vec![project], true),
    ] {
        let projects = if name == "foreign" {
            vec![seed_project(&app.pool, "foreign", "Other", owner).await]
        } else {
            projects
        };
        let (restricted, _) = p7_03_support::create_pat(
            &app.pool,
            owner,
            &projects,
            &["acceptance:verify"],
            read_only,
            name,
        )
        .await;
        let denied = send_json(
            app,
            Method::POST,
            &path,
            bearer_headers(&restricted),
            Some(&observation),
        )
        .await;
        assert!(denied.status.is_client_error());
    }
    let denied = send_json(
        app,
        Method::POST,
        &path,
        bearer_headers(&normal),
        Some(&observation),
    )
    .await;
    assert!(denied.status.is_client_error());
    for (field, value) in [
        ("build_commit", json!("c".repeat(40))),
        ("version", json!(Uuid::now_v7())),
        ("deployment_id", json!(Uuid::now_v7())),
        ("included_commits", json!(["c".repeat(40)])),
        ("observed_at_ms", json!(ms - 1)),
        ("check_key", json!("unknown")),
        ("service", Value::Null),
    ] {
        let mut wrong = observation.clone();
        wrong[field] = value;
        let rejected = send_json(
            app,
            Method::POST,
            &path,
            bearer_headers(&token),
            Some(&wrong),
        )
        .await;
        assert_eq!(rejected.status, 409, "{}", rejected.text);
    }
    let unmapped = send_json(
        app,
        Method::POST,
        &path,
        bearer_headers(&token),
        Some(&observation),
    )
    .await;
    assert_eq!(unmapped.status, 200, "{}", unmapped.text);
    assert_eq!(unmapped.body["reason"], "goal_external_dependency");
    observation["expected_revision"] = unmapped.body["revision"].clone();
    let session = login(app, "p906-orch@example.test").await;
    let environments = format!("/api/v1/projects/{project}/environments");
    let created = send_json(
        app,
        Method::POST,
        &environments,
        session.mutation_headers(),
        Some(
            &json!({"name":"Alpha","slug":"alpha","kind":"alpha","deploy_policy":"manual",
                    "provider_config":{"provider":"fake","fake_outcome":"succeed"}}),
        ),
    )
    .await;
    assert_eq!(created.status, 200, "{}", created.text);
    let env = Uuid::parse_str(created.body["id"].as_str().unwrap()).unwrap();
    let deployments = format!("{environments}/{env}/deployments");
    let triggered = send_json(
        app,
        Method::POST,
        &deployments,
        session.mutation_headers(),
        Some(&json!({"source_type":"commit","commit_sha":"a".repeat(40)})),
    )
    .await;
    assert_eq!(triggered.status, 200, "{}", triggered.text);
    let deploy = Uuid::parse_str(triggered.body["id"].as_str().unwrap()).unwrap();
    let confirmed = send_json(
        app,
        Method::POST,
        &format!("{deployments}/{deploy}/refresh"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(confirmed.body["status"], "succeeded", "{}", confirmed.text);
    observation["deployment_id"] = json!(deploy);
    for (result, initial, expected) in [
        ("offline", 0, "goal_external_dependency"),
        ("denied", 0, "goal_external_dependency"),
        ("stale", 0, "goal_external_dependency"),
        ("connected", 0, "goal_evidence_missing"),
        ("skipped", 0, "goal_evidence_missing"),
        ("failed", 0, "goal_check_failed"),
        ("passed", 2, "goal_check_failed"),
        ("passed", 0, "goal_evidence_missing"),
    ] {
        observation["result"] = json!(result);
        observation["initial_count"] = json!(initial);
        let res = send_json(
            app,
            Method::POST,
            &path,
            bearer_headers(&token),
            Some(&observation),
        )
        .await;
        assert_eq!(res.status, 200, "{}", res.text);
        assert_eq!(res.body["reason"], expected, "{}", res.text);
        assert_eq!(res.body["status"], "blocked");
        observation["expected_revision"] = res.body["revision"].clone();
    }
    let repeat = send_json(
        app,
        Method::POST,
        &format!("{path}/recheck"),
        bearer_headers(&normal),
        Some(&json!({"expected_revision":observation["expected_revision"]})),
    )
    .await;
    assert_eq!(repeat.status, 200, "{}", repeat.text);
    observation["expected_revision"] = repeat.body["revision"].clone();
    let mut export = observation.clone();
    export["check_key"] = json!("export");
    export["service"] = Value::Null;
    export["deployment_id"] = Value::Null;
    let export_only = send_json(
        app,
        Method::POST,
        &path,
        bearer_headers(&token),
        Some(&export),
    )
    .await;
    assert_eq!(export_only.status, 200, "{}", export_only.text);
    assert_eq!(
        export_only.body["status"], "blocked",
        "a recheck in the same millisecond must invalidate the previous source observation"
    );
    // Revoke the verifier that observed export; its earlier pass must expire too.
    sqlx::query("UPDATE personal_access_tokens SET revoked_at=$2 WHERE id=$1")
        .bind(token_id)
        .bind(now)
        .execute(&app.pool)
        .await
        .unwrap();
    observation["expected_revision"] = export_only.body["revision"].clone();
    let denied = send_json(
        app,
        Method::POST,
        &path,
        bearer_headers(&token),
        Some(&observation),
    )
    .await;
    assert!(denied.status.is_client_error());
    let (token, _) = p7_03_support::create_pat(
        &app.pool,
        owner,
        &[project],
        &["acceptance:verify"],
        false,
        "replacement",
    )
    .await;
    let again = send_json(
        app,
        Method::POST,
        &path,
        bearer_headers(&token),
        Some(&observation),
    )
    .await;
    assert_eq!(again.status, 200, "{}", again.text);
    assert_eq!(
        again.body["status"], "blocked",
        "revoked export observation"
    );
    observation["expected_revision"] = again.body["revision"].clone();
    // An old UUID, SHA and provider handle alone cannot keep a deployment eligible.
    // Recheck the audited request on both the read-only queue and final report paths.
    let original: Value =
        sqlx::query_scalar("SELECT snapshot FROM environment_deployments WHERE id=$1")
            .bind(deploy)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    sqlx::query("UPDATE environment_deployments SET snapshot=snapshot || '{\"environment_revision\":99}' WHERE id=$1")
        .bind(deploy).execute(&app.pool).await.unwrap();
    let queue = send_json(app, Method::GET, &list, bearer_headers(&token), None).await;
    let changed = queue.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["task_id"] == json!(goal))
        .unwrap();
    assert!(
        changed["checks"][0]["deployment_id"].is_null(),
        "deployment request changed"
    );
    assert_eq!(changed["checks"][0]["fresh"], false);
    export["expected_revision"] = observation["expected_revision"].clone();
    let changed_request = send_json(
        app,
        Method::POST,
        &path,
        bearer_headers(&token),
        Some(&export),
    )
    .await;
    assert_eq!(
        changed_request.body["reason"], "goal_external_dependency",
        "{}",
        changed_request.text
    );
    observation["expected_revision"] = changed_request.body["revision"].clone();
    sqlx::query("UPDATE environment_deployments SET snapshot=$2 WHERE id=$1")
        .bind(deploy)
        .bind(original)
        .execute(&app.pool)
        .await
        .unwrap();
    // A changed provider handle with the same deployment UUID and SHA is no longer
    // bound to its original dispatch. Neither the queue nor a local pass may trust it.
    let handle: Value =
        sqlx::query_scalar("SELECT provider_handle FROM environment_deployments WHERE id=$1")
            .bind(deploy)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    sqlx::query("UPDATE environment_deployments SET provider_handle=provider_handle || '{\"run_id\":\"other\"}' WHERE id=$1")
        .bind(deploy).execute(&app.pool).await.unwrap();
    let queue = send_json(app, Method::GET, &list, bearer_headers(&token), None).await;
    let changed = queue.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["task_id"] == json!(goal))
        .unwrap();
    assert!(
        changed["checks"][0]["deployment_id"].is_null(),
        "changed provider identity"
    );
    assert_eq!(changed["checks"][0]["fresh"], false);
    export["expected_revision"] = observation["expected_revision"].clone();
    let mismatched = send_json(
        app,
        Method::POST,
        &path,
        bearer_headers(&token),
        Some(&export),
    )
    .await;
    assert_eq!(
        mismatched.body["reason"], "goal_external_dependency",
        "{}",
        mismatched.text
    );
    observation["expected_revision"] = mismatched.body["revision"].clone();
    sqlx::query("UPDATE environment_deployments SET provider_handle=$2 WHERE id=$1")
        .bind(deploy)
        .bind(handle)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE environments SET current_deployment_id=NULL WHERE id=$1")
        .bind(env)
        .execute(&app.pool)
        .await
        .unwrap();
    export["expected_revision"] = observation["expected_revision"].clone();
    let moved = send_json(
        app,
        Method::POST,
        &path,
        bearer_headers(&token),
        Some(&export),
    )
    .await;
    assert_eq!(
        moved.body["reason"], "goal_external_dependency",
        "deployment changed after source check: {}",
        moved.text
    );
    sqlx::query("UPDATE environments SET current_deployment_id=$2 WHERE id=$1")
        .bind(env)
        .bind(deploy)
        .execute(&app.pool)
        .await
        .unwrap();
    observation["expected_revision"] = moved.body["revision"].clone();
    let (a, b) = tokio::join!(
        send_json(
            app,
            Method::POST,
            &path,
            bearer_headers(&token),
            Some(&observation)
        ),
        send_json(
            app,
            Method::POST,
            &path,
            bearer_headers(&token),
            Some(&observation)
        )
    );
    assert_ne!(
        a.status.is_success(),
        b.status.is_success(),
        "{} {}",
        a.text,
        b.text
    );
    let persisted:(String,i32,i32,i64)=sqlx::query_as("SELECT status,attempts_used,infra_attempts,
        (SELECT count(*) FROM events WHERE task_id=$1 AND payload->>'reason'='goal_accepted') FROM tasks WHERE id=$1")
        .bind(goal).fetch_one(&app.pool).await.unwrap();
    assert_eq!(persisted, ("done".into(), 1, 0, 1));
}

#[tokio::test]
async fn orchestrator_plan_with_dependencies_creates_edges_and_gates_claims() {
    Box::pin(check_planned_dependencies(false)).await;
}

#[tokio::test]
async fn orchestrator_keeps_reviewed_plan_while_only_one_child_fits_the_budget() {
    Box::pin(check_planned_dependencies(true)).await;
}

async fn check_planned_dependencies(limited: bool) {
    let Some(db) = migrated_test_db_or_skip("p906_orchestrator_plan_dependencies").await else {
        return;
    };
    let now = dt("2026-12-16T13:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p906-deps@example.test", "owner").await;
    let project = seed_project(&app.pool, "p906-deps", "Orchestrator Dependencies", owner).await;
    sqlx::query("UPDATE projects SET review_policy='full_autonomy' WHERE id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    add_membership(&app.pool, project, owner, "manager", owner).await;
    seed_roles(&app.pool, project).await;
    let worker = seed_worker_at(
        &app.pool,
        "p906-deps-worker",
        now,
        &["run_task", "merge_run"],
    )
    .await;
    let service = QueueService::new(app.pool.clone());
    if limited {
        use atrium_core::budget::BudgetLimit;
        use atrium_server::budgets::{BudgetActor, BudgetLimitService, ReplaceBudgetLimitsInput};
        sqlx::query(
            "UPDATE projects SET settings=jsonb_set(settings,'{ai_budget}',$2) WHERE id=$1",
        )
        .bind(project)
        .bind(json!({
            "agent_input_tokens":40,"agent_output_tokens":20,
            "reviewer_input_tokens":20,"reviewer_output_tokens":10
        }))
        .execute(&app.pool)
        .await
        .unwrap();
        BudgetLimitService::new(app.pool.clone())
            .replace_limits(
                project,
                &ReplaceBudgetLimitsInput {
                    project_limit: BudgetLimit::new(None, Some(90)),
                    daily_limit: BudgetLimit::default(),
                    task_limits: Vec::new(),
                    expected_revision: None,
                    if_match: None,
                },
                now,
                None,
                &BudgetActor::system(),
            )
            .await
            .unwrap();
    }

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
        schema_version: 2,
        rules: vec![],
        duplicate_of: None,
        checks:serde_json::from_value(json!([{"key":"export","source":"invoice","initial":"Saved invoice","expected":"PDF including tax","test":"Read PDF","owners":[0,1]}])).unwrap(),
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
        agent: Some(serde_json::from_value(json!({"session_id":"plan"})).unwrap()),
        reviewer: Some(
            serde_json::from_value(
                json!({"session_id":"independent","verdict":"approve","summary":"Covered"}),
            )
            .unwrap(),
        ),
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

    // Both children remain in the approved plan. The dependent has a higher
    // priority, but cannot take the prerequisite's budget or worker.
    if limited {
        let planner: (String,Option<String>,i64) = sqlx::query_as(
            "SELECT status,released_reason,(SELECT count(*) FROM spend_ledger WHERE run_id=b.run_id)
             FROM budget_reservations b WHERE task_id=$1 AND run_id=$2"
        ).bind(goal.id).bind(claimed.command.run_id).fetch_one(&app.pool).await.unwrap();
        assert_eq!(planner, ("consumed".into(), Some("completed".into()), 1));
        let persisted:bool=sqlx::query_scalar(
            "SELECT g.status='backlog' AND g.attempts_used=1 AND r.status='succeeded'
              AND EXISTS(SELECT FROM goal_acceptance_plans WHERE task_id=g.id)
              AND (SELECT count(*) FROM tasks WHERE parent_id=g.id AND status='ready' AND attempts_used=0)=2
              AND (SELECT count(*) FROM budget_reservations WHERE project_id=g.project_id AND status='active')=1
              AND EXISTS(SELECT FROM budget_reservations WHERE task_id=$2 AND tokens=90 AND status='active')
              AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=$3)
              AND EXISTS(SELECT FROM budget_waits WHERE task_id=$3 AND cleared_at IS NULL)
             FROM tasks g JOIN runs r ON r.task_id=g.id WHERE g.id=$1")
            .bind(goal.id).bind(implement_id).bind(review_id).fetch_one(&app.pool).await.unwrap();
        assert!(persisted);
    }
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
    let earlier = "c".repeat(40);
    let combined = "d".repeat(40);
    goal_merge::finish_and_merge(
        &service,
        &first,
        project,
        dt("2026-12-16T13:00:31.000Z"),
        &"a".repeat(40),
        &earlier,
        TaskStatus::Done,
    )
    .await;
    if limited {
        atrium_server::supervisor::SupervisorService::new(app.pool.clone())
            .tick(dt("2026-12-16T13:00:32.000Z"))
            .await
            .unwrap();
        let admitted:bool=sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM worker_commands WHERE task_id=$1 AND status='queued')=1
                AND (SELECT count(*) FROM budget_reservations WHERE task_id=$1 AND status='active' AND tokens=90)=1
                AND NOT EXISTS(SELECT FROM budget_waits WHERE task_id=$1 AND cleared_at IS NULL)")
            .bind(review_id).fetch_one(&app.pool).await.unwrap();
        assert!(admitted);
    }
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
    let finished = dt("2026-12-16T13:00:39.000Z");
    goal_merge::finish_and_merge(
        &service,
        &second,
        project,
        finished,
        &earlier,
        &combined,
        TaskStatus::Done,
    )
    .await;
    app.set_now(finished);
    let (token, _) = p7_03_support::create_pat(
        &app.pool,
        owner,
        &[project],
        &["acceptance:verify"],
        false,
        "combined",
    )
    .await;
    let pending = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/acceptance"),
        bearer_headers(&token),
        None,
    )
    .await;
    assert_eq!(pending.status, 200, "{}", pending.text);
    let item = &pending.body["items"][0];
    assert_eq!(item["task_id"], json!(goal.id));
    assert_eq!(item["build_commit"], combined);
    assert_eq!(item["required_commits"], json!([earlier]));
    let path = format!("/api/v1/tasks/{}/acceptance", goal.id);
    let mut report = json!({"version":item["version"],"expected_revision":item["revision"],"build_commit":combined,
        "check_key":"export","observed_at_ms":finished.unix_timestamp()*1000,"result":"passed","assertions":1,
        "evidence":format!("sha256:{}","e".repeat(64))});
    let missing = send_json(
        &app,
        Method::POST,
        &path,
        bearer_headers(&token),
        Some(&report),
    )
    .await;
    assert_eq!(missing.status, 409);
    assert_eq!(
        service.get_task(goal.id).await.unwrap().unwrap().status,
        TaskStatus::Blocked
    );
    report["included_commits"] = json!([earlier]);
    let accepted = send_json(
        &app,
        Method::POST,
        &path,
        bearer_headers(&token),
        Some(&report),
    )
    .await;
    assert_eq!(accepted.status, 200, "{}", accepted.text);
    assert_eq!(
        service.get_task(goal.id).await.unwrap().unwrap().status,
        TaskStatus::Done
    );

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
