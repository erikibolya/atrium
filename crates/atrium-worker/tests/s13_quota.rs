//! Real executor, fake agent and local-only telemetry endpoint.
#[path = "p2_06_worker_support/mod.rs"]
mod support;
use atrium_contracts::worker::{CommandPayload, CommandResultStatus};
use atrium_worker::{
    executor::AtriumExecutor,
    opencode::{FakeRuntime, FakeScript},
    runtime::Cancellation,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use support::*;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::oneshot,
};

async fn capture(
    listener: TcpListener,
    respond: impl Fn(&Value) -> (u16, String),
    mut done: oneshot::Receiver<()>,
) -> Vec<Value> {
    let mut reports = vec![];
    // Keep serving until the executor finishes, including any independent plan review.
    loop {
        let (mut sock, _) = tokio::select! {
            conn = listener.accept() => conn.unwrap(),
            _ = &mut done => break,
        };
        let mut bytes = vec![];
        loop {
            let mut buf = [0; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            assert!(n > 0);
            bytes.extend_from_slice(&buf[..n]);
            if let Some((head, body)) = std::str::from_utf8(&bytes).unwrap().split_once("\r\n\r\n")
            {
                assert!(
                    head.starts_with(&format!("POST /api/v1/worker/commands/{COMMAND_ID}/quota "))
                );
                if let Ok(value) = serde_json::from_str::<Value>(body) {
                    reports.push(value);
                    break;
                }
            }
        }
        let (status, body) = respond(reports.last().unwrap());
        let reply = format!(
            "HTTP/1.1 {status} Response\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        sock.write_all(reply.as_bytes()).await.unwrap();
    }
    reports
}

async fn single_pair(
    done: oneshot::Sender<()>,
    collector: tokio::task::JoinHandle<Vec<Value>>,
) -> Vec<Value> {
    done.send(()).unwrap();
    let reports = tokio::time::timeout(Duration::from_secs(2), collector)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reports.len(), 2, "one immutable subscription pair per run");
    assert_eq!(reports[0]["edge"], "before");
    assert_eq!(reports[1]["edge"], "after");
    reports
}

#[tokio::test]
async fn planning_and_independent_review_ignore_telemetry_outage() {
    for mode in ["plan", "review", "failed"] {
        let env = TestEnv::new("q");
        env.init_repo(PROJECT_ID);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (done, finished) = oneshot::channel();
        let collector = tokio::spawn(capture(listener, |_| (503, String::new()), finished));
        let services = env.services_with_extra_env(&[("ATRIUM_SERVER_URL", &url)]);
        let mut payload = run_task_payload(Some(&verify_ok_command()));
        let mut scripts = if mode == "review" {
            payload.reviewer_model = Some("opencode-go/fixture".into());
            vec![
                FakeScript::success("Implemented")
                    .with_file_edit("src/lib.rs", "pub fn answer() -> u32 {42}\n"),
                FakeScript::success(approve_json()),
            ]
        } else {
            payload.task.role_key = Some("orchestrator".into());
            payload.model = Some("openai/gpt".into());
            if mode == "failed" {
                vec![FakeScript::failed("failure", "prompt failed")]
            } else {
                payload.reviewer_model = payload.model.clone();
                let mut planner = FakeScript::success(plan_json()).with_usage(100, 25, 30);
                planner.model = payload.model.clone();
                vec![
                    planner,
                    FakeScript::success(
                        r#"{"verdict":"approve","summary":"All requested outcomes are covered.","findings":[]}"#,
                    ).with_usage(50, 10, 15),
                ]
            }
        };
        scripts.last_mut().unwrap().model = if mode == "review" {
            payload.reviewer_model.clone()
        } else {
            payload.model.clone()
        };
        let fake = Arc::new(FakeRuntime::with_scripts(scripts));
        let exec = AtriumExecutor::with_runtime(fake.clone());
        let (context, mut rx) = context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let (result, _) = run_context(exec, context, &mut rx).await;
        assert_eq!(
            result.status,
            if mode == "failed" {
                CommandResultStatus::Failed
            } else {
                CommandResultStatus::Succeeded
            },
            "{:?}",
            result.error
        );
        let reports = single_pair(done, collector).await;
        if mode == "plan" {
            assert_eq!(fake.recorded().sessions.len(), 2);
            let usage = result.usage.unwrap();
            assert_eq!(
                (usage.input_tokens, usage.output_tokens, usage.cost_micros),
                (150, 35, 45)
            );
        }
        for r in &reports {
            assert_eq!(r["run_id"], RUN_ID);
            assert_eq!(r["boundary"]["readings"], json!([]));
        }
        assert_eq!(
            reports[0]["boundary"]["status"],
            if mode == "review" {
                "unsupported_version"
            } else {
                "unsupported_provider"
            }
        );
        if mode == "failed" {
            assert_eq!(reports[1]["boundary"]["status"], "interrupted");
        }
        assert_eq!(
            fake.recorded().sessions.last().unwrap().model.as_deref(),
            Some(if mode == "review" {
                "opencode-go/fixture"
            } else {
                "openai/gpt"
            })
        );
    }
}

#[tokio::test]
async fn quota_delivery_only_retries_bounded_explicit_conflicts() {
    for (status, code, retryable, delay) in [
        (409, "lease_lost", true, 1_u64),
        (409, "conflict", false, 1),
        (409, "conflict", true, 0),
        (409, "conflict", true, 500),
        (409, "conflict", true, u64::MAX),
        (403, "forbidden", true, 1),
        (429, "rate_limited", true, 1),
        (503, "conflict", true, 1),
    ] {
        let env = TestEnv::new("q");
        env.init_repo(PROJECT_ID);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (done, finished) = oneshot::channel();
        let collector = tokio::spawn(capture(
            listener,
            move |report| {
                let (status, code, retryable, delay) = if report["edge"] == "before" {
                    (409, "conflict", true, 1)
                } else {
                    (status, code, retryable, delay)
                };
                let body = json!({"error":{"code":code,"retryable":retryable,
                    "details":{"retry_after_ms":delay}}});
                (status, body.to_string())
            },
            finished,
        ));
        let services = env.services_with_extra_env(&[("ATRIUM_SERVER_URL", &url)]);
        let mut payload = run_task_payload(None);
        payload.task.role_key = Some("orchestrator".into());
        payload.model = Some("openai/gpt".into());
        let mut planner = FakeScript::failed("failure", "prompt failed");
        planner.model = payload.model.clone();
        let fake = Arc::new(FakeRuntime::with_scripts(vec![planner]));
        let exec = AtriumExecutor::with_runtime(fake.clone());
        let (context, mut rx) = context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let (result, _) = run_context(exec, context, &mut rx).await;
        assert_eq!(result.status, CommandResultStatus::Failed);
        assert_eq!(fake.recorded().sessions.len(), 1);
        done.send(()).unwrap();
        let reports = collector.await.unwrap();
        assert_eq!(reports.len(), 5, "{status} {code} {retryable} {delay}");
        assert_eq!(reports[0]["edge"], "before");
        assert!(reports[..4].iter().all(|report| report == &reports[0]));
        assert_eq!(reports[4]["edge"], "after");
        assert_eq!(reports[4]["boundary"]["status"], "interrupted");
    }
}

fn plan_json() -> String {
    json!({"schema_version":2,"rules":[],"checks":[{"key":"result","source":"task","initial":"Invoice","expected":"PDF file","test":"Read export","owners":[0]}],"disposition":"work","summary":"Use tests","evidence":"","tasks":[{"role":"programmer","title":"Implement PDF invoice export","description":"Add PDF export with totals and tax lines.","acceptance_criteria":"Tests cover totals and tax lines.","priority":4,"max_attempts":5}]}).to_string()
}

fn prompt_sequence(server: &atrium_worker::opencode::FakeOpenCodeServer) -> Vec<&'static str> {
    server
        .requests()
        .iter()
        .filter_map(|r| {
            if r.path.ends_with("/prompt") {
                Some("prompt")
            } else if r.path.starts_with("/api/experimental/usage/limits?") {
                Some("usage")
            } else {
                None
            }
        })
        .collect()
}

