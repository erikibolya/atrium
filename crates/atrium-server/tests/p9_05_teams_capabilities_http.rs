//! P9-05 team runtime scope and worker capability routing tests (real Postgres + HTTP).
//!
//! Covers per-team role keys/capability requirements, task team/capability persistence, team
//! scoped knowledge proposal/approval/active-slice isolation, team-filtered board/metrics,
//! token team allowlist validation, worker capability-tag derivation and claim routing for team
//! allowlists, task requirements and role/reviewer requirements.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_03_support;
mod support;

use atrium_contracts::ids::WorkerId;
use atrium_contracts::worker::{
    ClaimRequest, ClaimResponse, CommandKind, OpencodeCapability, RegisterRequest,
    RegisterResponse, SandboxMode, ToolchainInfo, ToolchainPathClass, WORKER_PROTOCOL_VERSION,
    WorkerCapabilities, WorkerCapacity,
};
use atrium_core::TaskKind;
use atrium_server::queue::{
    CommandKind as QueueCommandKind, CreateTaskInput, QueueActor, QueueService, QueueTaskRequest,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{
    TestApp, bearer_headers, dt, login, seed_account, seed_project, send, send_json,
};
use support::db::migrated_test_db_or_skip;

const NOW: &str = "2026-12-15T12:35:00.000Z";
const WORKER_SCOPES: &[&str] = &[
    "worker:register",
    "worker:heartbeat",
    "worker:claim",
    "worker:lease",
    "worker:events",
    "worker:result",
];

fn now() -> OffsetDateTime {
    dt(NOW)
}

async fn create_team(
    app: &TestApp,
    session: &p7_03_support::Session,
    project: Uuid,
    name: &str,
) -> Uuid {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams"),
        session.mutation_headers(),
        Some(&json!({"name": name})),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    Uuid::parse_str(response.body["id"].as_str().expect("team id")).expect("team uuid")
}

async fn create_role(
    app: &TestApp,
    session: &p7_03_support::Session,
    project: Uuid,
    team_id: Uuid,
    key: &str,
    required_capabilities: &[&str],
) -> Value {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/roles"),
        session.mutation_headers(),
        Some(&json!({
            "key": key,
            "name": format!("Role {key}"),
            "team_id": team_id,
            "required_capabilities": required_capabilities,
        })),
    )
    .await;
    response.body
}

