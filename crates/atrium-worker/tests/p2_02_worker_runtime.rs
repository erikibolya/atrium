//! P2-02 worker transport/runtime integration tests against a local fake worker-protocol HTTP
//! server and one-shot error servers (no external network, no database).

#![allow(clippy::too_many_lines, clippy::similar_names, clippy::assert_is_empty)]

#[path = "p2_06_worker_support/mod.rs"]
mod task;

include!("p2_02_worker_runtime/fixture.rs");

#[path = "p2_02_worker_runtime/renewal.rs"]
mod renewal;

use atrium_core::{AttemptBudget, FailureReason};
use atrium_worker::client::{ClientError, WorkerClient};
use atrium_worker::config::WorkerRuntimeKind;
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::opencode::{FakeRuntime, FakeScript};
use atrium_worker::runtime::RuntimeError;

fn pinned_run(request: &CommandResultRequest) -> &RunTaskResult {
    let Some(CommandResultPayload::RunTask(result)) = &request.result else {
        panic!("expected pinned run evidence");
    };
    result
}

async fn deny_review(
    status: u16,
    code: &str,
    correction: bool,
) -> (Result<(), RuntimeError>, Option<CommandResultRequest>) {
    deny_review_with(
        vec![FakeReply::error(status, code, "private gate detail")],
        correction,
        code == "lease_lost",
    )
    .await
}

async fn deny_review_with(
    failures: Vec<FakeReply>,
    correction: bool,
    lease_lost: bool,
) -> (Result<(), RuntimeError>, Option<CommandResultRequest>) {
    let server = FakeWorkerServer::start().await;
    let env = task::TestEnv::new("review-authorization");
    let repo = env.init_repo(PROJECT_ID);
    let mut payload = task::run_task_payload(Some(&task::verify_ok_command()));
    let branch = payload.worktree.branch.clone();
    env.fixture_git_ok(&repo, &["checkout", "-b", &branch]);
    let head = env.commit_file(&repo, "change.txt", "prepared\n", "prepared change");
    env.fixture_git_ok(&repo, &["checkout", "dev"]);
    payload.verify_existing_sha = Some(head.clone());
    let mut command = sample_envelope(id_command(1), id_lease(1), 60_000);
    command.payload = CommandPayload::RunTask(payload);
    if lease_lost {
        server.set_result_lease_lost(command.command_id);
    }
    server.push_command(command);
    let expected_failures = failures.len();
    {
        let mut replies = server.state.reviewer_replies.lock().unwrap();
        if correction {
            replies.push_back(None); // Authorize only the first, malformed review.
        }
        replies.extend(failures.into_iter().map(Some));
    }
    let model = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success("**Approve**").with_usage(11, 3, 5),
        FakeScript::success(task::approve_json()).with_usage(20, 7, 9),
    ]));
    let config = env.config_with_extra_env(&[
        (SERVER_URL_ENV, server.base_url()),
        (RUNTIME_ENV, "fake"),
        (CAPACITY_ENV, "1"),
    ]);
    let executor = AtriumExecutor::with_runtime(model.clone());
    let runtime = WorkerRuntime::new(config, Arc::new(executor)).unwrap();
    let shutdown = Cancellation::new();
    let worker = tokio::spawn(runtime.run_with_shutdown(shutdown.clone()));
    // A second claim on a single-slot worker proves delivery (or cancellation) is over.
    assert!(
        server
            .wait_for(Duration::from_secs(90), |state| {
                let requests = state.requests.lock().unwrap();
                worker.is_finished() || requests.iter().filter(|r| r.path == PATH_CLAIM).count() > 1
            })
            .await,
        "timed out waiting for command completion: {:?}",
        server
            .requests()
            .iter()
            .filter(|r| !r.path.ends_with("/heartbeat"))
            .map(|r| &r.path)
            .collect::<Vec<_>>()
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = worker.await.unwrap();
    let requests = server.requests();
    let count = |suffix: &str| requests.iter().filter(|r| r.path.ends_with(suffix)).count();
    let authorized = usize::from(correction);
    assert_eq!(count("?phase=reviewer"), expected_failures + authorized);
    let failed: Vec<_> = requests
        .iter()
        .filter(|r| r.path.ends_with("?phase=reviewer"))
        .skip(authorized)
        .collect();
    // Keep the lease token out of assertion output.
    assert!(failed.iter().all(|r| r.body == failed[0].body));
    for pair in failed.windows(2) {
        assert_eq!(pair[0].path, pair[1].path);
        assert!(
            pair[1].received_at.duration_since(pair[0].received_at) >= Duration::from_millis(20)
        );
    }
    assert_eq!(count("?phase=agent"), 0);
    let recorded = model.recorded();
    assert_eq!(recorded.sessions.len(), authorized);
    assert_eq!(recorded.prompts.len(), authorized);
    assert_eq!(env.head_of(&repo, &branch), head);
    let attempts = server.result_attempts();
    assert!(attempts.len() <= 1);
    let request = attempts.into_iter().next().map(|(_, request)| request);
    if let Some(request) = &request {
        let result = pinned_run(request);
        assert_eq!(result.head_commit.as_ref(), Some(&head));
        assert_eq!(result.verify.as_ref().unwrap().exit_code, Some(0));
        assert!(
            !serde_json::to_string(request)
                .unwrap()
                .contains("private gate detail")
        );
        if correction {
            assert_eq!(request.usage.unwrap().cost_micros, 5);
            let usage = &result.agent.as_ref().unwrap().stats["ai_usage"];
            assert!(usage.get("agent").is_none());
            assert_eq!(usage["reviewer"]["input_tokens"], 11);
            assert_eq!(usage["reviewer"]["tokens_known"], true);
        } else {
            assert!(request.usage.is_none() && result.agent.is_none() && result.reviewer.is_none());
            let diagnostics = &result.failure.as_ref().unwrap().diagnostics;
            assert_eq!(diagnostics["model_session_started"], false);
            assert_eq!(diagnostics["reviewer_attempts"], 0);
        }
    }
    if outcome.is_err() && correction {
        // The rejected credential cannot be used to report the closing quota boundary.
        assert_eq!(count("/quota"), 1);
    }
    (outcome, request)
}

#[tokio::test]
async fn reviewer_authorization_bounds_busy_retries_and_respects_lost_leases() {
    let busy = |delay: u64| {
        FakeReply::json(
            409,
            &json!({
                "error":{"code":"conflict","retryable":true,"details":{"retry_after_ms":delay}}
            }),
        )
    };
    for failures in [vec![busy(20); 4], vec![busy(u64::MAX)]] {
        let (outcome, request) = deny_review_with(failures, false, false).await;
        outcome.unwrap();
        let request = request.unwrap();
        assert_eq!(
            request.error.unwrap().code,
            "phase_authorization_unavailable"
        );
        assert!(request.usage.is_none());
    }
    let lost = FakeReply::error(409, "lease_lost", "private gate detail");
    let (outcome, request) = deny_review_with(vec![busy(20), lost], true, true).await;
    outcome.unwrap();
    let request = request.unwrap();
    assert_eq!(request.status, CommandResultStatus::Cancelled);
    assert_eq!(request.error.unwrap().code, "lease_lost");
    assert_eq!(request.usage.unwrap().cost_micros, 5);
    let denied = FakeReply::error(409, "budget_exhausted", "private gate detail");
    let (outcome, request) = deny_review_with(vec![busy(20), denied], true, false).await;
    outcome.unwrap();
    let request = request.unwrap();
    assert_eq!(request.error.unwrap().code, "review_reservation_invalid");
    assert_eq!(request.usage.unwrap().cost_micros, 5);
    let (outcome, request) = deny_review(409, "conflict", false).await;
    outcome.unwrap();
    assert_eq!(
        request.unwrap().error.unwrap().code,
        "phase_authorization_rejected"
    );
}

#[tokio::test]
async fn reviewer_authorization_requires_a_live_matching_lease_reply() {
    let reply = |lease_id, offset| {
        FakeReply::json(
            200,
            &LeaseExtendResponse {
                lease_id,
                expires_at: Timestamp::from_unix_millis(timestamp_now().unix_millis() + offset)
                    .unwrap(),
            },
        )
    };
    for failure in [
        reply(id_lease(2), 60_000),
        reply(id_lease(1), -1),
        FakeReply::json(200, &json!({})),
        FakeReply::error(429, "rate_limited", "private gate detail"),
    ] {
        let (outcome, request) = deny_review_with(vec![failure], false, false).await;
        outcome.unwrap();
        let request = request.unwrap();
        assert_eq!(
            request.error.unwrap().code,
            "phase_authorization_unavailable"
        );
        assert!(request.usage.is_none());
    }
}

