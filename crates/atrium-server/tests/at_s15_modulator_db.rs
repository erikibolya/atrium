//! The real worker executor and queue share a lease-bound, append-only event stream.
use atrium_core::TaskKind;
use atrium_server::queue::{
    ClaimContext, CommandKind, CreateTaskInput, QueueActor, QueueTaskRequest,
};
use sqlx::PgPool;
#[path = "at_s15_support/attempts.rs"]
mod attempts;
mod p7_03_support;
mod support;
#[path = "../../atrium-worker/tests/at_s15_support/mod.rs"]
mod worker_fixture;
use atrium_server::queue::{
    AppendWorkerEventsRequest, EventQuery, QueueConfig, QueueService, WorkerEventInput,
};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

#[tokio::test]
async fn at_s15_scoped_decisions_persist_through_worker_events() {
    let Some(db) = support::db::migrated_test_db_or_skip("at_s15").await else {
        return;
    };
    let pool = db.pool();
    let version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(pool)
        .await
        .unwrap();
    println!("PostgreSQL major {}", version.split('.').next().unwrap());
    let service = QueueService::with_config(
        pool.clone(),
        QueueConfig {
            lease_ttl: Duration::seconds(60),
            recover_expired_before_claim: false,
            ..QueueConfig::default()
        },
    );
    let now = OffsetDateTime::now_utc();
    for (mode, decision, expected) in [
        ("shadow", "wouldHaveFired", 1),
        ("enforce", "acted", 1),
        ("off", "acted", 0),
    ] {
        let worker = insert_worker(pool, &format!("modulator-{mode}"), now).await;
        let (account, project) = seed_project(pool, mode).await;
        let (task, _) = create_ready_task(&service, project, account, "MVP", now).await;
        let claim = service
            .claim_next(&ctx(worker, project, now))
            .await
            .unwrap()
            .unwrap();
        let run = claim.run.unwrap().id;
        let stream = worker_fixture::exercise(
            mode,
            false,
            "programmer",
            "deepseek/deepseek-flash",
            &project.to_string(),
            &run.to_string(),
            decision,
        )
        .await;
        let events = stream
            .into_iter()
            .map(|event| WorkerEventInput {
                worker_seq: event.worker_seq,
                event_type: event.event_type.as_str().into(),
                occurred_at: now,
                payload: event.payload,
            })
            .collect();
        let req = AppendWorkerEventsRequest {
            command_id: claim.command.id,
            worker_id: worker,
            lease_id: claim.lease_id,
            lease_token: claim.lease_token,
            events,
            now,
        };
        service.append_worker_events(&req).await.unwrap();
        assert_eq!(
            service.append_worker_events(&req).await.unwrap().appended,
            0
        );
        let mut query = EventQuery {
            project_id: Some(project),
            run_id: Some(run),
            ..Default::default()
        };
        let stored = service.fetch_events(&query).await.unwrap();
        let guards: Vec<_> = stored
            .iter()
            .filter(|e| e.payload["signal"] == "agent.modulator")
            .collect();
        assert_eq!(guards.len(), expected);
        for e in guards {
            assert_eq!(e.project_id, Some(project));
            assert_eq!(e.run_id, Some(run));
            assert_eq!(e.task_id, Some(task));
            assert_eq!(e.payload["decision"], decision);
            assert_eq!(e.payload["guard"], "anchor");
            assert_eq!(e.payload["mode"], mode);
            assert_eq!(e.payload["profile_version"], 1);
            assert!(!e.payload.to_string().contains("fake-ses"));
        }
        query.project_id = Some(Uuid::now_v7());
        assert_eq!(service.fetch_events(&query).await.unwrap().len(), 0);
        println!("DB verified {mode}: {expected} guard events");
    }
    drop(service);
    db.cleanup().await.unwrap();
}
fn new_id() -> Uuid {
    Uuid::now_v7()
}

async fn seed_project(pool: &PgPool, slug: &str) -> (Uuid, Uuid) {
    let account = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'Event Test User')",
    )
    .bind(account)
    .bind(format!("{slug}@example.test"))
    .execute(pool)
    .await
    .expect("insert account");
    let project = new_id();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, $2, $3, $4)")
        .bind(project)
        .bind(format!("Project {slug}"))
        .bind(slug)
        .bind(account)
        .execute(pool)
        .await
        .expect("insert project");
    (account, project)
}

async fn insert_worker(pool: &PgPool, key: &str, now: OffsetDateTime) -> Uuid {
    let worker = new_id();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, status, last_heartbeat_at) \
         VALUES ($1, $2, 'Event Test Worker', 'idle', $3)",
    )
    .bind(worker)
    .bind(key)
    .bind(now)
    .execute(pool)
    .await
    .expect("insert worker");
    worker
}

async fn create_ready_task(
    service: &QueueService,
    project: Uuid,
    account: Uuid,
    title: &str,
    now: OffsetDateTime,
) -> (Uuid, Uuid) {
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
            role_key: Some("programmer".into()),
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(account),
            now,
        })
        .await
        .expect("create task");
    let queued = service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(serde_json::json!({"prompt": "work"})),
            priority: None,
            actor: QueueActor::User(account),
            now,
        })
        .await
        .expect("queue task");
    (task.id, queued.command.id)
}

fn kinds() -> Vec<CommandKind> {
    vec![CommandKind::RunTask, CommandKind::MergeRun]
}

fn ctx(worker: Uuid, project: Uuid, now: OffsetDateTime) -> ClaimContext {
    ClaimContext {
        worker_id: worker,
        allowed_project_ids: vec![project],
        supported_kinds: kinds(),
        available_slots: 1,
        now,
    }
}