async fn create_agent_token_http(
    app: &TestApp,
    session: &p7_03_support::Session,
    project: Uuid,
    team_id: Option<Uuid>,
) -> String {
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/agent-tokens",
        session.mutation_headers(),
        Some(&json!({
            "name": format!("worker-token-{}", Uuid::now_v7().simple()),
            "scopes": WORKER_SCOPES,
            "project_ids": [project],
            "team_ids": team_id.into_iter().collect::<Vec<_>>(),
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body["token"].as_str().expect("token").to_owned()
}

fn worker_headers(token: &str) -> HeaderMap {
    let mut headers = bearer_headers(token);
    headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    headers
}

fn register_body(worker_key: &str, explicit_labels: &[&str]) -> Value {
    let labels: Vec<String> = explicit_labels
        .iter()
        .map(|label| (*label).to_owned())
        .collect();
    serde_json::to_value(RegisterRequest {
        protocol_version: WORKER_PROTOCOL_VERSION,
        worker_id: None,
        worker_key: Some(worker_key.to_owned()),
        name: format!("p905-{worker_key}"),
        version: "0.1.0".to_owned(),
        build_commit: "abc1234".to_owned(),
        os: "linux".to_owned(),
        arch: "x86_64".to_owned(),
        capabilities: WorkerCapabilities {
            disk: None,
            opencode_live: None,
            hardware: None,
            command_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
            sandboxes: vec![SandboxMode::Process],
            toolchains: vec![ToolchainInfo {
                name: "git".to_owned(),
                version: "2.43.0".to_owned(),
                path_class: ToolchainPathClass::System,
            }],
            renderers: Vec::new(),
            opencode: OpencodeCapability {
                models: None,
                version: "0.15.2".to_owned(),
            },
            git: None,
            shell: Some("sh".to_owned()),
            labels: labels.clone(),
        },
        capacity: WorkerCapacity {
            slots: 4,
            recommended_slots: Some(4),
            build_capacity_slots: Some(2),
            labels,
        },
    })
    .expect("register body")
}

#[allow(clippy::too_many_arguments)]
async fn queue_task(
    pool: &sqlx::PgPool,
    project: Uuid,
    account_id: Uuid,
    team_id: Option<Uuid>,
    title: &str,
    role_key: &str,
    required_capabilities: &[&str],
    priority: i32,
) -> Uuid {
    let service = QueueService::new(pool.clone());
    let at = now();
    let task = service
        .create_task(&CreateTaskInput {
            project_id: project,
            parent_id: None,
            team_id,
            required_capabilities: required_capabilities
                .iter()
                .map(|tag| (*tag).to_owned())
                .collect(),
            title: title.to_owned(),
            description: Some("P9-05 routing task".to_owned()),
            kind: TaskKind::Implementation,
            priority,
            role_key: Some(role_key.to_owned()),
            acceptance_criteria: Some("Tests pass".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(account_id),
            now: at,
        })
        .await
        .expect("create task");
    service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account_id),
            now: at,
        })
        .await
        .expect("queue task");
    task.id
}

async fn claim(
    app: &TestApp,
    token: &str,
    worker: Uuid,
) -> (StatusCode, Option<ClaimResponse>, Value) {
    let body = serde_json::to_value(ClaimRequest {
        worker_id: WorkerId::from_uuid(worker),
        available_slots: 3,
        supported_kinds: vec![CommandKind::RunTask],
        wait_ms: 0,
    })
    .expect("claim request");
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/worker/claim",
        worker_headers(token),
        Some(&body),
    )
    .await;
    if response.status == StatusCode::OK {
        let parsed: ClaimResponse =
            serde_json::from_value(response.body.clone()).expect("claim response");
        (response.status, Some(parsed), response.body)
    } else {
        (response.status, None, response.body)
    }
}