#[tokio::test]
async fn reviewer_authorization_outage_refunds_attempt_and_preserves_pin() {
    let (outcome, request) = deny_review(503, "dependency_unavailable", false).await;
    outcome.unwrap();
    let request = request.unwrap();
    assert_eq!(request.status, CommandResultStatus::Failed);
    let error = request.error.as_ref().unwrap();
    assert_eq!(error.code, "phase_authorization_unavailable");
    assert!(error.retryable);
    assert_eq!(error.details["reservation_gate"], "lease_renewal_failed");
    let failure = pinned_run(&request).failure.as_ref().unwrap();
    let resolution = AttemptBudget::default()
        .claim()
        .unwrap()
        .apply_failure(failure.reason.into(), Some(&failure.message));
    assert!(failure.retryable && resolution.failure_class.is_infrastructure());
    assert_eq!(resolution.budget.agent_attempts, 0);
    assert_eq!(resolution.budget.infrastructure_attempts, 1);
}

#[tokio::test]
async fn reviewer_authorization_outage_on_correction_keeps_first_charge_only() {
    let (outcome, request) = deny_review(503, "dependency_unavailable", true).await;
    outcome.unwrap();
    let request = request.unwrap();
    let result = pinned_run(&request);
    let failure = result.failure.as_ref().unwrap();
    assert_eq!(
        FailureReason::from(failure.reason),
        FailureReason::Infrastructure
    );
    assert_eq!(failure.diagnostics["reviewer_attempts"], 1);
    assert!(result.reviewer.as_ref().unwrap().session_id.is_some());
}

#[tokio::test]
async fn reviewer_authorization_lease_loss_only_delivers_cancelled_usage() {
    let (outcome, request) = deny_review(409, "lease_lost", false).await;
    outcome.unwrap();
    assert!(request.is_none(), "no stale result before any paid session");
    let (outcome, request) = deny_review(409, "lease_lost", true).await;
    outcome.unwrap();
    let request = request.unwrap();
    assert_eq!(request.status, CommandResultStatus::Cancelled);
    assert_eq!(request.error.unwrap().code, "lease_lost");
}

#[tokio::test]
async fn reviewer_authorization_stops_on_worker_auth_or_protocol_rejection() {
    for (status, code) in [
        (401, "invalid_token"),
        (403, "forbidden"),
        (426, "protocol_unsupported"),
    ] {
        let (outcome, request) = deny_review(status, code, status == 403).await;
        if status == 426 {
            assert!(matches!(outcome, Err(RuntimeError::ProtocolUnsupported(_))));
        } else {
            assert!(matches!(outcome, Err(RuntimeError::Auth(_))));
        }
        assert!(request.is_none());
    }
}

