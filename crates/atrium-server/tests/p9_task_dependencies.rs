//! Task dependency parity tests: HTTP validation/views, DB integrity/cascades, claim gating and
//! old `AgentAtrium` cancelled/deleted dependency semantics.

#![allow(clippy::too_many_lines)]

#[path = "support/goal_merge.rs"]
mod goal_merge;
#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "support/mod.rs"]
mod support;

use atrium_core::budget::BudgetLimit;
use atrium_core::{TaskKind, TaskStatus};
use atrium_server::budgets::{BudgetActor, BudgetLimitService, ReplaceBudgetLimitsInput};
use atrium_server::queue::{
    ClaimContext, ClaimedCommand, CommandKind, CreateTaskInput, QueueActor, QueueService,
    QueueTaskRequest,
};
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{
    TestApp, add_membership, login, seed_account, seed_project, seed_worker_at, send_json,
};
use support::db::migrated_test_db_or_skip;

async fn create_task_via(
    app: &TestApp,
    headers: axum::http::HeaderMap,
    project: Uuid,
    body: Value,
) -> Value {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/tasks"),
        headers,
        Some(&body),
    )
    .await;
    assert_eq!(
        response.status,
        StatusCode::OK,
        "create task: {}",
        response.text
    );
    response.body
}

async fn patch_task_via(
    app: &TestApp,
    headers: axum::http::HeaderMap,
    task_id: &str,
    body: Value,
) -> p2_07_support::TestResponse {
    send_json(
        app,
        Method::PATCH,
        &format!("/api/v1/tasks/{task_id}"),
        headers,
        Some(&body),
    )
    .await
}

fn database_error_code(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => {
            database_error.code().map(std::borrow::Cow::into_owned)
        }
        _ => None,
    }
}

async fn create_service_task(
    service: &QueueService,
    project: Uuid,
    account: Uuid,
    title: &str,
    priority: i32,
    now: OffsetDateTime,
) -> atrium_server::queue::TaskRecord {
    service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: title.to_owned(),
            description: None,
            kind: TaskKind::Implementation,
            priority,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(account),
            now,
        })
        .await
        .expect("create task")
}

async fn queue_task(
    service: &QueueService,
    task_id: Uuid,
    account: Uuid,
    priority: Option<i32>,
    now: OffsetDateTime,
) {
    service
        .queue_task(&QueueTaskRequest {
            task_id,
            expected_revision: None,
            payload: Some(json!({})),
            priority,
            actor: QueueActor::User(account),
            now,
        })
        .await
        .expect("queue task");
}

fn claim_context(worker: Uuid, project: Uuid, slots: u32, now: OffsetDateTime) -> ClaimContext {
    ClaimContext {
        worker_id: worker,
        allowed_project_ids: vec![project],
        supported_kinds: vec![CommandKind::RunTask],
        available_slots: slots,
        now,
    }
}