#[tokio::test]
async fn team_knowledge_board_metrics_and_role_capability_requirements_are_isolated() {
    let Some(db) = migrated_test_db_or_skip("p905_team_knowledge_filters").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p905-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p905-knowledge", "P905 Knowledge", owner).await;
    let session = login(&app, "p905-owner@example.test").await;
    let team_a = create_team(&app, &session, project, "Cybersec").await;
    let team_b = create_team(&app, &session, project, "E2E Testers").await;

    // Same role key is allowed in a second team with its own capability requirements.
    let reviewer_b = create_role(
        &app,
        &session,
        project,
        team_b,
        "reviewer",
        &["playwright", "browser"],
    )
    .await;
    assert_eq!(reviewer_b["team_id"], team_b.to_string());
    assert_eq!(
        reviewer_b["required_capabilities"],
        json!(["playwright", "browser"])
    );
    let duplicate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/roles"),
        session.mutation_headers(),
        Some(&json!({
            "key": "reviewer",
            "name": "Duplicate reviewer",
            "team_id": team_b,
        })),
    )
    .await;
    duplicate.assert_error(StatusCode::CONFLICT, "conflict");

    // Task create persists team scope and capability requirements; validation rejects bad tags.
    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/tasks"),
        session.mutation_headers(),
        Some(&json!({
            "title": "Cybersec audit task",
            "team_id": team_a,
            "required_capabilities": ["cybersec", "os:linux"],
            "role_key": "programmer",
        })),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert_eq!(created.body["team_id"], team_a.to_string());
    assert_eq!(
        created.body["required_capabilities"],
        json!(["cybersec", "os:linux"])
    );
    let bad_tags = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/tasks"),
        session.mutation_headers(),
        Some(&json!({
            "title": "Bad tags",
            "team_id": team_a,
            "required_capabilities": ["bad tag"],
        })),
    )
    .await;
    bad_tags.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let other_project = seed_project(&app.pool, "p905-other", "P905 Other", owner).await;
    let other_team = create_team(&app, &session, other_project, "Foreign Team").await;
    let foreign_team_task = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/tasks"),
        session.mutation_headers(),
        Some(&json!({"title": "Wrong team", "team_id": other_team})),
    )
    .await;
    foreign_team_task.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Creating a second task in team B for board/metrics filtering.
    let team_b_task = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/tasks"),
        session.mutation_headers(),
        Some(&json!({"title": "E2E task", "team_id": team_b, "role_key": "programmer"})),
    )
    .await;
    assert_eq!(team_b_task.status, StatusCode::OK, "{}", team_b_task.text);

    let board_a = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/board?team_id={team_a}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(board_a.status, StatusCode::OK, "{}", board_a.text);
    assert_eq!(board_a.body["total_count"], 1);
    assert_eq!(board_a.body["items"][0]["title"], "Cybersec audit task");
    let board_b = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/board?team_id={team_b}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(board_b.status, StatusCode::OK, "{}", board_b.text);
    assert_eq!(board_b.body["total_count"], 1);
    assert_eq!(board_b.body["items"][0]["title"], "E2E task");

    let metrics_a = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/metrics?team_id={team_a}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(metrics_a.status, StatusCode::OK, "{}", metrics_a.text);
    assert_eq!(metrics_a.body["tasks"]["total_tasks"], 1);
    let metrics_b = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/metrics?team_id={team_b}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(metrics_b.status, StatusCode::OK, "{}", metrics_b.text);
    assert_eq!(metrics_b.body["tasks"]["total_tasks"], 1);

    // Team-scoped knowledge proposals/approval and active-slice isolation.
    let mut knowledge_ids = Vec::new();
    for (team_id, title, stable_key) in [
        (Some(team_a), "Cybersec rules", "cybersec-rules"),
        (Some(team_b), "E2E rules", "e2e-rules"),
        (None, "Project rules", "project-rules"),
    ] {
        let mut body = json!({
            "title": title,
            "body": format!("Body for {title}"),
            "scope": "role",
            "role_key": "reviewer",
            "stable_key": stable_key,
        });
        if let Some(team_id) = team_id {
            body["team_id"] = json!(team_id);
        }
        let proposed = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/knowledge/proposals"),
            session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(proposed.status, StatusCode::OK, "{}", proposed.text);
        if let Some(team_id) = team_id {
            assert_eq!(proposed.body["team_id"], team_id.to_string());
        }
        let document_id = proposed.body["id"].as_str().expect("document id");
        let approved = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/knowledge/{document_id}/approve"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
        knowledge_ids.push(document_id.to_owned());
    }

    let slice_a = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/active?role_key=reviewer&team_id={team_a}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(slice_a.status, StatusCode::OK, "{}", slice_a.text);
    let titles_a: Vec<&str> = slice_a.body["documents"]
        .as_array()
        .expect("documents")
        .iter()
        .filter_map(|doc| doc["title"].as_str())
        .collect();
    assert!(titles_a.contains(&"Cybersec rules"));
    assert!(titles_a.contains(&"Project rules"));
    assert!(!titles_a.contains(&"E2E rules"));
    let slice_b = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/active?role_key=reviewer&team_id={team_b}"),
        session.read_headers(),
        None,
    )
    .await;
    let titles_b: Vec<&str> = slice_b.body["documents"]
        .as_array()
        .expect("documents")
        .iter()
        .filter_map(|doc| doc["title"].as_str())
        .collect();
    assert!(titles_b.contains(&"E2E rules"));
    assert!(titles_b.contains(&"Project rules"));
    assert!(!titles_b.contains(&"Cybersec rules"));
    let slice_project = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/active?role_key=reviewer"),
        session.read_headers(),
        None,
    )
    .await;
    let titles_project: Vec<&str> = slice_project.body["documents"]
        .as_array()
        .expect("documents")
        .iter()
        .filter_map(|doc| doc["title"].as_str())
        .collect();
    assert_eq!(titles_project, vec!["Project rules"]);

    let list_a = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge?team_id={team_a}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list_a.status, StatusCode::OK, "{}", list_a.text);
    let listed: Vec<&str> = list_a.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|doc| doc["title"].as_str())
        .collect();
    assert_eq!(listed, vec!["Cybersec rules"]);
}