#[tokio::test]
async fn reviewer_authorization_explicit_budget_denial_still_blocks() {
    let (outcome, request) = deny_review(409, "budget_exhausted", false).await;
    outcome.unwrap();
    let request = request.unwrap();
    let error = request.error.as_ref().unwrap();
    assert!(!error.retryable);
    assert_eq!(error.code, "review_reservation_invalid");
    let failure = pinned_run(&request).failure.as_ref().unwrap();
    assert_eq!(
        FailureReason::from(failure.reason),
        FailureReason::BudgetExhausted
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn worker_openai_device_flow_survives_restart_without_a_command_or_lost_heartbeats() {
    use std::os::unix::fs::PermissionsExt as _;
    let fixture = RuntimeFixture::new("oauth");
    let binary = fixture.toolchain_dir.join("opencode");
    fs::write(&binary, include_str!("openai/serve.py")).unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    if std::env::var("ATRIUM_TEST_OFFLINE_DEVICE").as_deref() == Ok("1") {
        let issuer = fixture.toolchain_dir.join("issuer");
        fs::create_dir(&issuer).unwrap();
        fs::write(issuer.join("index.ts"), include_str!("openai/issuer.mjs")).unwrap();
    }
    for expected in ["connected", "idle"] {
        let server = FakeWorkerServer::start().await;
        let mut env = fixture.env(server.base_url());
        env.insert(RUNTIME_ENV.into(), "opencode".into());
        env.insert(
            OPENCODE_BIN_ENV.into(),
            binary.to_string_lossy().to_string(),
        );
        env.insert("ATRIUM_WORKER_OPENAI_OAUTH".into(), "1".into());
        let config = WorkerConfig::from_lookup(|k| env.get(k).cloned()).unwrap();
        let runtime =
            WorkerRuntime::new(config, Arc::new(ScriptedHandler::new(success_result()))).unwrap();
        let shutdown = Cancellation::new();
        let signal = shutdown.clone();
        let task = tokio::spawn(async move { runtime.run_with_shutdown(signal).await });
        let seen = server
            .wait_for(Duration::from_secs(22), |s| {
                s.requests.lock().unwrap().iter().any(|r| {
                    r.path.ends_with("/openai")
                        && serde_json::from_str::<Value>(&r.body).unwrap()["state"] == expected
                })
            })
            .await;
        shutdown.cancel(CommandCancelReason::Shutdown);
        task.await.unwrap().unwrap();
        let requests = server.requests();
        let reports: Vec<Value> = requests
            .iter()
            .filter(|r| r.path.ends_with("/openai"))
            .map(|r| serde_json::from_str(&r.body).unwrap())
            .collect();
        assert!(seen);
        assert!(reports.iter().all(|r| r["worker_id"] == WORKER_ID));
        assert!(requests.iter().all(|r| !r.body.contains("renewed")
            && !r.body.contains("\"refresh\"")
            && (r.path.ends_with("/openai") || !r.body.contains("ABCD-1234"))));
        if expected == "connected" {
            assert_eq!(reports[0]["state"], "required");
            assert_eq!(reports[1]["code"], "ABCD-1234");
            assert_eq!(reports[1]["request_id"], REQUEST_ID);
            assert!(reports.last().unwrap()["code"].is_null());
            assert!(
                requests
                    .iter()
                    .filter(|r| r.path.ends_with("/heartbeat"))
                    .count()
                    > 5
            );
        } else {
            assert_eq!(reports[0]["state"], "idle");
        }
        assert!(server.results().is_empty());
        let root = fixture.data_dir.join("openai-login");
        assert_eq!(
            fs::metadata(&root).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert!(root.join("opencode/data/opencode/opencode.db").is_file());
    }
}

#[tokio::test]
async fn registration_requires_an_explicit_model_only_for_managed_login_without_a_default() {
    for (managed, default, required) in [
        (true, None, true),
        (true, Some("acme/design"), false),
        (false, None, false),
    ] {
        let server = FakeWorkerServer::start().await;
        let fixture = RuntimeFixture::new("managed-designer");
        let mut env = fixture.env(server.base_url());
        env.insert(RUNTIME_ENV.into(), "opencode".into());
        if managed {
            env.insert("ATRIUM_WORKER_OPENAI_OAUTH".into(), "1".into());
        }
        if let Some(model) = default {
            env.insert(
                atrium_worker::config::OPENCODE_MODEL_ENV.into(),
                model.into(),
            );
        }
        let config = WorkerConfig::from_lookup(|k| env.get(k).cloned()).unwrap();
        let runtime =
            WorkerRuntime::new(config, Arc::new(ScriptedHandler::new(success_result()))).unwrap();
        let stop = Cancellation::new();
        let signal = stop.clone();
        let task = tokio::spawn(async move { runtime.run_with_shutdown(signal).await });
        let registered = server
            .wait_for(Duration::from_secs(8), |state| {
                state
                    .requests
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|r| r.path.ends_with("/register"))
            })
            .await;
        stop.cancel(CommandCancelReason::Shutdown);
        task.await.unwrap().unwrap();
        assert!(registered);
        let register = server
            .requests()
            .into_iter()
            .find(|r| r.path.ends_with("/register"))
            .unwrap();
        let registration: RegisterRequest = serde_json::from_str(&register.body).unwrap();
        let labels = registration.capabilities.labels;
        assert!(labels.iter().any(|s| s == "design-model-v1"));
        assert_eq!(
            labels.iter().any(|s| s == "explicit-model-required-v1"),
            required
        );
        assert!(!register.body.contains("acme/design"));
        assert!(server.results().is_empty());
    }
}

#[tokio::test]
async fn idle_managed_worker_does_not_report_an_unrelated_local_server_as_its_runtime() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("idle-managed");
    let mut env = fixture.env(server.base_url());
    env.insert(RUNTIME_ENV.to_owned(), "opencode".to_owned());
    env.insert(
        atrium_worker::config::OPENCODE_MODELS_ENV.to_owned(),
        "acme/build, acme/review#high".to_owned(),
    );
    let config = WorkerConfig::from_lookup(|name| env.get(name).cloned()).unwrap();
    let runtime =
        WorkerRuntime::new(config, Arc::new(ScriptedHandler::new(success_result()))).unwrap();
    let shutdown = Cancellation::new();
    let stop = shutdown.clone();
    let task = tokio::spawn(async move { runtime.run_with_shutdown(stop).await });
    // The old fixed-port probe had a 1.5 s timeout per request. Include heartbeats
    // after that deadline even when Windows is slow to reject a closed port.
    let started = tokio::time::Instant::now();
    let seen = server
        .wait_for(Duration::from_secs(8), |state| {
            started.elapsed() > Duration::from_secs(4)
                && state.requests.lock().is_ok_and(|requests| {
                    requests
                        .iter()
                        .filter(|request| request.path.ends_with("/heartbeat"))
                        .count()
                        >= 5
                })
        })
        .await;
    shutdown.cancel(CommandCancelReason::Shutdown);
    task.await.unwrap().unwrap();
    assert!(seen);
    let requests = server.requests();
    let register = requests
        .iter()
        .find(|request| request.path.ends_with("/register"))
        .unwrap();
    let registration: RegisterRequest = serde_json::from_str(&register.body).unwrap();
    assert_eq!(
        registration.capabilities.opencode.models,
        Some(vec!["acme/build".to_owned(), "acme/review#high".to_owned()])
    );
    for request in server
        .requests()
        .iter()
        .filter(|request| request.path.ends_with("/heartbeat"))
    {
        let body: HeartbeatRequest = serde_json::from_str(&request.body).unwrap();
        assert!(
            body.opencode_live.is_none(),
            "no managed server exists between jobs"
        );
    }
}

#[tokio::test]
async fn runtime_registers_heartbeats_claims_renews_events_and_submits_result() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("happy");
    let mut env = fixture.env(server.base_url());
    env.insert(
        atrium_worker::config::OPENCODE_MODELS_ENV.to_owned(),
        "acme/build, acme/review#high".to_owned(),
    );
    let config = WorkerConfig::from_lookup(|name| env.get(name).cloned()).expect("runtime config");
    let command_id = id_command(0x10);
    let lease_id = id_lease(0x10);
    let envelope = sample_envelope(command_id, lease_id, 400);
    server.push_command(envelope.clone());
    server.set_event_failures(1);
    server.set_result_failures(1);
    let handler =
        Arc::new(ScriptedHandler::new(success_result()).with_delay(Duration::from_millis(450)));
    let handler_for_check = Arc::clone(&handler);
    let runtime = WorkerRuntime::new(config, handler).expect("runtime");
    assert_eq!(
        runtime.capabilities().command_kinds,
        CommandKind::P2_KINDS.to_vec()
    );
    assert!(runtime.capabilities_digest().starts_with("sha256:"));
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    assert!(
        server
            .wait_for(Duration::from_secs(8), |state| {
                state
                    .results
                    .lock()
                    .is_ok_and(|results| !results.is_empty())
            })
            .await,
        "worker did not submit result in time; requests: {:?}",
        server
            .requests()
            .iter()
            .map(|request| request.path.as_str())
            .collect::<Vec<_>>()
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(5), runtime_task)
        .await
        .expect("runtime join timeout")
        .expect("runtime task");
    assert!(outcome.is_ok(), "runtime outcome: {outcome:?}");
    assert!(handler_for_check.started.load(Ordering::SeqCst));

    let requests = server.requests();
    assert!(requests.len() >= 5);
    for request in &requests {
        assert_eq!(
            request.authorization(),
            Some(format!("Bearer {FAKE_AGENT_TOKEN}").as_str()),
            "missing/incorrect auth header on {}",
            request.path
        );
        assert_eq!(request.protocol(), Some("1"));
        assert_eq!(request.method, "POST");
    }
    assert!(
        requests
            .iter()
            .any(|request| request.path == "/api/v1/worker/register")
    );
    let heartbeat_count = requests
        .iter()
        .filter(|request| request.path == "/api/v1/worker/heartbeat")
        .count();
    assert!(heartbeat_count >= 1);
    let claim_count = requests
        .iter()
        .filter(|request| request.path == "/api/v1/worker/commands/claim")
        .count();
    assert!(claim_count >= 1);
    let renewals = server.lease_renewals();
    assert!(
        renewals.iter().any(|(renewed, request)| {
            *renewed == lease_id
                && request.worker_id == id_worker()
                && request.lease_token == LEASE_TOKEN
                && request.extend_ms == 400
        }),
        "expected lease renewal for {lease_id}, got {renewals:?}"
    );
    let event_attempts = server.state.event_attempts.load(Ordering::SeqCst);
    assert_eq!(event_attempts, 2, "event batch retried once after 503");
    let batches = server.event_batches();
    assert_eq!(batches.len(), 1);
    let (batch_command_id, batch) = &batches[0];
    assert_eq!(*batch_command_id, command_id);
    assert_eq!(batch.worker_id, id_worker());
    assert_eq!(batch.lease_id, lease_id);
    assert_eq!(batch.lease_token, LEASE_TOKEN);
    let seqs: Vec<u64> = batch.events.iter().map(|event| event.worker_seq).collect();
    assert_eq!(seqs, vec![1, 2, 3]);
    let batch_events_text = serde_json::to_string(&batch.events).expect("batch events json");
    assert!(
        !batch_events_text.contains(LEASE_TOKEN),
        "lease token leaked into event payloads: {batch_events_text}"
    );
    assert!(!batch_events_text.contains(FAKE_AGENT_TOKEN));
    assert!(!batch_events_text.contains("atr_agt_TEST_runtime_secret"));
    assert!(batch_events_text.contains("[REDACTED]"));

    let result_attempts = server.result_attempts();
    assert_eq!(result_attempts.len(), 2, "result retried once after 503");
    assert_eq!(result_attempts[0].1, result_attempts[1].1);
    let results = server.results();
    assert_eq!(results.len(), 1);
    let (result_command_id, request) = &results[0];
    assert_eq!(*result_command_id, command_id);
    assert_eq!(request.worker_id, id_worker());
    assert_eq!(request.lease_id, lease_id);
    assert_eq!(request.lease_token, LEASE_TOKEN);
    assert_eq!(request.idempotency_key, envelope.idempotency_key);
    assert_eq!(request.status, CommandResultStatus::Succeeded);
    assert!(matches!(
        request.result,
        Some(CommandResultPayload::RunTask(_))
    ));
    assert_eq!(request.usage.expect("usage").input_tokens, 3);
    assert!(!format!("{request:?}").contains(FAKE_AGENT_TOKEN));

    let worker_key_path = fixture.data_dir.join("worker_key");
    assert!(worker_key_path.is_file());
    let key_value = fs::read_to_string(&worker_key_path).expect("worker key");
    let register_request = requests
        .iter()
        .find(|request| request.path == "/api/v1/worker/register")
        .expect("register request");
    let parsed_register: RegisterRequest =
        serde_json::from_str(&register_request.body).expect("register body");
    assert_eq!(
        parsed_register.worker_key.as_deref(),
        Some(key_value.trim())
    );
    assert_eq!(parsed_register.name, "atrium-worker");
    assert_eq!(
        parsed_register.capabilities.command_kinds,
        CommandKind::P2_KINDS.to_vec()
    );
    assert_eq!(
        parsed_register.capabilities.opencode.models, None,
        "fake runtime cannot offer real models"
    );
    assert_eq!(parsed_register.capacity.slots, 1);
    assert!(!register_request.body.contains(FAKE_AGENT_TOKEN));
}