#[tokio::test]
async fn v2_go_observations_bracket_real_planning_and_review_prompts() {
    use atrium_contracts::quota::{Phase, Pool, Report, Role, Status, summarize};
    use atrium_worker::opencode::{
        FakeOpenCodeServer, FakeServerConfig, OpenCodeClient, OpenCodeConfig,
    };
    use atrium_worker::protocol::timestamp_now;
    for role in [Role::Orchestration, Role::Review] {
        let env = TestEnv::new("quota-success");
        env.init_repo(PROJECT_ID);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (done, finished) = oneshot::channel();
        let collector = tokio::spawn(capture(listener, |_| (200, "null".into()), finished));
        let services = env.services_with_extra_env(&[("ATRIUM_SERVER_URL", &url)]);
        let mut payload = run_task_payload(Some(&verify_ok_command()));
        let selector = Some("opencode-go/fixture".to_owned());
        let summary = if role == Role::Orchestration {
            payload.task.role_key = Some("orchestrator".into());
            payload.model = selector.clone();
            // Keep this measurement to a single planning boundary. A blocked plan has no
            // executable work and therefore cannot authorize a second paid session.
            json!({"schema_version":2,"rules":[],"disposition":"blocked","summary":"Need an invoice fixture","evidence":"No invoice fixture available","tasks":[]}).to_string()
        } else {
            payload.reviewer_model = selector.clone();
            approve_json()
        };
        let now = timestamp_now().unix_millis();
        let server = FakeOpenCodeServer::start(FakeServerConfig {
            version: "2.0.1".into(),
            reported_model_provider: "opencode-go".into(),
            reported_model_id: "fixture".into(),
            summary,
            go_usage: Some((12.0, 12.5, now + 3_600_000)),
            ..Default::default()
        })
        .await
        .unwrap();
        let config = OpenCodeConfig::new(server.base_url()).with_accepted_versions(["2"]);
        let executor = AtriumExecutor::with_runtime(Arc::new(OpenCodeClient::new(config).unwrap()));
        let (context, mut rx) = context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let (result, _) = run_context(executor, context, &mut rx).await;
        assert_eq!(
            result.status,
            CommandResultStatus::Succeeded,
            "{:?}",
            result.error
        );
        let sequence = prompt_sequence(&server);
        if role == Role::Review {
            assert_eq!(sequence, ["prompt", "usage", "prompt", "usage"]);
        } else {
            assert_eq!(sequence, ["usage", "prompt", "usage"]);
        }
        let reports = single_pair(done, collector).await;
        let read = |index: usize| serde_json::from_value::<Report>(reports[index].clone()).unwrap();
        let before = read(0);
        let after = read(1);
        for (report, bp) in [(&before, 1200), (&after, 1250)] {
            assert_eq!(report.run_id.to_string(), RUN_ID);
            assert_eq!(report.boundary.status, Status::Available);
            assert_eq!(report.boundary.readings.len(), 3);
            assert!(
                report
                    .boundary
                    .readings
                    .iter()
                    .all(|r| r.used_bp == bp && r.step_bp == 1)
            );
        }
        let phase = Phase {
            project_id: PROJECT_ID.parse().unwrap(),
            task_id: TASK_ID.parse().unwrap(),
            run_id: before.run_id,
            role,
            model: selector,
            pool: Pool::Go,
            created_ms: now,
            finished_ms: None,
            before: Some(before.boundary),
            after: Some(after.boundary),
        };
        let windows = summarize(&[phase], timestamp_now().unix_millis());
        assert_eq!(windows.len(), 3);
        for row in windows {
            assert_eq!(row.samples, 1);
            assert_eq!(
                if role == Role::Review {
                    row.review_bp
                } else {
                    row.orchestration_bp
                },
                Some(50)
            );
        }
    }
}