#[tokio::test]
async fn worker_claim_checks_team_again_after_waiting_for_a_task_move() {
    let Some(db) = migrated_test_db_or_skip("p905-worker-move").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let pool = &app.pool;
    let owner = seed_account(pool, "move@example.test", "owner").await;
    let project = seed_project(pool, "worker-team-move", "Worker routing", owner).await;
    let session = login(&app, "move@example.test").await;
    let team: Uuid = sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
    let destination = create_team(&app, &session, project, "Destination").await;
    sqlx::query(
        "INSERT INTO agent_instances (id,project_id,team_id,role_key,name,status)
         VALUES($1,$2,$3,'programmer','Destination programmer','active')",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(destination)
    .execute(pool)
    .await
    .unwrap();
    let task = queue_task(
        pool,
        project,
        owner,
        Some(team),
        "Assigned task",
        "programmer",
        &[],
        1,
    )
    .await;
    let token = create_agent_token_http(&app, &session, project, Some(team)).await;
    let register = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&token),
        Some(&register_body("worker-move", &[])),
    )
    .await;
    assert_eq!(register.status, StatusCode::OK);
    let worker = Uuid::parse_str(register.body["worker_id"].as_str().unwrap()).unwrap();
    let mut moving = pool.begin().await.unwrap();
    sqlx::query("UPDATE tasks SET team_id=$2,revision=revision+1 WHERE id=$1")
        .bind(task)
        .bind(destination)
        .execute(moving.as_mut())
        .await
        .unwrap();
    let ((status, _, _), ()) = tokio::join!(claim(&app, &token, worker), async {
        support::db::wait_for_lock_wait(
            pool,
            "FROM tasks WHERE id",
            Some(false),
            "worker claim task lock",
        )
        .await;
        moving.commit().await.unwrap();
    });
    assert_eq!(status, StatusCode::NO_CONTENT);
    let persisted:(Uuid,String,i32,i64,String) = sqlx::query_as(
        "SELECT t.team_id,t.status,t.attempts_used,(SELECT count(*) FROM runs WHERE task_id=t.id),c.status
         FROM tasks t JOIN worker_commands c ON c.task_id=t.id WHERE t.id=$1")
        .bind(task).fetch_one(pool).await.unwrap();
    assert_eq!(
        persisted,
        (destination, "ready".into(), 0, 0, "queued".into())
    );
}