#[tokio::test]
async fn partial_ack_replays_batch_and_long_envelope_renews_at_registered_ttl() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("partial");
    server.state.partial_ack.store(true, Ordering::SeqCst);
    server.push_command(sample_envelope(id_command(0x10), id_lease(0x10), 5_400_000));
    let handler = ScriptedHandler::new(success_result()).with_delay(Duration::from_millis(900));
    let runtime = WorkerRuntime::new(fixture.config(server.base_url()), Arc::new(handler)).unwrap();
    let shutdown = Cancellation::new();
    let stop = shutdown.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(stop).await });
    assert!(
        server
            .wait_for(Duration::from_secs(5), |state| {
                state
                    .results
                    .lock()
                    .is_ok_and(|results| !results.is_empty())
            })
            .await
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
    assert_eq!(server.state.event_attempts.load(Ordering::SeqCst), 2);
    let batches = server.event_batches();
    assert_eq!(
        batches[0]
            .1
            .events
            .iter()
            .map(|event| event.worker_seq)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert!(
        server
            .lease_renewals()
            .iter()
            .any(|(_, req)| req.extend_ms == 1_000)
    );
}

#[tokio::test]
async fn runtime_polls_when_no_command_is_available_and_stops_cleanly() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("empty");
    let config = fixture.config(server.base_url());
    let handler = Arc::new(ScriptedHandler::new(success_result()));
    let runtime = WorkerRuntime::new(config, handler).expect("runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });
    // Wait until the runtime has completed at least two empty claim polls (bounded) instead of
    // relying on a fixed wall-clock sleep that can flake under parallel test load.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    loop {
        let claims = server
            .requests()
            .iter()
            .filter(|request| request.path == "/api/v1/worker/commands/claim")
            .count();
        if claims >= 2 || tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(3), runtime_task)
        .await
        .expect("join")
        .expect("task");
    assert!(outcome.is_ok());
    let requests = server.requests();
    let claim_count = requests
        .iter()
        .filter(|request| request.path == "/api/v1/worker/commands/claim")
        .count();
    assert!(
        claim_count >= 2,
        "expected repeated short polls, got {claim_count}"
    );
    assert!(
        claim_count < 50,
        "poll loop must sleep between empty claims"
    );
    assert!(server.results().is_empty());
    assert!(server.event_batches().is_empty());
    assert!(server.lease_renewals().is_empty());
    assert!(
        requests
            .iter()
            .filter(|request| request.path == "/api/v1/worker/heartbeat")
            .count()
            >= 1
    );
}

#[tokio::test]
async fn heartbeat_outage_during_implementation_and_result_handoff_keeps_lease_and_submits_once() {
    let outage_started = std::time::Instant::now();
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("heartbeat-outage");
    let config = fixture.config(server.base_url());
    let command_id = id_command(0x18);
    let lease_id = id_lease(0x18);
    server.push_command(sample_envelope(command_id, lease_id, 400));
    // Simulate a heartbeat connection outage while implementation and result handoff continue.
    server.set_heartbeat_override(FakeReply::error(
        503,
        "dependency_unavailable",
        "Heartbeat endpoint unavailable.",
    ));
    server.set_result_failures(1);
    let handler =
        Arc::new(ScriptedHandler::new(success_result()).with_delay(Duration::from_millis(450)));
    let captured = Arc::clone(&handler.captured);
    let runtime = WorkerRuntime::new(config, handler).expect("runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    assert!(
        server
            .wait_for(Duration::from_secs(5), |state| {
                state
                    .results
                    .lock()
                    .is_ok_and(|results| results.iter().any(|(id, _)| *id == command_id))
            })
            .await,
        "worker did not submit the result during the heartbeat outage"
    );
    let implementation_and_handoff_ms =
        u64::try_from(outage_started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let requests = server.requests();
    assert!(
        requests
            .iter()
            .filter(|request| request.path == "/api/v1/worker/heartbeat")
            .count()
            >= 1,
        "heartbeat outage was not exercised"
    );
    assert!(
        server
            .lease_renewals()
            .iter()
            .any(|(renewed, _)| *renewed == lease_id),
        "lease renewal must continue independently of heartbeat failures"
    );
    let attempts = server
        .result_attempts()
        .iter()
        .filter(|(id, _)| *id == command_id)
        .count();
    assert_eq!(
        attempts, 2,
        "connection loss retried the result submission idempotently"
    );
    assert_eq!(server.results().len(), 1);
    let captured = captured.lock().expect("captured").clone();
    assert!(
        captured
            .iter()
            .all(|cancellation| !cancellation.is_cancelled()),
        "heartbeat outage must not be treated as a task failure or lease loss"
    );
    let heartbeat_requests = requests
        .iter()
        .filter(|request| request.path == "/api/v1/worker/heartbeat")
        .count();
    eprintln!(
        "measured worker heartbeat outage recovery: implementation_plus_handoff_ms={implementation_and_handoff_ms}, heartbeat_requests={heartbeat_requests}, lease_renewals={}, result_attempts={attempts}",
        server.lease_renewals().len()
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(3), runtime_task)
        .await
        .expect("join")
        .expect("task");
    assert!(
        outcome.is_ok(),
        "heartbeat outage must not be fatal: {outcome:?}"
    );
}

#[tokio::test]
async fn lease_loss_cancels_handler_frees_slot_and_never_submits_stale_result() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("leaseloss");
    let config = fixture.config(server.base_url());
    let command_one = id_command(0x20);
    let lease_one = id_lease(0x20);
    let command_two = id_command(0x21);
    let lease_two = id_lease(0x21);
    server.push_command(sample_envelope(command_one, lease_one, 100));
    server.push_command(sample_envelope(command_two, lease_two, 400));
    server.set_lease_lost(lease_one);
    let handler = Arc::new(ScriptedHandler::new(success_result()).wait_for_cancel_on(command_one));
    let captured = Arc::clone(&handler.captured);
    let runtime = WorkerRuntime::new(config, handler).expect("runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    assert!(
        server
            .wait_for(Duration::from_secs(5), |state| {
                state.results.lock().is_ok_and(|results| {
                    results
                        .iter()
                        .any(|(command_id, _)| *command_id == command_two)
                })
            })
            .await,
        "worker did not continue to second command after lease loss"
    );
    let results = server.results();
    // The handler raced cancellation and returned a success payload carrying AI usage. It must
    // never be delivered as a stale success, but its usage-bearing cancelled downgrade is
    // delivered once so actual consumption is preserved.
    let first = results
        .iter()
        .find(|(command_id, _)| *command_id == command_one)
        .expect("usage-bearing cancelled result for command_one");
    assert_eq!(first.1.status, CommandResultStatus::Cancelled);
    assert_eq!(
        first.1.error.as_ref().map(|error| error.code.as_str()),
        Some("lease_lost")
    );
    assert_eq!(
        first.1.usage.as_ref().map(|usage| (
            usage.input_tokens,
            usage.output_tokens,
            usage.cost_micros
        )),
        Some((3, 4, 5))
    );
    assert!(first.1.result.is_some());
    assert_eq!(
        server
            .result_attempts()
            .iter()
            .filter(|(command_id, _)| *command_id == command_one)
            .count(),
        1,
        "late downgraded usage result must be delivered exactly once"
    );
    assert_eq!(results.len(), 2);
    assert!(results.iter().any(|(command_id, request)| {
        *command_id == command_two && request.status == CommandResultStatus::Succeeded
    }));
    assert!(
        results
            .iter()
            .all(|(command_id, request)| *command_id != command_one
                || request.status == CommandResultStatus::Cancelled)
    );
    let captured = captured.lock().expect("captured").clone();
    assert!(
        captured
            .iter()
            .any(|cancellation| cancellation.is_cancelled()
                && cancellation.reason() == Some(CommandCancelReason::LeaseLost)),
        "expected a handler cancellation token fired with LeaseLost"
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(3), runtime_task)
        .await
        .expect("join")
        .expect("task");
    assert!(outcome.is_ok(), "lease loss must not be fatal: {outcome:?}");
}

