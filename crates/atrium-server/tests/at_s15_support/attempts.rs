//! Compare identical executor failures through the authenticated in-process HTTP router.
use super::p7_03_support::{TestApp, bearer_headers, create_agent_token, send_json};
use super::worker_fixture::fixture;
use super::{create_ready_task, ctx, insert_worker, seed_project, support};
use atrium_contracts::ids::{ProjectId, RunId, TaskId};
use atrium_contracts::worker::{CommandPayload, CommandResultStatus, WorkerRunEvent};
use atrium_server::queue::{ClaimedCommand, EventQuery, QueueService};
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::opencode::{FakeRuntime, FakeScript, OpenCodeError};
use atrium_worker::runtime::{Cancellation, CommandExecutionResult};
use axum::http::{HeaderValue, Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{sync::Arc, time::Duration};
use time::OffsetDateTime;
use uuid::Uuid;

async fn counts(pool: &PgPool, task: Uuid) -> (i32, i32) {
    sqlx::query_as("SELECT attempts_used, infra_attempts FROM tasks WHERE id=$1")
        .bind(task)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn execute(
    project: Uuid,
    task: Uuid,
    run: Uuid,
    mode: &str,
    timeout: bool,
) -> (CommandExecutionResult, Vec<WorkerRunEvent>) {
    let env = fixture::TestEnv::new("attempts");
    env.init_repo(&project.to_string());
    let setting = if mode == "lost" { "enforce" } else { mode };
    let services = env.services_with_extra_env(&[("ATRIUM_WORKER_MODULATOR", setting)]);
    let mut payload = fixture::run_task_payload(Some(&fixture::verify_ok_command()));
    payload.model = Some("deepseek/deepseek-flash".into());
    payload.worktree.branch = format!("atrium/task-{task}");
    payload.worktree.worktree_key = format!("{project}/task-{task}/run-{run}");
    let (mut context, mut rx) = fixture::context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let command = Arc::make_mut(&mut context.command);
    command.project_id = ProjectId::from_uuid(project);
    command.task_id = Some(TaskId::from_uuid(task));
    command.run_id = Some(RunId::from_uuid(run));
    let mut script = FakeScript::failed("ProviderError", "rejected");
    script.model = Some("deepseek/deepseek-flash".into());
    if timeout {
        script.stream_error = Some(OpenCodeError::timeout(
            "event stream",
            Duration::from_secs(1),
        ));
    }
    if mode != "lost" {
        let decision = if mode == "shadow" {
            "wouldHaveFired"
        } else {
            "acted"
        };
        script.modulator_rpc = Some(
            json!({"output":{
                "run":run,"sessionID":"fake-ses-1","rows":[
                    {"seq":1,"guard":"build","mode":setting,"version":1,"decision":decision}
                ]
            }})
            .to_string(),
        );
    }
    let runtime = Arc::new(FakeRuntime::new(script).with_version("2.5.1"));
    let (result, events) = fixture::run_context(
        AtriumExecutor::with_runtime(runtime.clone()),
        context,
        &mut rx,
    )
    .await;
    assert_eq!(runtime.recorded().prompts.len(), 1);
    assert_eq!(result.status, CommandResultStatus::Failed);
    assert_eq!(
        result.error.as_ref().unwrap().code,
        if timeout {
            "opencode_timeout"
        } else {
            "opencode_failed"
        }
    );
    (result, events)
}

async fn post(app: &TestApp, auth: &str, claim: &ClaimedCommand, path: &str, mut body: Value) {
    let mut headers = bearer_headers(auth);
    headers.insert("x-atrium-protocol", HeaderValue::from_static("1"));
    body["worker_id"] = json!(claim.command.worker_id.unwrap());
    body["lease_id"] = json!(claim.lease_id);
    body["lease_token"] = json!(claim.lease_token);
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/worker/commands/{}/{path}", claim.command.id),
        headers,
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{path}");
}

#[tokio::test]
async fn http_result_accounts_for_one_attempt_even_when_modulator_rpc_is_lost() {
    let Some(db) = support::db::migrated_test_db_or_skip("s15_attempts").await else {
        return;
    };
    let now = OffsetDateTime::now_utc();
    let app = TestApp::new(&db, now);
    let pool = db.pool();
    let service = QueueService::new(pool.clone());
    for timeout in [false, true] {
        let mut baseline = None;
        for mode in ["off", "shadow", "enforce", "lost"] {
            let key = format!("s15-{mode}-{timeout}");
            let worker = insert_worker(pool, &key, now).await;
            let (account, project) = seed_project(pool, &key).await;
            let (auth, _) = create_agent_token(
                pool,
                account,
                &[project],
                &["worker:events", "worker:result"],
                Some(worker),
            )
            .await;
            let (task, _) = create_ready_task(&service, project, account, "Attempts", now).await;
            let before = counts(pool, task).await;
            assert_eq!(before, (0, 0));
            let claim = service
                .claim_next(&ctx(worker, project, now))
                .await
                .unwrap()
                .unwrap();
            let run = claim.run.as_ref().unwrap().id;
            let reserved = counts(pool, task).await;
            assert_eq!(reserved, (1, 0));
            let (execution, events) = execute(project, task, run, mode, timeout).await;
            post(&app, &auth, &claim, "events", json!({"events":events})).await;
            assert_eq!(counts(pool, task).await, reserved);
            let stored = service
                .fetch_events(&EventQuery {
                    project_id: Some(project),
                    run_id: Some(run),
                    ..Default::default()
                })
                .await
                .unwrap();
            let guards = stored
                .iter()
                .filter(|e| e.payload["signal"] == "agent.modulator")
                .count();
            assert_eq!(guards, usize::from(matches!(mode, "shadow" | "enforce")));
            let stamp = atrium_worker::protocol::timestamp_now();
            let body = json!({
                "status":execution.status,"error":execution.error,"result":execution.result,
                "usage":execution.usage,"artifacts":execution.artifacts,
                "idempotency_key":claim.command.idempotency_key,"started_at":stamp,"finished_at":stamp
            });
            post(&app, &auth, &claim, "result", body.clone()).await;
            let after = counts(pool, task).await;
            assert_eq!(after, if timeout { (0, 1) } else { (1, 0) });
            assert_eq!(*baseline.get_or_insert(after), after);
            post(&app, &auth, &claim, "result", body).await;
            assert_eq!(counts(pool, task).await, after);
            println!(
                "{mode} timeout={timeout} guards={guards} attempts {before:?} -> {reserved:?} -> {after:?}"
            );
        }
    }
    drop(service);
    drop(app);
    db.cleanup().await.unwrap();
}