#[tokio::test]
async fn narrowed_worker_loses_task_lease_when_a_recorded_team_is_outside_its_grant() {
    let Some(db) = migrated_test_db_or_skip("p905-worker-lease").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let pool = &app.pool;
    let owner = seed_account(pool, "lease@example.test", "owner").await;
    let project = seed_project(pool, "worker-narrow", "Worker renewal", owner).await;
    let session = login(&app, "lease@example.test").await;
    let team: Uuid = sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
    let other = create_team(&app, &session, project, "Other").await;
    let task = queue_task(
        pool,
        project,
        owner,
        Some(team),
        "Assigned task",
        "programmer",
        &[],
        1,
    )
    .await;
    let token = create_agent_token_http(&app, &session, project, None).await;
    let register = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&token),
        Some(&register_body("worker-narrow", &[])),
    )
    .await;
    assert_eq!(register.status, StatusCode::OK);
    let worker = Uuid::parse_str(register.body["worker_id"].as_str().unwrap()).unwrap();
    let (status, response, _) = claim(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK);
    let cmd = response.unwrap().command;
    let heartbeat = || async {
        send_json(
            &app,
            Method::POST,
            &format!("/api/v1/worker/leases/{}/heartbeat", cmd.lease_id),
            worker_headers(&token),
            Some(&json!({"worker_id":worker,"lease_token":cmd.lease_token,"extend_ms":60000})),
        )
        .await
        .status
    };
    sqlx::query("UPDATE runs SET reviewer_team_id=$2 WHERE task_id=$1")
        .bind(task)
        .bind(other)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(heartbeat().await, StatusCode::OK);
    let restrict = async |id| {
        sqlx::query(
            "INSERT INTO agent_token_teams(token_id,team_id,created_at)
            SELECT id,$2,now() FROM agent_tokens WHERE worker_id=$1",
        )
        .bind(worker)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    };
    restrict(team).await;
    let revision = || async {
        sqlx::query_scalar::<_, String>("SELECT xmin::text FROM worker_commands WHERE id=$1")
            .bind(cmd.command_id.as_uuid())
            .fetch_one(pool)
            .await
            .unwrap()
    };
    let before = revision().await;
    // Keep the worker's token unchanged. A move of the task, or either
    // historical assignment, must invalidate a request which was already
    // through HTTP scope checks but has not acquired its command yet.
    sqlx::query("UPDATE runs SET reviewer_team_id=$2,agent_team_id=$2 WHERE task_id=$1")
        .bind(task)
        .bind(team)
        .execute(pool)
        .await
        .unwrap();
    for edit in [
        "UPDATE runs SET reviewer_team_id=$2 WHERE task_id=$1",
        "UPDATE runs SET agent_team_id=$2 WHERE task_id=$1",
        "UPDATE tasks SET team_id=$2 WHERE id=$1",
    ] {
        let mut moving = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM worker_commands WHERE id=$1 FOR UPDATE")
            .bind(cmd.command_id.as_uuid())
            .fetch_one(moving.as_mut())
            .await
            .unwrap();
        let pending = heartbeat();
        tokio::pin!(pending);
        tokio::select! {
            done=&mut pending => panic!("missing leased command: {done}"),
            ()=support::db::wait_for_lock_wait(pool,"FROM worker_commands",Some(false),"team change") => {}
        }
        sqlx::query(edit)
            .bind(task)
            .bind(other)
            .execute(moving.as_mut())
            .await
            .unwrap();
        moving.commit().await.unwrap();
        assert_eq!(
            pending.await,
            StatusCode::CONFLICT,
            "renewal accepted after {edit}"
        );
        assert_eq!(revision().await, before);
        sqlx::query(edit)
            .bind(task)
            .bind(team)
            .execute(pool)
            .await
            .unwrap();
    }
    sqlx::query("UPDATE runs SET reviewer_team_id=$2 WHERE task_id=$1")
        .bind(task)
        .bind(other)
        .execute(pool)
        .await
        .unwrap();
    let report = || async {
        let response = send_json(&app,Method::POST,"/api/v1/worker/heartbeat",worker_headers(&token),
            Some(&json!({"worker_id":worker,"status":"busy","version":"0.1.0","build_commit":"abc1234",
                "capabilities_digest":"sha256:fixture",
                "load":{"used_slots":1,"capacity_slots":3},
                "active_leases":[{"command_id":cmd.command_id,"lease_id":cmd.lease_id,"started_at":NOW,"progress":0.2}]}))).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["cancel_requested"].clone()
    };
    let event = || async {
        send_json(
            &app,
            Method::POST,
            &format!("/api/v1/worker/commands/{}/events", cmd.command_id),
            worker_headers(&token),
            Some(
                &json!({"worker_id":worker,"lease_token":cmd.lease_token,"lease_id":cmd.lease_id,
                "events":[{"worker_seq":1,"type":"run.started","occurred_at":NOW,"payload":{}}]}),
            ),
        )
        .await
        .status
    };
    assert_eq!(
        (heartbeat().await, report().await, event().await),
        (
            StatusCode::NOT_FOUND,
            json!([cmd.command_id]),
            StatusCode::NOT_FOUND
        )
    );
    let finish = || async {
        send_json(
            &app,
            Method::POST,
            &format!("/api/v1/worker/commands/{}/result", cmd.command_id),
            worker_headers(&token),
            Some(&json!({"worker_id":worker,"lease_token":cmd.lease_token,
                "lease_id":cmd.lease_id,"started_at":NOW,"finished_at":NOW,"status":"cancelled",
                "idempotency_key":"team-check-completion"})),
        )
        .await
    };
    assert_eq!(finish().await.status, StatusCode::NOT_FOUND);
    assert_eq!(revision().await, before);
    restrict(other).await;
    assert_eq!(heartbeat().await, StatusCode::OK);
    assert_eq!(report().await, json!([]));
    assert_eq!(event().await, StatusCode::OK);
    let accepted = finish().await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    let status: String = sqlx::query_scalar("SELECT status FROM worker_commands WHERE id=$1")
        .bind(cmd.command_id.as_uuid())
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(status, "cancelled");
}