#[tokio::test]
async fn pinned_lease_loss_allows_reviewer_abort_stats_and_reap_before_returning_usage() {
    struct SlowReviewer;
    impl CommandHandler for SlowReviewer {
        fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
            Box::pin(async move {
                context.cancellation.cancelled().await;
                // An unresponsive reviewer can consume two seconds each for abort,
                // final stats and process termination before the checkout is safe.
                tokio::time::sleep(Duration::from_secs(6)).await;
                success_result()
            })
        }
    }
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("slow-pin-drain");
    let lease = id_lease(0x2b);
    let mut command = sample_envelope(id_command(0x2b), lease, 120);
    let CommandPayload::RunTask(task) = &mut command.payload else {
        unreachable!()
    };
    task.verify_existing_sha = Some("a".repeat(40));
    server.push_command(command);
    server.set_lease_lost(lease);
    let runtime =
        WorkerRuntime::new(fixture.config(server.base_url()), Arc::new(SlowReviewer)).unwrap();
    let shutdown = Cancellation::new();
    let stop = shutdown.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(stop).await });
    assert!(
        server
            .wait_for(Duration::from_secs(12), |s| {
                s.results.lock().is_ok_and(|v| !v.is_empty())
            })
            .await,
        "worker dropped a cooperative pinned handler during reviewer shutdown"
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
    let results = server.results();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].1.status, CommandResultStatus::Cancelled);
    assert_eq!(results[0].1.usage.as_ref().unwrap().cost_micros, 5);
}

struct CancelledUsageHandler;

impl CommandHandler for CancelledUsageHandler {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        Box::pin(async move {
            context.cancellation.cancelled().await;
            let mut result = success_result();
            result.status = atrium_contracts::worker::CommandResultStatus::Cancelled;
            result.error = Some(atrium_contracts::worker::CommandError::new(
                "lease_lost",
                atrium_contracts::domain::ProtocolFailureClass::Infrastructure,
                false,
                "Command was cancelled because the lease was lost.",
            ));
            result
        })
    }
}

#[tokio::test]
async fn revocation_interrupts_cancelled_usage_backoff_without_another_delivery() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("cancelled-revocation");
    let command = id_command(0x2a);
    let lease = id_lease(0x2a);
    server.push_command(sample_envelope(command, lease, 120));
    server.set_lease_lost(lease);
    server.set_result_failures(1);
    server.state.result_retry_ms.store(30_000, Ordering::SeqCst);
    let runtime = WorkerRuntime::new(
        fixture.config(server.base_url()),
        Arc::new(CancelledUsageHandler),
    )
    .unwrap();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(Cancellation::new()).await });
    assert!(
        server
            .wait_for(Duration::from_secs(8), |state| {
                state
                    .result_attempts
                    .lock()
                    .is_ok_and(|attempts| !attempts.is_empty())
            })
            .await
    );
    server.state.heartbeat_revoked.store(true, Ordering::SeqCst);
    let error = tokio::time::timeout(Duration::from_secs(5), worker)
        .await
        .expect("revocation must interrupt Retry-After")
        .unwrap()
        .unwrap_err();
    assert!(matches!(
        error,
        atrium_worker::runtime::RuntimeError::Revoked
    ));
    assert_eq!(server.result_attempts().len(), 1);
    assert!(server.results().is_empty());
}

#[tokio::test]
async fn cancelled_usage_honours_server_backoff_through_repeated_outages() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("cancelled-backoff");
    let command = id_command(0x29);
    let lease = id_lease(0x29);
    server.push_command(sample_envelope(command, lease, 120));
    server.set_lease_lost(lease);
    server.set_result_failures(2);
    let runtime = WorkerRuntime::new(
        fixture.config(server.base_url()),
        Arc::new(CancelledUsageHandler),
    )
    .unwrap();
    let shutdown = Cancellation::new();
    let stop = shutdown.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(stop).await });
    assert!(
        server
            .wait_for(Duration::from_secs(8), |state| {
                state
                    .results
                    .lock()
                    .is_ok_and(|results| !results.is_empty())
            })
            .await
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
    let attempts = server.result_attempts();
    assert_eq!(attempts.len(), 3);
    assert_eq!(server.results().len(), 1);
    assert_eq!(attempts[0].1.status, CommandResultStatus::Cancelled);
    assert_eq!(attempts[0].1.usage.as_ref().unwrap().cost_micros, 5);
    assert!(attempts.iter().all(|attempt| attempt == &attempts[0]));
    let times: Vec<_> = server
        .requests()
        .iter()
        .filter(|request| request.path.ends_with("/result"))
        .map(|request| request.received_at)
        .collect();
    assert_eq!(times.len(), 3);
    for pair in times.windows(2) {
        assert!(
            pair[1].duration_since(pair[0]) >= Duration::from_millis(375),
            "cancelled usage skipped the server's 375 ms retry interval: {times:?}"
        );
    }
}

#[tokio::test]
async fn cancelled_handler_usage_is_delivered_once_after_lease_loss() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("cancellusage");
    let config = fixture.config(server.base_url());
    let command_one = id_command(0x28);
    let lease_one = id_lease(0x28);
    server.push_command(sample_envelope(command_one, lease_one, 120));
    server.set_lease_lost(lease_one);
    let handler = Arc::new(CancelledUsageHandler);
    let runtime = WorkerRuntime::new(config, handler).expect("runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    assert!(
        server
            .wait_for(Duration::from_secs(5), |state| {
                state
                    .results
                    .lock()
                    .is_ok_and(|results| results.iter().any(|(id, _)| *id == command_one))
            })
            .await,
        "cancelled handler usage result was not delivered"
    );
    let results = server.results();
    assert_eq!(results.len(), 1);
    let (_, request) = &results[0];
    assert_eq!(
        request.status,
        atrium_contracts::worker::CommandResultStatus::Cancelled
    );
    assert_eq!(
        request.usage.as_ref().map(|usage| (
            usage.input_tokens,
            usage.output_tokens,
            usage.cost_micros
        )),
        Some((3, 4, 5))
    );
    assert!(request.result.is_some());
    assert_eq!(
        server
            .result_attempts()
            .iter()
            .filter(|(id, _)| *id == command_one)
            .count(),
        1,
        "late cancelled usage delivery must not be retried after acceptance"
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(3), runtime_task)
        .await
        .expect("join")
        .expect("task");
    assert!(outcome.is_ok(), "lease loss must not be fatal: {outcome:?}");
}

#[tokio::test]
async fn stale_result_lease_lost_is_not_fatal_and_not_retried() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("staleresult");
    let config = fixture.config(server.base_url());
    let command_one = id_command(0x30);
    let lease_one = id_lease(0x30);
    let command_two = id_command(0x31);
    let lease_two = id_lease(0x31);
    server.push_command(sample_envelope(command_one, lease_one, 2_000));
    server.set_result_lease_lost(command_one);
    let handler = Arc::new(ScriptedHandler::new(success_result()));
    let runtime = WorkerRuntime::new(config, handler).expect("runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    assert!(
        server
            .wait_for(Duration::from_secs(5), |state| {
                state.result_attempts.lock().is_ok_and(|attempts| {
                    attempts
                        .iter()
                        .any(|(command_id, _)| *command_id == command_one)
                })
            })
            .await
    );
    // Push a second command after the stale result rejection; runtime must remain alive.
    server.push_command(sample_envelope(command_two, lease_two, 2_000));
    assert!(
        server
            .wait_for(Duration::from_secs(5), |state| {
                state.results.lock().is_ok_and(|results| {
                    results
                        .iter()
                        .any(|(command_id, _)| *command_id == command_two)
                })
            })
            .await
    );
    let attempts_one = server
        .result_attempts()
        .iter()
        .filter(|(command_id, _)| *command_id == command_one)
        .count();
    assert_eq!(attempts_one, 1, "lease_lost result must not be retried");
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(3), runtime_task)
        .await
        .expect("join")
        .expect("task");
    assert!(outcome.is_ok());
}