#[tokio::test]
async fn task_dependencies_validate_persist_return_in_views_and_cleanup_on_delete() {
    let Some(db) = migrated_test_db_or_skip("p9_task_dependency_http_validation").await else {
        return;
    };
    let app = TestApp::new(&db, 1024);
    let owner = seed_account(&app.pool, "dep-owner@example.test", "owner").await;
    let project_a = seed_project(&app.pool, "dep-a", owner).await;
    let project_b = seed_project(&app.pool, "dep-b", owner).await;
    add_membership(&app.pool, project_a, owner, "manager", owner).await;
    add_membership(&app.pool, project_b, owner, "manager", owner).await;
    let session = login(&app, "dep-owner@example.test").await;

    let base = create_task_via(
        &app,
        session.mutation_headers(),
        project_a,
        json!({"title": "Base task"}),
    )
    .await;
    let base_id = base["id"].as_str().expect("base id").to_owned();
    let other = create_task_via(
        &app,
        session.mutation_headers(),
        project_a,
        json!({"title": "Other task"}),
    )
    .await;
    let other_id = other["id"].as_str().expect("other id").to_owned();
    let foreign = create_task_via(
        &app,
        session.mutation_headers(),
        project_b,
        json!({"title": "Foreign task"}),
    )
    .await;
    let foreign_id = foreign["id"].as_str().expect("foreign id").to_owned();

    // Create with a same-project dependency; TaskView returns the dependency ids on create,
    // get and list.
    let dependent = create_task_via(
        &app,
        session.mutation_headers(),
        project_a,
        json!({"title": "Dependent task", "depends_on_task_ids": [base_id]}),
    )
    .await;
    let dependent_id = dependent["id"].as_str().expect("dependent id").to_owned();
    assert_eq!(dependent["depends_on_task_ids"], json!([base_id]));
    let fetched = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{dependent_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(fetched.status, StatusCode::OK, "{}", fetched.text);
    assert_eq!(fetched.body["depends_on_task_ids"], json!([base_id]));
    let listed = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks?limit=50"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
    let listed_dependent = listed.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"] == dependent_id)
        .expect("dependent in list");
    assert_eq!(listed_dependent["depends_on_task_ids"], json!([base_id]));
    let listed_base = listed.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"] == base_id)
        .expect("base in list");
    assert_eq!(listed_base["depends_on_task_ids"], json!([]));

    // Create validation: cross-project, missing, duplicate.
    let cross_create = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_a}/tasks"),
        session.mutation_headers(),
        Some(&json!({"title": "Bad cross", "depends_on_task_ids": [foreign_id]})),
    )
    .await;
    cross_create.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let missing = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_a}/tasks"),
        session.mutation_headers(),
        Some(&json!({"title": "Bad missing", "depends_on_task_ids": [Uuid::now_v7()]})),
    )
    .await;
    missing.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let duplicate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_a}/tasks"),
        session.mutation_headers(),
        Some(&json!({"title": "Bad dup", "depends_on_task_ids": [base_id, base_id]})),
    )
    .await;
    duplicate.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        duplicate.body["error"]["details"]["issues"][0]["path"],
        "/depends_on_task_ids/1"
    );

    // Update validation: self, cross-project, missing and cycle.
    let self_patch = patch_task_via(
        &app,
        session.mutation_headers(),
        &dependent_id,
        json!({"depends_on_task_ids": [dependent_id]}),
    )
    .await;
    self_patch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let cross_patch = patch_task_via(
        &app,
        session.mutation_headers(),
        &dependent_id,
        json!({"depends_on_task_ids": [foreign_id]}),
    )
    .await;
    cross_patch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let missing_patch = patch_task_via(
        &app,
        session.mutation_headers(),
        &dependent_id,
        json!({"depends_on_task_ids": [Uuid::now_v7()]}),
    )
    .await;
    missing_patch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // base -> other, then other -> base would create a cycle.
    let base_depends_other = support::db::with_project_reader(
        &app.pool,
        project_a,
        Uuid::parse_str(&base_id).unwrap(),
        patch_task_via(
            &app,
            session.mutation_headers(),
            &base_id,
            json!({"depends_on_task_ids": [other_id]}),
        ),
    )
    .await;
    assert_eq!(
        base_depends_other.status,
        StatusCode::OK,
        "{}",
        base_depends_other.text
    );
    assert_eq!(
        base_depends_other.body["depends_on_task_ids"],
        json!([other_id])
    );
    let cycle = patch_task_via(
        &app,
        session.mutation_headers(),
        &other_id,
        json!({"depends_on_task_ids": [base_id]}),
    )
    .await;
    cycle.assert_error(StatusCode::CONFLICT, "conflict");

    // Update clears with explicit null, sets again, and emits task.updated with changed_fields.
    let cleared = patch_task_via(
        &app,
        session.mutation_headers(),
        &dependent_id,
        json!({"depends_on_task_ids": null}),
    )
    .await;
    assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.text);
    assert_eq!(cleared.body["depends_on_task_ids"], json!([]));
    let set_again = patch_task_via(
        &app,
        session.mutation_headers(),
        &dependent_id,
        json!({"depends_on_task_ids": [base_id]}),
    )
    .await;
    assert_eq!(set_again.status, StatusCode::OK, "{}", set_again.text);
    assert_eq!(set_again.body["depends_on_task_ids"], json!([base_id]));
    let updated_event: Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE task_id = $1 AND type = 'task.updated' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(Uuid::parse_str(&dependent_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .expect("task.updated event");
    assert!(
        updated_event["changed_fields"]
            .as_array()
            .expect("changed_fields")
            .iter()
            .any(|field| field == "depends_on_task_ids"),
        "event payload: {updated_event}"
    );
    let audit_metadata: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE target_id = $1 AND action = 'task.updated' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(Uuid::parse_str(&dependent_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .expect("task.updated audit");
    assert!(
        audit_metadata["changed_fields"]
            .as_array()
            .expect("changed_fields")
            .iter()
            .any(|field| field == "depends_on_task_ids"),
        "audit metadata: {audit_metadata}"
    );

    // Direct DB integrity: project mismatch and self-edge are rejected; migration re-applies.
    let mismatched_edge = sqlx::query(
        "INSERT INTO task_dependencies (task_id, depends_on_task_id, project_id) \
         VALUES ($1, $2, $3)",
    )
    .bind(Uuid::parse_str(&dependent_id).unwrap())
    .bind(Uuid::parse_str(&foreign_id).unwrap())
    .bind(project_a)
    .execute(&app.pool)
    .await;
    assert_eq!(
        database_error_code(&mismatched_edge.expect_err("cross-project edge")).as_deref(),
        Some("23514")
    );
    let self_edge = sqlx::query(
        "INSERT INTO task_dependencies (task_id, depends_on_task_id, project_id) \
         VALUES ($1, $1, $2)",
    )
    .bind(Uuid::parse_str(&base_id).unwrap())
    .bind(project_a)
    .execute(&app.pool)
    .await;
    assert_eq!(
        database_error_code(&self_edge.expect_err("self edge")).as_deref(),
        Some("23514")
    );
    let migration_sql = include_str!("../migrations/0027_task_dependencies.sql");
    sqlx::raw_sql(sqlx::AssertSqlSafe(migration_sql.to_owned()))
        .execute(&app.pool)
        .await
        .expect("reapply dependency migration first time");
    sqlx::raw_sql(sqlx::AssertSqlSafe(migration_sql.to_owned()))
        .execute(&app.pool)
        .await
        .expect("reapply dependency migration second time");

    // Soft-deleting a prerequisite through the API removes edges that mention it.
    let delete_base = support::db::with_project_reader(
        &app.pool,
        project_a,
        Uuid::parse_str(&base_id).unwrap(),
        send_json(
            &app,
            Method::DELETE,
            &format!("/api/v1/tasks/{base_id}"),
            session.mutation_headers(),
            None,
        ),
    )
    .await;
    assert_eq!(delete_base.status, StatusCode::OK, "{}", delete_base.text);
    let edges_after_delete: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM task_dependencies \
         WHERE task_id = $1 OR depends_on_task_id = $1",
    )
    .bind(Uuid::parse_str(&base_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .expect("edge count");
    assert_eq!(edges_after_delete, 0);
    let dependent_after_delete = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{dependent_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(dependent_after_delete.status, StatusCode::OK);
    assert_eq!(
        dependent_after_delete.body["depends_on_task_ids"],
        json!([])
    );

    // Hard-deleting a project/task cascades dependency edges (direct rows avoid append-only
    // event/audit foreign keys, which restrict deleting API-created tasks/projects).
    let cascade_project = seed_project(&app.pool, "dep-cascade", owner).await;
    let cascade_a = Uuid::now_v7();
    let cascade_b = Uuid::now_v7();
    for (id, title) in [(cascade_a, "Cascade A"), (cascade_b, "Cascade B")] {
        sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(cascade_project)
            .bind(title)
            .execute(&app.pool)
            .await
            .expect("insert direct task");
    }
    sqlx::query(
        "INSERT INTO task_dependencies (task_id, depends_on_task_id, project_id)          VALUES ($1, $2, $3)",
    )
    .bind(cascade_b)
    .bind(cascade_a)
    .bind(cascade_project)
    .execute(&app.pool)
    .await
    .expect("insert cascade edge");
    sqlx::query("DELETE FROM projects WHERE id = $1")
        .bind(cascade_project)
        .execute(&app.pool)
        .await
        .expect("delete project");
    let edge_count_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM task_dependencies WHERE task_id = $1")
            .bind(cascade_b)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(edge_count_after, 0);

    // Hard-deleting either endpoint entity cascades from tasks as well.
    let cascade_project_two = seed_project(&app.pool, "dep-cascade-task", owner).await;
    let task_a = Uuid::now_v7();
    let task_b = Uuid::now_v7();
    for (id, title) in [(task_a, "Task A"), (task_b, "Task B")] {
        sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(cascade_project_two)
            .bind(title)
            .execute(&app.pool)
            .await
            .expect("insert direct task");
    }
    sqlx::query(
        "INSERT INTO task_dependencies (task_id, depends_on_task_id, project_id)          VALUES ($1, $2, $3)",
    )
    .bind(task_b)
    .bind(task_a)
    .bind(cascade_project_two)
    .execute(&app.pool)
    .await
    .expect("insert task cascade edge");
    sqlx::query("DELETE FROM tasks WHERE id = $1")
        .bind(task_a)
        .execute(&app.pool)
        .await
        .expect("delete prerequisite task");
    let task_edge_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM task_dependencies WHERE task_id = $1")
            .bind(task_b)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(task_edge_count, 0);
    sqlx::query("DELETE FROM projects WHERE id = $1")
        .bind(cascade_project_two)
        .execute(&app.pool)
        .await
        .expect("delete second cascade project");

    drop(app);
    db.cleanup().await.expect("cleanup");
}

async fn finish_and_merge(
    service: &QueueService,
    claimed: &ClaimedCommand,
    project: Uuid,
    now: OffsetDateTime,
) {
    goal_merge::finish_and_merge(
        service,
        claimed,
        project,
        now,
        &"a".repeat(40),
        &"c".repeat(40),
        TaskStatus::Blocked,
    )
    .await;
}

#[tokio::test]
async fn dependent_task_is_not_claimable_until_dependency_is_done_and_cancelled_blocks() {
    Box::pin(check_dependency_claims(false)).await;
}

#[tokio::test]
async fn dependent_resumes_on_its_original_command_after_acceptance_and_readmission() {
    Box::pin(check_dependency_claims(true)).await;
}

async fn check_dependency_claims(with_supervisor: bool) {
    let Some(db) = migrated_test_db_or_skip("p9_task_dependency_claim_gating").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "dep-queue@example.test", "owner").await;
    let project = seed_project(&pool, "dep-queue", owner).await;
    add_membership(&pool, project, owner, "manager", owner).await;
    sqlx::query("UPDATE projects SET review_policy='full_autonomy', verify_command='cargo test' WHERE id=$1")
        .bind(project).execute(&pool).await.unwrap();
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("fixed timestamp");
    let worker_one = seed_worker_at(&pool, "dep-worker-one", now).await;
    let worker_two = seed_worker_at(&pool, "dep-worker-two", now).await;
    let worker_three = seed_worker_at(&pool, "dep-worker-three", now).await;
    let worker_four = seed_worker_at(&pool, "dep-worker-four", now).await;
    let service = QueueService::new(pool.clone());

    let dependency = create_service_task(&service, project, owner, "Dependency", 1, now).await;
    let dependent = service
        .create_task_with_dependencies(
            &CreateTaskInput {
                required_capabilities: Vec::new(),
                team_id: None,
                project_id: project,
                parent_id: None,
                title: "Dependent".to_owned(),
                description: None,
                kind: TaskKind::Implementation,
                priority: 10,
                role_key: None,
                acceptance_criteria: None,
                retry_guidance: None,
                actor: QueueActor::User(owner),
                now,
            },
            &[dependency.id],
        )
        .await
        .expect("create dependent");
    assert_eq!(dependent.depends_on_task_ids, vec![dependency.id]);
    let loaded = service
        .get_task(dependent.id)
        .await
        .expect("load dependent")
        .expect("dependent exists");
    assert_eq!(loaded.depends_on_task_ids, vec![dependency.id]);
    let listed = service
        .list_tasks(&atrium_server::queue::TaskListFilter {
            project_id: project,
            ..atrium_server::queue::TaskListFilter::default()
        })
        .await
        .expect("list tasks");
    let listed_dependent = listed
        .iter()
        .find(|task| task.id == dependent.id)
        .expect("listed dependent");
    assert_eq!(listed_dependent.depends_on_task_ids, vec![dependency.id]);

    // Queue the dependent first with higher priority to prove gating, not ordering, holds it.
    let payload = json!({"request":"preserve through dependency and budget waits"});
    let command = service
        .queue_task(&QueueTaskRequest {
            task_id: dependent.id,
            expected_revision: None,
            payload: Some(payload.clone()),
            priority: Some(10),
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .unwrap()
        .command
        .id;
    queue_task(&service, dependency.id, owner, Some(1), now).await;
    let supervisor = atrium_server::supervisor::SupervisorService::new(pool.clone());
    if with_supervisor {
        supervisor.tick(now).await.unwrap();
        let held: (String, Option<String>) = sqlx::query_as(
            "SELECT status,released_reason FROM budget_reservations WHERE task_id=$1",
        )
        .bind(dependent.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(held, ("released".into(), Some("released".into())));
        queue_task(&service, dependent.id, owner, Some(10), now).await;
        let state: (i64,i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER(WHERE status='active') FROM budget_reservations WHERE task_id=$1"
        ).bind(dependent.id).fetch_one(&pool).await.unwrap();
        assert_eq!(
            state,
            (1, 0),
            "replay must not reserve while a dependency is open"
        );
    }

    let first_claim = service
        .claim_next(&claim_context(worker_one, project, 1, now))
        .await
        .expect("claim")
        .expect("dependency should be claimed");
    assert_eq!(first_claim.command.task_id, Some(dependency.id));
    assert!(first_claim.run.is_some());

    // While the dependency is Running, the queued dependent cannot be claimed by another worker.
    let blocked_claim = service
        .claim_next(&claim_context(worker_two, project, 1, now))
        .await
        .expect("claim while dependency running");
    assert!(
        blocked_claim.is_none(),
        "dependent task was claimed while its dependency was running"
    );
    let dependent_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(dependent.id)
        .fetch_one(&pool)
        .await
        .expect("dependent status");
    assert_eq!(dependent_status, "ready");

    // Completing both commands releases the single programmer's desk.
    finish_and_merge(&service, &first_claim, project, now).await;
    assert!(
        service
            .claim_next(&claim_context(worker_two, project, 1, now))
            .await
            .unwrap()
            .is_none()
    );
    let app = TestApp::with_clock(
        &db,
        1_048_576,
        std::sync::Arc::new(atrium_server::auth::ManualClock::new(now)),
    );
    let token = p2_07_support::create_pat(
        &pool,
        owner,
        &[project],
        &["acceptance:verify"],
        false,
        "verifier",
    )
    .await;
    let (version,revision):(Uuid,i64)=sqlx::query_as("SELECT a.version,t.revision FROM goal_acceptance_plans a JOIN tasks t ON t.id=a.task_id WHERE task_id=$1")
        .bind(dependency.id).fetch_one(&pool).await.unwrap();
    let response=send_json(&app,Method::POST,&format!("/api/v1/tasks/{}/acceptance",dependency.id),p2_07_support::bearer_headers(&token),
        Some(&json!({"version":version,"expected_revision":revision,"build_commit":"c".repeat(40),
        "check_key":"original","observed_at_ms":now.unix_timestamp()*1000,"result":"passed","assertions":1,
        "evidence":format!("sha256:{}","d".repeat(64))}))).await;
    assert_eq!(response.status, 200, "{}", response.text);
    assert_eq!(
        service
            .get_task(dependency.id)
            .await
            .unwrap()
            .unwrap()
            .status,
        TaskStatus::Done
    );

    if with_supervisor {
        // A worker can arrive after acceptance before the next tick.
        // No paid work, cancellation or loss of the original request is allowed.
        assert!(
            service
                .claim_next(&claim_context(worker_two, project, 1, now))
                .await
                .unwrap()
                .is_none()
        );
        let untouched: bool = sqlx::query_scalar(
            "SELECT c.status='queued' AND c.attempt=0 AND c.claimed_at IS NULL
             AND t.status='ready' AND t.attempts_used=0 AND t.queue_epoch=1
             AND NOT EXISTS(SELECT FROM budget_reservations b WHERE b.task_id=t.id AND b.status='active')
             FROM worker_commands c JOIN tasks t ON t.id=c.task_id WHERE c.id=$1",
        ).bind(command).fetch_one(&pool).await.unwrap();
        assert!(untouched);
        // A price change after acceptance can still prevent readmission.
        sqlx::query(
            "UPDATE projects SET settings=jsonb_set(settings,'{ai_budget}',$2) WHERE id=$1",
        )
        .bind(project)
        .bind(json!({
            "agent_input_tokens":40,"agent_output_tokens":20,
            "reviewer_input_tokens":20,"reviewer_output_tokens":10
        }))
        .execute(&pool)
        .await
        .unwrap();
        let limits = BudgetLimitService::new(pool.clone());
        let set_limit = async |tokens| {
            limits
                .replace_limits(
                    project,
                    &ReplaceBudgetLimitsInput {
                        project_limit: BudgetLimit::new(None, tokens),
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
        };
        set_limit(Some(89)).await;
        supervisor.tick(now).await.unwrap();
        assert!(matches!(
            service
                .queue_task(&QueueTaskRequest {
                    task_id: dependent.id,
                    expected_revision: None,
                    payload: None,
                    priority: None,
                    actor: QueueActor::User(owner),
                    now
                })
                .await,
            Err(atrium_server::queue::QueueError::BudgetUnavailable(_))
        ));
        assert!(
            service
                .claim_next(&claim_context(worker_two, project, 1, now))
                .await
                .unwrap()
                .is_none()
        );
        let waiting:bool=sqlx::query_scalar(
            "SELECT c.status='queued' AND c.dependency_deferred_at IS NOT NULL AND c.attempt=0
                AND t.attempts_used=0 AND t.status='ready' AND t.queue_epoch=1
                AND EXISTS(SELECT FROM budget_waits WHERE task_id=t.id AND cleared_at IS NULL)
                AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
             FROM worker_commands c JOIN tasks t ON t.id=c.task_id WHERE c.id=$1"
        ).bind(command).fetch_one(&pool).await.unwrap();
        assert!(waiting);
        set_limit(Some(90)).await;
        supervisor.tick(now).await.unwrap();
        supervisor.tick(now).await.unwrap();
        let reservations: (i64,i64) = sqlx::query_as(
            "SELECT count(*),count(*) FILTER(WHERE status='active') FROM budget_reservations WHERE task_id=$1",
        ).bind(dependent.id).fetch_one(&pool).await.unwrap();
        assert_eq!(reservations, (2, 1));
        let restored:bool=sqlx::query_scalar(
            "SELECT c.status='queued' AND c.dependency_deferred_at IS NULL AND t.queue_epoch=1
               AND NOT EXISTS(SELECT FROM budget_waits WHERE task_id=t.id AND cleared_at IS NULL)
               AND EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active' AND tokens=90)
             FROM worker_commands c JOIN tasks t ON t.id=c.task_id WHERE c.id=$1"
        ).bind(command).fetch_one(&pool).await.unwrap();
        assert!(restored);
        set_limit(None).await;
    }
    let unblocked_claim = service
        .claim_next(&claim_context(worker_two, project, 1, now))
        .await
        .expect("claim after dependency done")
        .expect("dependent should be claimed once dependency is done");
    assert_eq!(unblocked_claim.command.task_id, Some(dependent.id));
    assert_eq!(unblocked_claim.command.id, command);
    assert_eq!(unblocked_claim.command.payload, payload);
    let claimed_dependent = service
        .get_task(dependent.id)
        .await
        .expect("reload dependent")
        .expect("dependent exists");
    assert_eq!(claimed_dependent.depends_on_task_ids, vec![dependency.id]);
    finish_and_merge(&service, &unblocked_claim, project, now).await;

    // Cancelled dependencies never satisfy the gate (old AgentAtrium semantics).
    let cancelled_dependency =
        create_service_task(&service, project, owner, "Cancelled dependency", 1, now).await;
    service
        .cancel_task(&atrium_server::queue::CancelTaskRequest {
            task_id: cancelled_dependency.id,
            expected_revision: None,
            reason: Some("not needed".to_owned()),
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("cancel dependency");
    let blocked_dependent = service
        .create_task_with_dependencies(
            &CreateTaskInput {
                required_capabilities: Vec::new(),
                team_id: None,
                project_id: project,
                parent_id: None,
                title: "Blocked by cancelled".to_owned(),
                description: None,
                kind: TaskKind::Implementation,
                priority: 20,
                role_key: None,
                acceptance_criteria: None,
                retry_guidance: None,
                actor: QueueActor::User(owner),
                now,
            },
            &[cancelled_dependency.id],
        )
        .await
        .expect("create dependent on cancelled");
    queue_task(&service, blocked_dependent.id, owner, Some(20), now).await;
    let cancelled_claim = service
        .claim_next(&claim_context(worker_three, project, 1, now))
        .await
        .expect("claim with cancelled dependency");
    assert!(
        cancelled_claim.is_none(),
        "task whose dependency is cancelled must not be claimable"
    );

    // Soft-deleted prerequisite edge cleanup releases a waiting dependent.
    let deleted_dependency =
        create_service_task(&service, project, owner, "Deleted dependency", 1, now).await;
    let waiting = service
        .create_task_with_dependencies(
            &CreateTaskInput {
                required_capabilities: Vec::new(),
                team_id: None,
                project_id: project,
                parent_id: None,
                title: "Waiting on deleted".to_owned(),
                description: None,
                kind: TaskKind::Implementation,
                priority: 30,
                role_key: None,
                acceptance_criteria: None,
                retry_guidance: None,
                actor: QueueActor::User(owner),
                now,
            },
            &[deleted_dependency.id],
        )
        .await
        .expect("create waiting task");
    queue_task(&service, waiting.id, owner, Some(30), now).await;
    assert!(
        service
            .claim_next(&claim_context(worker_four, project, 1, now))
            .await
            .expect("claim before delete cleanup")
            .is_none()
    );
    // The edge removal matches TaskDeleteService cleanup; simulate it inside a transaction.
    let mut tx = pool.begin().await.expect("tx");
    atrium_server::queue::remove_task_dependency_edges_in_tx(&mut tx, deleted_dependency.id)
        .await
        .expect("remove edges");
    tx.commit().await.expect("commit edge cleanup");
    let released = service
        .claim_next(&claim_context(worker_four, project, 1, now))
        .await
        .expect("claim after edge cleanup")
        .expect("waiting task should be claimable after prerequisite edge cleanup");
    assert_eq!(released.command.task_id, Some(waiting.id));

    // Sanity: the confirmed dependency edge rows persist as expected.
    let edge_rows =
        sqlx::query("SELECT task_id, depends_on_task_id FROM task_dependencies WHERE task_id = $1")
            .bind(dependent.id)
            .fetch_all(&pool)
            .await
            .expect("edges");
    assert_eq!(edge_rows.len(), 1);
    assert_eq!(
        edge_rows[0].get::<Uuid, _>("depends_on_task_id"),
        dependency.id
    );

    drop(service);
    let _ = pool;
    db.cleanup().await.expect("cleanup");
}