#[tokio::test]
async fn scoped_worker_does_not_inherit_review_text_from_a_previous_team() {
    let Some(db) = migrated_test_db_or_skip("p905-worker-feedback").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let pool = &app.pool;
    let owner = seed_account(pool, "scope-review@example.test", "owner").await;
    let project = seed_project(pool, "worker-feedback", "Scoped feedback", owner).await;
    let session = login(&app, "scope-review@example.test").await;
    let team: Uuid = sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
    let other = create_team(&app, &session, project, "Other").await;
    let task = queue_task(
        pool,
        project,
        owner,
        Some(team),
        "Assigned task",
        "programmer",
        &[],
        1,
    )
    .await;
    let previous = Uuid::now_v7();
    sqlx::query("INSERT INTO runs (id,task_id,attempt_number,status,agent_team_id,reviewer_team_id,created_at)
        VALUES ($1,$2,1,'failed',$3,$4,$5)")
        .bind(previous).bind(task).bind(team).bind(other).bind(now()-time::Duration::minutes(1)).execute(pool).await.unwrap();
    sqlx::query(
        "INSERT INTO review_decisions(id,task_id,run_id,source,verdict,feedback,created_at)
        VALUES($1,$2,$3,'system','reject','Private previous review',$4)",
    )
    .bind(Uuid::now_v7())
    .bind(task)
    .bind(previous)
    .bind(now() - time::Duration::seconds(30))
    .execute(pool)
    .await
    .unwrap();
    let token = create_agent_token_http(&app, &session, project, Some(team)).await;
    let register = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&token),
        Some(&register_body("worker-feedback", &[])),
    )
    .await;
    assert_eq!(register.status, StatusCode::OK);
    let worker = Uuid::parse_str(register.body["worker_id"].as_str().unwrap()).unwrap();
    let (status, response, body) = claim(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(response.unwrap().command.task_id.unwrap().as_uuid(), task);
    assert!(
        !body["command"]["payload"]
            .to_string()
            .contains("Private previous review")
    );
    let original: String =
        sqlx::query_scalar("SELECT feedback FROM review_decisions WHERE run_id=$1")
            .bind(previous)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(original, "Private previous review");
}

#[tokio::test]
async fn scoped_orchestrator_receives_only_visible_task_titles_and_role_overrides() {
    let Some(db) = migrated_test_db_or_skip("p905-worker-evidence").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let pool = &app.pool;
    let owner = seed_account(pool, "scope-aria@example.test", "owner").await;
    let project = seed_project(pool, "worker-aria", "Orchestration", owner).await;
    let session = login(&app, "scope-aria@example.test").await;
    let team: Uuid = sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
    let other = create_team(&app, &session, project, "Other").await;
    queue_task(
        pool,
        project,
        owner,
        Some(other),
        "Private planning note",
        "programmer",
        &[],
        0,
    )
    .await;
    queue_task(
        pool,
        project,
        owner,
        Some(team),
        "Visible planning note",
        "programmer",
        &[],
        0,
    )
    .await;
    let planning = queue_task(
        pool,
        project,
        owner,
        Some(team),
        "Plan locally",
        "orchestrator",
        &[],
        5,
    )
    .await;
    let token = create_agent_token_http(&app, &session, project, Some(team)).await;
    let register = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&token),
        Some(&register_body("worker-aria", &[])),
    )
    .await;
    assert_eq!(register.status, StatusCode::OK);
    let worker = Uuid::parse_str(register.body["worker_id"].as_str().unwrap()).unwrap();
    let (status, response, body) = claim(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        response.unwrap().command.task_id.unwrap().as_uuid(),
        planning
    );
    let evidence = body["command"]["payload"].to_string();
    assert!(evidence.contains("Visible planning note"));
    assert!(!evidence.contains("Private planning note"));
}