#[tokio::test]
async fn graceful_shutdown_delivers_cancelled_usage_once_without_stale_success() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("shutdown-usage");
    let config = fixture.config(server.base_url());
    let command_one = id_command(0x40);
    let lease_one = id_lease(0x40);
    server.push_command(sample_envelope(command_one, lease_one, 2_000));
    // First idempotent delivery attempt fails transiently; graceful shutdown must still retry and
    // preserve accumulated usage once instead of dropping it or delivering a stale success.
    server.set_result_failures(1);
    let handler = Arc::new(ScriptedHandler::new(success_result()).wait_for_cancel_on(command_one));
    let started = Arc::clone(&handler.started);
    let captured = Arc::clone(&handler.captured);
    let runtime = WorkerRuntime::new(config, handler).expect("runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while !started.load(Ordering::SeqCst) && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(started.load(Ordering::SeqCst), "handler did not start");
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(3), runtime_task)
        .await
        .expect("join")
        .expect("task");
    assert!(
        outcome.is_ok(),
        "graceful shutdown should succeed: {outcome:?}"
    );
    let results = server.results();
    assert_eq!(
        results.len(),
        1,
        "usage result must be accepted exactly once"
    );
    let (result_command, request) = &results[0];
    assert_eq!(*result_command, command_one);
    assert_eq!(
        request.status,
        CommandResultStatus::Cancelled,
        "handler raced shutdown returning success; runtime must downgrade it, never stale success"
    );
    assert_eq!(
        request.error.as_ref().map(|error| error.code.as_str()),
        Some("cancelled")
    );
    assert_eq!(
        request.usage.as_ref().map(|usage| (
            usage.input_tokens,
            usage.output_tokens,
            usage.cost_micros
        )),
        Some((3, 4, 5)),
        "accumulated agent/reviewer usage must survive graceful shutdown"
    );
    assert!(
        request.result.is_some(),
        "cancelled usage payload preserved"
    );
    assert_eq!(
        server
            .result_attempts()
            .iter()
            .filter(|(id, _)| *id == command_one)
            .count(),
        2,
        "transient failure retried once during shutdown grace, then accepted once"
    );
    let delivery_times: Vec<_> = server
        .requests()
        .iter()
        .filter(|request| request.path.ends_with("/result"))
        .map(|request| request.received_at)
        .collect();
    assert_eq!(delivery_times.len(), 2);
    assert!(delivery_times[1].duration_since(delivery_times[0]) >= Duration::from_millis(375));
    assert!(results.iter().all(|(_, request)| {
        request.status != CommandResultStatus::Succeeded
            && request.status != CommandResultStatus::Failed
    }));
    let captured = captured.lock().expect("captured").clone();
    assert!(
        captured.iter().any(|cancellation| {
            cancellation.is_cancelled()
                && cancellation.reason() == Some(CommandCancelReason::Shutdown)
        }),
        "expected a handler cancellation token fired with Shutdown"
    );
}

#[tokio::test]
async fn graceful_shutdown_without_usage_skips_result() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("shutdown-empty");
    let config = fixture.config(server.base_url());
    let command_one = id_command(0x41);
    let lease_one = id_lease(0x41);
    server.push_command(sample_envelope(command_one, lease_one, 2_000));
    let mut cancelled = success_result();
    cancelled.status = CommandResultStatus::Cancelled;
    cancelled.result = None;
    cancelled.usage = None;
    cancelled.error = Some(atrium_contracts::worker::CommandError::new(
        "cancelled",
        atrium_contracts::domain::ProtocolFailureClass::Infrastructure,
        false,
        "Command was cancelled by worker shutdown.",
    ));
    let handler = Arc::new(ScriptedHandler::new(cancelled).wait_for_cancel_on(command_one));
    let started = Arc::clone(&handler.started);
    let runtime = WorkerRuntime::new(config, handler).expect("runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while !started.load(Ordering::SeqCst) && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(started.load(Ordering::SeqCst), "handler did not start");
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(3), runtime_task)
        .await
        .expect("join")
        .expect("task");
    assert!(outcome.is_ok(), "graceful shutdown error: {outcome:?}");
    assert!(
        server.results().is_empty(),
        "shutdown without reported AI usage must not fabricate or submit a result"
    );
}

#[tokio::test]
async fn register_protocol_mismatch_and_revoked_worker_stop_cleanly() {
    let server = FakeWorkerServer::start().await;
    server.set_register_override(FakeReply::error(
        426,
        "protocol_unsupported",
        "Unsupported worker protocol version.",
    ));
    let fixture = RuntimeFixture::new("protocol");
    let config = fixture.config(server.base_url());
    let runtime = WorkerRuntime::new(config, Arc::new(ScriptedHandler::new(success_result())))
        .expect("runtime");
    let outcome = tokio::time::timeout(
        Duration::from_secs(3),
        runtime.run_with_shutdown(Cancellation::new()),
    )
    .await
    .expect("timeout")
    .expect_err("protocol mismatch must fail");
    assert!(matches!(
        outcome,
        atrium_worker::runtime::RuntimeError::ProtocolUnsupported(_)
    ));
    let error_text = format!("{outcome} {outcome:?}");
    assert!(!error_text.contains(FAKE_AGENT_TOKEN));

    let server = FakeWorkerServer::start().await;
    server.set_register_override(FakeReply::error(401, "invalid_token", "Invalid token."));
    let fixture = RuntimeFixture::new("auth");
    let config = fixture.config(server.base_url());
    let runtime = WorkerRuntime::new(config, Arc::new(ScriptedHandler::new(success_result())))
        .expect("runtime");
    let outcome = tokio::time::timeout(
        Duration::from_secs(3),
        runtime.run_with_shutdown(Cancellation::new()),
    )
    .await
    .expect("timeout")
    .expect_err("auth failure must fail");
    assert!(matches!(
        outcome,
        atrium_worker::runtime::RuntimeError::Auth(_)
    ));

    // Heartbeat revoked=true stops the runtime with a typed error.
    let server = FakeWorkerServer::start().await;
    server.state.heartbeat_revoked.store(true, Ordering::SeqCst);
    let fixture = RuntimeFixture::new("revoked");
    let config = fixture.config(server.base_url());
    let runtime = WorkerRuntime::new(config, Arc::new(ScriptedHandler::new(success_result())))
        .expect("runtime");
    let outcome = tokio::time::timeout(
        Duration::from_secs(3),
        runtime.run_with_shutdown(Cancellation::new()),
    )
    .await
    .expect("timeout")
    .expect_err("revoked worker must stop");
    assert!(matches!(
        outcome,
        atrium_worker::runtime::RuntimeError::Revoked
    ));
}

fn latest_heartbeat_load(state: &FakeState) -> Option<(u32, Option<u32>, Option<u32>)> {
    let requests = state.requests.lock().ok()?;
    requests
        .iter()
        .rev()
        .find(|request| request.path == "/api/v1/worker/heartbeat")
        .and_then(|request| serde_json::from_str::<HeartbeatRequest>(&request.body).ok())
        .map(|heartbeat| {
            (
                heartbeat.load.capacity_slots,
                heartbeat.load.recommended_capacity_slots,
                heartbeat.load.build_capacity_slots,
            )
        })
}

#[tokio::test]
async fn runtime_applies_live_capacity_overrides_without_restart_and_enforces_claim_capacity() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("capacity-live");
    let profile = atrium_worker::capacity::HardwareProfile {
        logical_cores: 16,
        physical_cores: Some(3),
        total_ram_bytes: 64 * 1024 * 1024 * 1024,
        available_ram_bytes: Some(64 * 1024 * 1024 * 1024),
    };
    let mut env = fixture.env(server.base_url());
    env.insert(CAPACITY_ENV.to_owned(), "2".to_owned());
    let config =
        WorkerConfig::from_lookup_with_hardware_profile(|name| env.get(name).cloned(), profile)
            .expect("runtime config");
    assert_eq!(config.recommended_capacity(), 4);
    assert_eq!(config.capacity(), 2);
    // Registration response carries desired overrides: capacity lowered to 1 and build raised to 3.
    // Heartbeats keep carrying the same persisted server overrides until changed.
    server.set_register_capacity_overrides(Some(1), Some(3));
    server.set_heartbeat_capacity_overrides(Some(1), Some(3));
    for index in 0..4_u8 {
        let command_id = id_command(0x40 + index);
        let lease_id = id_lease(0x40 + index);
        server.push_command(sample_envelope(command_id, lease_id, 2_000));
    }
    let handler =
        Arc::new(ScriptedHandler::new(success_result()).with_delay(Duration::from_millis(450)));
    let runtime = WorkerRuntime::new(config, handler).expect("runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    // Register override applied immediately: first heartbeat reports capacity 1, recommended 4,
    // build capacity 3.
    assert!(
        server
            .wait_for(Duration::from_secs(3), |state| {
                latest_heartbeat_load(state) == Some((1, Some(4), Some(3)))
            })
            .await,
        "register capacity/build override must apply on startup: {:?}",
        latest_heartbeat_load(&server.state)
    );
    // Only one command may be claimed while effective capacity is 1.
    assert!(
        server
            .wait_for(Duration::from_secs(2), |state| {
                state
                    .commands
                    .lock()
                    .is_ok_and(|commands| commands.len() == 3)
            })
            .await,
        "requests={:?}",
        server
            .requests()
            .iter()
            .map(|request| request.path.clone())
            .collect::<Vec<_>>()
    );
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(
        server
            .state
            .commands
            .lock()
            .is_ok_and(|commands| commands.len() == 3),
        "capacity 1 must not claim more than one active command"
    );

    // Raise capacity via heartbeat override: new slots become available immediately.
    server.set_heartbeat_capacity_overrides(Some(3), Some(2));
    assert!(
        server
            .wait_for(Duration::from_secs(3), |state| {
                latest_heartbeat_load(state) == Some((3, Some(4), Some(2)))
            })
            .await
    );
    assert!(
        server
            .wait_for(Duration::from_secs(3), |state| {
                state
                    .commands
                    .lock()
                    .is_ok_and(|commands| commands.len() == 1)
            })
            .await,
        "raising capacity must add claim slots while commands are active"
    );

    // Lower capacity below the active run count: active runs continue, no new claims start.
    server.set_heartbeat_capacity_overrides(Some(1), Some(1));
    assert!(
        server
            .wait_for(Duration::from_secs(3), |state| {
                latest_heartbeat_load(state) == Some((1, Some(4), Some(1)))
            })
            .await
    );
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert!(
        server
            .state
            .commands
            .lock()
            .is_ok_and(|commands| commands.len() == 1),
        "lowered capacity must hold the remaining command while active runs finish"
    );

    // Once active runs finish, the remaining command is claimed under the lowered capacity.
    assert!(
        server
            .wait_for(Duration::from_secs(5), |state| {
                state.results.lock().is_ok_and(|results| results.len() == 4)
            })
            .await,
        "expected all four commands to complete; results={}",
        server.results().len()
    );

    // An override above the hardware recommendation is clamped to the recommendation.
    server.set_heartbeat_capacity_overrides(Some(99), None);
    assert!(
        server
            .wait_for(Duration::from_secs(3), |state| {
                latest_heartbeat_load(state) == Some((4, Some(4), Some(2)))
            })
            .await,
        "override above recommendation must clamp to 4 and clear build override to baseline"
    );

    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(3), runtime_task)
        .await
        .expect("join")
        .expect("task");
    assert!(outcome.is_ok(), "runtime stopped cleanly: {outcome:?}");
    assert_eq!(server.results().len(), 4);
    assert!(!server.requests().iter().any(|request| {
        request
            .body
            .contains("atr_agt_TEST_p202_runtime_token_0001")
    }));
}

#[tokio::test]
async fn disk_guard_reclaims_only_stale_unlocked_cargo_scratch() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("scratch");
    let scratch = fixture.tmp_root.join("tmp/opencode");
    let old = SystemTime::now() - Duration::from_hours(48);
    let mut guard = None;
    for name in [
        "finished_target",
        "active_target",
        "recent_target",
        "db_target",
        "profile",
    ] {
        let root = scratch.join(name);
        let debug = root.join("debug");
        fs::create_dir_all(debug.join("build")).unwrap();
        fs::create_dir_all(debug.join("incremental")).unwrap();
        fs::write(debug.join("build/library.rlib"), b"cache").unwrap();
        fs::write(debug.join("incremental/state.bin"), b"cache").unwrap();
        fs::write(root.join("note"), b"keep").unwrap();
        fs::write(root.join(".rustc_info.json"), b"{}").unwrap();
        if name != "db_target" {
            fs::write(
                root.join("CACHEDIR.TAG"),
                b"Signature: 8a477f597d28d172789f06886806bc55\n",
            )
            .unwrap();
        }
        let lock = fs::File::create(debug.join(".cargo-lock")).unwrap();
        if name != "recent_target" {
            lock.set_modified(old).unwrap();
            for path in [
                root.join(".rustc_info.json"),
                debug.join("build/library.rlib"),
                debug.join("incremental/state.bin"),
            ] {
                fs::OpenOptions::new()
                    .write(true)
                    .open(path)
                    .unwrap()
                    .set_modified(old)
                    .unwrap();
            }
        }
        if name == "active_target" {
            lock.lock().unwrap();
            guard = Some(lock);
        }
    }
    let runtime = WorkerRuntime::new(
        fixture.config(server.base_url()),
        Arc::new(ScriptedHandler::new(success_result())),
    )
    .unwrap();
    let shutdown = Cancellation::new();
    let stop = shutdown.clone();
    let task = tokio::spawn(async move { runtime.run_with_shutdown(stop).await });
    assert!(
        server
            .wait_for(Duration::from_secs(5), |s| !s
                .requests
                .lock()
                .unwrap()
                .is_empty())
            .await
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    assert!(task.await.unwrap().is_ok());
    drop(guard);
    let finished = scratch.join("finished_target");
    assert!(!finished.join("debug/build").exists());
    assert!(!finished.join("debug/incremental").exists());
    assert_eq!(fs::read(finished.join("note")).unwrap(), b"keep");
    for name in ["active_target", "recent_target", "db_target", "profile"] {
        assert!(
            scratch
                .join(name)
                .join("debug/build/library.rlib")
                .is_file(),
            "{name}"
        );
    }
}

#[tokio::test]
async fn runtime_startup_cleans_stale_run_targets_and_orphaned_executor_dirs() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("startup-cleanup");
    let run_dir = fixture
        .worktree_root
        .join("project-1")
        .join("task-task-1")
        .join("run-run-1");
    fs::create_dir_all(run_dir.join("target/debug")).expect("run target");
    fs::create_dir_all(run_dir.join("src")).expect("run source");
    fs::write(run_dir.join("target/debug/output.bin"), "artifact").expect("target file");
    fs::write(run_dir.join("src/lib.rs"), "pub fn keep() {}\n").expect("source file");
    let preserved_dir = fixture
        .worktree_root
        .join("project-1")
        .join("task-task-1")
        .join("preserved-run-run-0");
    fs::create_dir_all(preserved_dir.join("target")).expect("preserved target");
    fs::write(preserved_dir.join("target/out.bin"), "artifact").expect("preserved file");
    fs::write(preserved_dir.join("dirty.txt"), "keep dirty").expect("dirty file");
    let executor_dir = fixture.tmp_root.join("executor").join("agent-run-orphan");
    fs::create_dir_all(executor_dir.join("nested")).expect("executor dir");
    fs::write(executor_dir.join("nested/file"), "tmp").expect("executor file");

    let config = fixture.config(server.base_url());
    let runtime = WorkerRuntime::new(config, Arc::new(ScriptedHandler::new(success_result())))
        .expect("runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });
    assert!(
        server
            .wait_for(Duration::from_secs(3), |state| {
                state.requests.lock().is_ok_and(|requests| {
                    requests
                        .iter()
                        .any(|request| request.path == "/api/v1/worker/register")
                })
            })
            .await
    );
    assert!(!run_dir.join("target").exists(), "stale run target removed");
    assert!(run_dir.join("src/lib.rs").is_file(), "source preserved");
    assert!(
        !preserved_dir.join("target").exists(),
        "stale preserved-run target removed"
    );
    assert!(
        preserved_dir.join("dirty.txt").is_file(),
        "dirty file preserved"
    );
    assert!(!executor_dir.exists(), "orphaned executor tmp dir removed");
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(3), runtime_task)
        .await
        .expect("join")
        .expect("task");
    assert!(outcome.is_ok(), "{outcome:?}");
}

async fn one_shot_server(
    status: u16,
    body: String,
    extra_headers: Vec<(&'static str, String)>,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = listener.local_addr().expect("addr");
    let handle = tokio::spawn(async move {
        if let Ok((mut stream, _)) = listener.accept().await {
            let mut buffer = [0u8; 8192];
            let _ = stream.read(&mut buffer).await;
            let mut head = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
                status,
                reason_phrase(status),
                body.len()
            );
            for (name, value) in extra_headers {
                let _ = write!(head, "{name}: {value}\r\n");
            }
            head.push_str("\r\n");
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(body.as_bytes()).await;
            let _ = stream.flush().await;
        }
    });
    (format!("http://127.0.0.1:{}", address.port()), handle)
}