#[tokio::test]
async fn worker_capability_routing_and_token_team_allowlists_gate_claims() {
    let Some(db) = migrated_test_db_or_skip("p905_worker_capability_claims").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p905-route-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p905-routing", "P905 Routing", owner).await;
    let session = login(&app, "p905-route-owner@example.test").await;
    let default_team: Uuid =
        sqlx::query_scalar("SELECT id FROM teams WHERE project_id = $1 AND is_default")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("default team");
    let e2e_team = create_team(&app, &session, project, "E2E Testers").await;
    // Agent capacity is role/team scoped: seed two E2E programmers so the playwright and
    // cybersec tasks can run in parallel without consuming the default team's programmers.
    for name in ["E2E Programmer One", "E2E Programmer Two"] {
        sqlx::query(
            "INSERT INTO agent_instances (id, project_id, role_key, team_id, name, status) \
             VALUES ($1, $2, 'programmer', $3, $4, 'active')",
        )
        .bind(Uuid::now_v7())
        .bind(project)
        .bind(e2e_team)
        .bind(name)
        .execute(&app.pool)
        .await
        .expect("insert e2e programmer");
    }

    // Programmer role requires playwright; reviewer role requires browser in the E2E team.
    let programmer = create_role(
        &app,
        &session,
        project,
        e2e_team,
        "programmer",
        &["playwright"],
    )
    .await;
    assert_eq!(programmer["required_capabilities"], json!(["playwright"]));
    let reviewer = create_role(&app, &session, project, e2e_team, "reviewer", &["browser"]).await;
    assert_eq!(reviewer["required_capabilities"], json!(["browser"]));

    let dev_task = queue_task(
        &app.pool,
        project,
        owner,
        Some(default_team),
        "dev-task",
        "programmer",
        &[],
        1,
    )
    .await;
    let playwright_task = queue_task(
        &app.pool,
        project,
        owner,
        Some(e2e_team),
        "e2e-playwright-task",
        "programmer",
        &[],
        5,
    )
    .await;
    let cybersec_task = queue_task(
        &app.pool,
        project,
        owner,
        Some(e2e_team),
        "e2e-cybersec-task",
        "programmer",
        &["cybersec"],
        4,
    )
    .await;

    // Token team allowlist validation: teams must belong to an allowlisted project.
    let other_project = seed_project(&app.pool, "p905-foreign", "P905 Foreign", owner).await;
    let other_team = create_team(&app, &session, other_project, "Foreign Team").await;
    let invalid_token = send_json(
        &app,
        Method::POST,
        "/api/v1/agent-tokens",
        session.mutation_headers(),
        Some(&json!({
            "name": "invalid-team-token",
            "scopes": WORKER_SCOPES,
            "project_ids": [project],
            "team_ids": [other_team],
        })),
    )
    .await;
    invalid_token.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let default_token = create_agent_token_http(&app, &session, project, Some(default_team)).await;
    let e2e_token = create_agent_token_http(&app, &session, project, Some(e2e_team)).await;

    // Register default-team worker with no extra capability tags.
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&default_token),
        Some(&register_body("p905-default-worker", &[])),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let default_registered: RegisterResponse =
        serde_json::from_value(response.body).expect("register response");
    let default_worker = default_registered.worker_id.as_uuid();
    let tags: Vec<String> = sqlx::query_scalar("SELECT capability_tags FROM workers WHERE id = $1")
        .bind(default_worker)
        .fetch_one(&app.pool)
        .await
        .expect("default tags");
    assert!(tags.contains(&"toolchain:git".to_owned()));
    assert!(tags.contains(&"os:linux".to_owned()));
    assert!(tags.contains(&"arch:x86_64".to_owned()));
    assert!(!tags.contains(&"playwright".to_owned()));

    // Default team token/worker claims only its team's task, never E2E tasks.
    let (status, claimed, body) = claim(&app, &default_token, default_worker).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        claimed.expect("claim").command.task_id.unwrap().as_uuid(),
        dev_task
    );
    let (status, claimed, _) = claim(&app, &default_token, default_worker).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "{:?}",
        claimed.map(|c| c.command.task_id)
    );
    let e2e_states: Vec<String> =
        sqlx::query_scalar("SELECT status::text FROM tasks WHERE id = ANY($1) ORDER BY id")
            .bind(vec![playwright_task, cybersec_task])
            .fetch_all(&app.pool)
            .await
            .expect("task states");
    assert!(e2e_states.iter().all(|state| state == "ready"));

    // Register E2E worker; token allows only E2E team, but worker lacks playwright/browser.
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&e2e_token),
        Some(&register_body("p905-e2e-worker", &[])),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let e2e_registered: RegisterResponse =
        serde_json::from_value(response.body).expect("register response");
    let e2e_worker = e2e_registered.worker_id.as_uuid();
    let (status, claimed, _) = claim(&app, &e2e_token, e2e_worker).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "untagged worker must not claim: {:?}",
        claimed.map(|c| c.command.task_id)
    );

    // Adding only playwright still fails because the team reviewer role requires browser.
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&e2e_token),
        Some(&register_body("p905-e2e-worker", &["playwright"])),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let re_registered: RegisterResponse =
        serde_json::from_value(response.body).expect("re-register response");
    assert_eq!(re_registered.worker_id.as_uuid(), e2e_worker);
    let (status, claimed, _) = claim(&app, &e2e_token, e2e_worker).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "reviewer requirement must gate: {:?}",
        claimed.map(|c| c.command.task_id)
    );

    // Adding browser makes the playwright task claimable, but not the cybersec task.
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&e2e_token),
        Some(&register_body(
            "p905-e2e-worker",
            &["playwright", "browser"],
        )),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let (status, claimed, body) = claim(&app, &e2e_token, e2e_worker).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        claimed
            .expect("playwright claim")
            .command
            .task_id
            .unwrap()
            .as_uuid(),
        playwright_task
    );
    let (status, claimed, _) = claim(&app, &e2e_token, e2e_worker).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "task capability must gate: {:?}",
        claimed.map(|c| c.command.task_id)
    );

    // Adding cybersec makes the task-requirement task claimable.
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&e2e_token),
        Some(&register_body(
            "p905-e2e-worker",
            &["playwright", "browser", "cybersec"],
        )),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let (status, claimed, body) = claim(&app, &e2e_token, e2e_worker).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        claimed
            .expect("cybersec claim")
            .command
            .task_id
            .unwrap()
            .as_uuid(),
        cybersec_task
    );
    let tags: Vec<String> = sqlx::query_scalar("SELECT capability_tags FROM workers WHERE id = $1")
        .bind(e2e_worker)
        .fetch_one(&app.pool)
        .await
        .expect("e2e tags");
    assert!(tags.contains(&"playwright".to_owned()));
    assert!(tags.contains(&"browser".to_owned()));
    assert!(tags.contains(&"cybersec".to_owned()));

    // Queue command kinds sanity (the claimed command is a run_task).
    let kind: String = sqlx::query_scalar(
        "SELECT kind::text FROM worker_commands WHERE task_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(cybersec_task)
    .fetch_one(&app.pool)
    .await
    .expect("command kind");
    assert_eq!(kind, QueueCommandKind::RunTask.as_str());
}