fn sample_heartbeat_request() -> HeartbeatRequest {
    HeartbeatRequest {
        disk: None,
        opencode_live: None,
        worker_id: id_worker(),
        status: WorkerRuntimeStatus::Idle,
        active_leases: Vec::new(),
        load: WorkerLoad {
            used_slots: 0,
            capacity_slots: 1,
            recommended_capacity_slots: None,
            build_capacity_slots: None,
        },
        version: "0.1.0".to_owned(),
        build_commit: "abc".to_owned(),
        capabilities_digest: "sha256:fixture".to_owned(),
        capabilities: None,
    }
}

fn sample_client(server_url: &str, token: &str) -> WorkerClient {
    WorkerClient::from_url_and_token(server_url, atrium_worker::config::SecretToken::new(token))
        .expect("client")
        .with_limits(
            Duration::from_secs(1),
            Duration::from_secs(1),
            16 * 1024,
            64 * 1024,
        )
}

#[tokio::test]
async fn proxy_timeout_retries_but_typed_missing_command_stays_permanent() {
    for (status, body, retry) in [
        (404, "404 page not found", true),
        (408, "Request Timeout", true),
        (
            404,
            r#"{"error":{"code":"not_found","retryable":false}}"#,
            false,
        ),
    ] {
        let headers = if retry {
            vec![]
        } else {
            vec![("Retry-After", "1".into())]
        };
        let (url, handle) = one_shot_server(status, body.into(), headers).await;
        let error = sample_client(&url, FAKE_AGENT_TOKEN)
            .heartbeat(&sample_heartbeat_request())
            .await
            .expect_err("proxy/API response");
        assert_eq!(error.is_retryable(), retry, "{status} {body}");
        handle.await.expect("server");
    }
}

#[tokio::test]
async fn cancelling_a_backpressured_emit_does_not_consume_a_sequence() {
    let (events, mut rx) = atrium_worker::runtime::EventSink::channel(
        atrium_core::redaction::RedactionConfig::default(),
    );
    for _ in 0..rx.max_capacity() {
        events.emit_log("info", "fill").await;
    }
    assert!(
        tokio::time::timeout(
            Duration::from_millis(10),
            events.emit_log("info", "cancelled")
        )
        .await
        .is_err()
    );
    rx.recv().await.expect("make room");
    events.emit_log("info", "next").await;
    drop(events);
    let mut expected = 2;
    while let Some(event) = rx.recv().await {
        assert_eq!(event.worker_seq, expected);
        expected += 1;
    }
}

#[tokio::test]
async fn client_maps_typed_errors_retry_after_and_redacts_secrets() {
    let token = "atr_agt_TEST_client_error_token_0001";
    let heartbeat = sample_heartbeat_request();

    // 426 protocol mismatch.
    let (url, handle) = one_shot_server(
        426,
        json!({"error":{"code":"protocol_unsupported","message":"Unsupported protocol.","request_id":REQUEST_ID,"retryable":false}}).to_string(),
        Vec::new(),
    )
    .await;
    let client = sample_client(&url, token);
    let error = client.heartbeat(&heartbeat).await.expect_err("426");
    assert!(matches!(
        error,
        ClientError::ProtocolUnsupported { status: 426, .. }
    ));
    assert!(error.is_protocol_unsupported());
    assert!(!format!("{error} {error:?} {client:?}").contains(token));
    handle.await.expect("handle");

    // 409 lease lost.
    let (url, handle) = one_shot_server(
        409,
        json!({"error":{"code":"lease_lost","message":"Lease is no longer active.","request_id":REQUEST_ID,"retryable":false}}).to_string(),
        Vec::new(),
    )
    .await;
    let error = sample_client(&url, token)
        .heartbeat(&heartbeat)
        .await
        .expect_err("409");
    assert!(matches!(error, ClientError::LeaseLost { .. }));
    assert!(error.is_lease_lost());
    assert!(!error.is_retryable());
    handle.await.expect("handle");

    // 429 rate limited honors details.retry_after_ms.
    let (url, handle) = one_shot_server(
        429,
        json!({"error":{"code":"rate_limited","message":"Too many requests.","request_id":REQUEST_ID,"retryable":true,"details":{"retry_after_ms":1500}}}).to_string(),
        vec![("Retry-After", "2".to_owned())],
    )
    .await;
    let error = sample_client(&url, token)
        .heartbeat(&heartbeat)
        .await
        .expect_err("429");
    assert_eq!(error.retry_after_ms(), Some(1500));
    assert!(error.is_retryable());
    assert!(matches!(
        error,
        ClientError::RateLimited {
            retry_after_ms: 1500
        }
    ));
    handle.await.expect("handle");

    // 401 auth failure with a secret-like message is redacted.
    let (url, handle) = one_shot_server(
        401,
        json!({"error":{"code":"invalid_token","message":"bad token atr_agt_TEST_leaked_message_0001","request_id":REQUEST_ID,"retryable":false}}).to_string(),
        Vec::new(),
    )
    .await;
    let client = sample_client(&url, token);
    let error = client.heartbeat(&heartbeat).await.expect_err("401");
    assert!(error.is_auth_failure());
    let rendered = format!("{error} {error:?} {client:?}");
    assert!(!rendered.contains(token));
    assert!(!rendered.contains("atr_agt_TEST_leaked_message_0001"));
    handle.await.expect("handle");

    // 503 retryable with retry hint.
    let (url, handle) = one_shot_server(
        503,
        json!({"error":{"code":"dependency_unavailable","message":"Try again.","request_id":REQUEST_ID,"retryable":true,"details":{"retry_after_ms":250}}}).to_string(),
        vec![("Retry-After", "1".to_owned())],
    )
    .await;
    let error = sample_client(&url, token)
        .heartbeat(&heartbeat)
        .await
        .expect_err("503");
    assert!(error.is_retryable());
    assert_eq!(error.retry_after_ms(), Some(250));
    assert!(matches!(error, ClientError::Api { status: 503, .. }));
    handle.await.expect("handle");

    // Oversized response body is rejected without echoing body content.
    let large_body = format!("{{\"padding\":\"{}\"}}", "X".repeat(4096));
    let (url, handle) = one_shot_server(200, large_body, Vec::new()).await;
    let client = sample_client(&url, token).with_limits(
        Duration::from_secs(1),
        Duration::from_secs(1),
        16 * 1024,
        128,
    );
    let error = client.heartbeat(&heartbeat).await.expect_err("too large");
    assert!(matches!(error, ClientError::Transport { .. }));
    assert!(!format!("{error}").contains("XXXX"));
    handle.await.expect("handle");
}

#[tokio::test]
async fn client_claim_204_and_connection_failures_are_typed() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = listener.local_addr().expect("addr");
    let handle = tokio::spawn(async move {
        if let Ok((mut stream, _)) = listener.accept().await {
            let mut buffer = [0u8; 4096];
            let _ = stream.read(&mut buffer).await;
            let response =
                "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(response.as_bytes()).await;
        }
    });
    let client = sample_client(
        &format!("http://127.0.0.1:{}", address.port()),
        FAKE_AGENT_TOKEN,
    );
    let claim = ClaimRequest {
        worker_id: id_worker(),
        available_slots: 1,
        supported_kinds: CommandKind::P2_KINDS.to_vec(),
        wait_ms: 0,
    };
    assert_eq!(client.claim(&claim).await.expect("204"), None);
    handle.await.expect("handle");

    // Connection refused is a typed transport error (no URL credentials).
    let closed_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let closed_addr = closed_listener.local_addr().expect("addr");
    drop(closed_listener);
    let client = sample_client(
        &format!("http://127.0.0.1:{}", closed_addr.port()),
        FAKE_AGENT_TOKEN,
    );
    let error = client.claim(&claim).await.expect_err("refused");
    assert!(matches!(error, ClientError::Transport { .. }));
    assert!(!error.to_string().contains(FAKE_AGENT_TOKEN));
}

#[tokio::test]
async fn worker_runtime_uses_fake_runtime_config_and_never_logs_token() {
    // Sanity check public config/runtime seam used by P2-06/CI fake runtime mode.
    let fixture = RuntimeFixture::new("fakeruntime");
    let config = fixture.config("http://127.0.0.1:9");
    assert_eq!(config.runtime(), WorkerRuntimeKind::Fake);
    let debug = format!("{config:?}");
    assert!(!debug.contains(FAKE_AGENT_TOKEN));
    let client = WorkerClient::new(&config).expect("client");
    let debug = format!("{client:?}");
    assert!(!debug.contains(FAKE_AGENT_TOKEN));
    let _: Value = serde_json::to_value(config.runtime().as_str()).expect("value");
}
