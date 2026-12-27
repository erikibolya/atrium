//! Worker usability wiring tests: update-job claim/state client + bridge, OpenCode service config
//! wiring, fake runtime capabilities and HTTPS-ready client/uploader configuration.

#![allow(clippy::all, clippy::pedantic, clippy::too_many_lines)]

mod p3_09_support;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use atrium_contracts::ids::WorkerId;
use atrium_contracts::updates::{
    UpdateJobStatus, UpdateJobView, WorkerUpdateJobDispatch, WorkerUpdateStateReport,
    WorkerUpdateStateResponse,
};
use atrium_contracts::worker::CommandKind;
use atrium_worker::client::WorkerClient;
use atrium_worker::config::{
    DATA_DIR_ENV, OPENCODE_ACCEPTED_VERSIONS_ENV, OPENCODE_BIN_ENV, OPENCODE_CONFIG_DIR_ENV,
    OPENCODE_SECRET_ENV_ENV, REPO_ROOT_ENV, RUNTIME_ENV, SERVER_URL_ENV, TMP_ROOT_ENV,
    TOKEN_FILE_ENV, TOOLCHAIN_PATH_ENV, WORKTREE_ROOT_ENV, WorkerConfig, WorkerRuntimeKind,
};
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::runtime::WorkerRuntime;
use atrium_worker::update::bridge::{UpdateJobOutcome, WorkerUpdateBridge};
use atrium_worker::update::install::UnavailableArtifactFetcher;
use atrium_worker::update::policy::{
    FixtureUpdateVerifier, UpdateVerifierConfig, WorkerUpdateConfig,
};
use p3_09_support::{
    EXPECTED_COMMIT, FixtureFetcher, RecordingDrainGate, RecordingRestartRequester, TARGET_VERSION,
    TestEnv, WORKER_TOKEN, fixture_bundle, fixture_trusted_keys, wire_ts,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const WORKER_ID_STR: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d";

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

struct FakeWorkerServer {
    base_url: String,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for FakeWorkerServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn start_fake_worker_server(responses: Vec<(u16, String)>) -> FakeWorkerServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let requests = Arc::new(Mutex::new(Vec::new()));
    let requests_for_task = Arc::clone(&requests);
    let responses = Arc::new(Mutex::new(responses.into_iter()));
    let task = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let recorded = handle_connection(stream, &responses).await;
            if let Ok(mut list) = requests_for_task.lock() {
                list.push(recorded);
            }
        }
    });
    FakeWorkerServer {
        base_url: format!("http://{addr}"),
        requests,
        task,
    }
}

async fn handle_connection(
    mut stream: TcpStream,
    responses: &Arc<Mutex<std::vec::IntoIter<(u16, String)>>>,
) -> RecordedRequest {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let read = stream.read(&mut chunk).await.expect("read");
        if read == 0 {
            panic!("connection closed before headers");
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break index + 4;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = buffer[head_end..].to_vec();
    while body.len() < content_length {
        let read = stream.read(&mut chunk).await.expect("read body");
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    let (status, response_body) = responses
        .lock()
        .expect("responses lock")
        .next()
        .unwrap_or_else(|| {
            (
                500,
                r#"{"error":{"code":"unexpected","message":"no response"}}"#.to_owned(),
            )
        });
    if status == 0 {
        return RecordedRequest {
            method,
            path,
            headers,
            body: String::from_utf8_lossy(&body).into_owned(),
        };
    }
    let reason = match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        401 => "Unauthorized",
        403 => "Forbidden",
        409 => "Conflict",
        _ => "Error",
    };
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response_body}",
        response_body.len()
    );
    stream
        .write_all(response.as_bytes())
        .await
        .expect("write response");
    let _ = stream.flush().await;
    RecordedRequest {
        method,
        path,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

fn job_view_json(
    dispatch: &WorkerUpdateJobDispatch,
    worker_id: WorkerId,
    status: UpdateJobStatus,
) -> String {
    let installed = matches!(
        status,
        UpdateJobStatus::Installed | UpdateJobStatus::Restarted
    );
    let view = UpdateJobView {
        job_id: dispatch.job_id.clone(),
        worker_id,
        status,
        target_version: dispatch.payload.target_version.clone(),
        expected_commit: dispatch.payload.expected_commit.clone(),
        artifact_url: dispatch.payload.artifact_url.clone(),
        sha256: dispatch.payload.sha256.clone(),
        signing_key_id: dispatch.signed_manifest.signing_key_id.clone(),
        restart_policy: dispatch.payload.restart_policy,
        drain_timeout_ms: dispatch.payload.drain_timeout_ms,
        attempt: dispatch.attempt,
        manifest: dispatch.signed_manifest.manifest.clone(),
        requested_by: None,
        installed_version: installed.then(|| dispatch.payload.target_version.clone()),
        drained: installed.then_some(true),
        restart_scheduled: installed.then_some(status == UpdateJobStatus::Restarted),
        last_error_code: (status == UpdateJobStatus::Failed).then(|| "verifier_unavailable".into()),
        last_error_message: (status == UpdateJobStatus::Failed)
            .then(|| "No update signature verifier is configured.".into()),
        drain_deadline_at: (status == UpdateJobStatus::Draining).then(|| wire_ts(1_800_000_160)),
        created_at: wire_ts(1_800_000_000),
        updated_at: wire_ts(1_800_000_100),
        finished_at: status.is_terminal().then(|| wire_ts(1_800_000_100)),
    };
    serde_json::to_string(&WorkerUpdateStateResponse { job: view }).expect("job view json")
}

fn update_config(
    env: &TestEnv,
    trusted: &atrium_contracts::updates::TrustedUpdateKeys,
) -> WorkerUpdateConfig {
    WorkerUpdateConfig {
        update_root: env.data_dir.join("updates"),
        trusted_keys: trusted.clone(),
        restart_mode: atrium_worker::update::policy::RestartMode::ExitForRestart,
        max_artifact_bytes: 10 * 1024 * 1024,
        allow_local_remote: false,
        credential_helper: None,
    }
}

#[tokio::test]
async fn update_bridge_claims_signed_job_reports_lifecycle_and_routes_dispatch() {
    let env = TestEnv::new();
    let worker_id = WorkerId::parse(WORKER_ID_STR).expect("worker id");
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let dispatch = bundle.dispatch.clone();
    let state_view = |status| job_view_json(&dispatch, worker_id, status);
    let claim_body = serde_json::to_string(&atrium_contracts::updates::WorkerUpdateJobResponse {
        job: dispatch.clone(),
    })
    .expect("claim json");
    let server = start_fake_worker_server(vec![
        (200, claim_body),
        (200, state_view(UpdateJobStatus::Verified)),
        (200, state_view(UpdateJobStatus::Draining)),
        (200, state_view(UpdateJobStatus::Installed)),
        (200, state_view(UpdateJobStatus::Restarted)),
    ])
    .await;
    let client = WorkerClient::from_url_and_token(
        &server.base_url,
        atrium_worker::config::SecretToken::new(WORKER_TOKEN),
    )
    .expect("client");
    let config = update_config(&env, &fixture_trusted_keys());
    let verifier = UpdateVerifierConfig::with_verifier(
        fixture_trusted_keys(),
        Arc::new(FixtureUpdateVerifier),
    );
    let fetcher = Arc::new(FixtureFetcher::new(&bundle.artifacts));
    let restart = Arc::new(RecordingRestartRequester::exit_for_restart());
    let bridge = WorkerUpdateBridge::with_verifier(
        config,
        verifier,
        fetcher,
        Arc::new(RecordingDrainGate::drained(0)),
        restart.clone(),
    );
    let outcome = bridge
        .claim_and_execute(&client, worker_id, wire_ts(1_800_000_100))
        .await
        .expect("claim and execute");
    assert_eq!(
        outcome,
        UpdateJobOutcome::Executed {
            job_id: dispatch.job_id.clone(),
            succeeded: true,
            restart_exit_code: Some(75),
        }
    );
    assert!(
        bridge
            .dispatcher()
            .dispatch_for(&dispatch.payload)
            .is_some()
    );

    let requests = server.requests.lock().expect("requests").clone();
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[0].path, "/api/v1/worker/update-jobs/claim");
    let claim_json: serde_json::Value =
        serde_json::from_str(&requests[0].body).expect("claim body");
    assert_eq!(claim_json["worker_id"], WORKER_ID_STR);
    let expected_path = format!("/api/v1/worker/update-jobs/{}/state", dispatch.job_id);
    let mut statuses = Vec::new();
    for request in &requests[1..] {
        assert_eq!(request.path, expected_path);
        assert_eq!(
            request.headers.get("x-atrium-protocol").map(String::as_str),
            Some("1")
        );
        assert_eq!(
            request.headers.get("authorization").map(String::as_str),
            Some(format!("Bearer {WORKER_TOKEN}").as_str())
        );
        let report: WorkerUpdateStateReport =
            serde_json::from_str(&request.body).expect("state report");
        assert_eq!(report.worker_id, worker_id);
        if report.status == UpdateJobStatus::Installed {
            assert_eq!(
                report.restart_scheduled,
                Some(false),
                "restart must wait for the installation receipt"
            );
        }
        statuses.push(report.status);
    }
    assert_eq!(
        statuses,
        vec![
            UpdateJobStatus::Verified,
            UpdateJobStatus::Draining,
            UpdateJobStatus::Installed,
            UpdateJobStatus::Restarted
        ]
    );
}

#[tokio::test]
async fn update_bridge_waits_for_each_committed_authorization_before_install_and_restart() {
    let worker_id = WorkerId::parse(WORKER_ID_STR).unwrap();
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let dispatch = &bundle.dispatch;
    let claim = serde_json::json!({"job":dispatch}).to_string();
    let ok = |status| (200, job_view_json(dispatch, worker_id, status));
    let denied = || {
        (
            403,
            r#"{"error":{"code":"forbidden","message":"Grant withdrawn."}}"#.to_owned(),
        )
    };
    let mut stale = dispatch.clone();
    stale.attempt += 1;
    let mut different = dispatch.clone();
    different.job_id = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e98".to_owned();
    let mut changed = dispatch.clone();
    changed.signed_manifest.manifest.worker.size_bytes += 1;
    let verified = ok(UpdateJobStatus::Verified);
    let draining = ok(UpdateJobStatus::Draining);
    let mut failures = Vec::new();
    for (case, responses, may_install) in [
        ("initial denial", vec![denied()], false),
        ("drain denied", vec![verified.clone(), denied()], false),
        (
            "wrong attempt",
            vec![(
                200,
                job_view_json(&stale, worker_id, UpdateJobStatus::Verified),
            )],
            false,
        ),
        (
            "wrong status",
            vec![verified.clone(), verified.clone()],
            false,
        ),
        (
            "wrong job",
            vec![
                verified.clone(),
                (
                    200,
                    job_view_json(&different, worker_id, UpdateJobStatus::Draining),
                ),
            ],
            false,
        ),
        (
            "changed manifest",
            vec![
                verified.clone(),
                (
                    200,
                    job_view_json(&changed, worker_id, UpdateJobStatus::Draining),
                ),
            ],
            false,
        ),
        (
            "installation not acknowledged",
            vec![verified.clone(), draining.clone(), denied()],
            true,
        ),
        (
            "wrong installed version",
            vec![
                verified.clone(),
                draining.clone(),
                (
                    200,
                    job_view_json(dispatch, worker_id, UpdateJobStatus::Installed).replace(
                        &format!("\"installed_version\":\"{TARGET_VERSION}\""),
                        "\"installed_version\":\"8.0.0\"",
                    ),
                ),
            ],
            true,
        ),
    ] {
        let env = TestEnv::new();
        let config = update_config(&env, &fixture_trusted_keys());
        let (old, _) = p3_09_support::seed_old_release(&config.update_root);
        let expected_requests = responses.len() + 1;
        let server = start_fake_worker_server(
            std::iter::once((200, claim.clone()))
                .chain(responses)
                .collect(),
        )
        .await;
        let client = WorkerClient::from_url_and_token(
            &server.base_url,
            atrium_worker::config::SecretToken::new(WORKER_TOKEN),
        )
        .unwrap();
        let fetcher = Arc::new(FixtureFetcher::new(&bundle.artifacts));
        let restart = Arc::new(RecordingRestartRequester::exit_for_restart());
        let bridge = WorkerUpdateBridge::with_verifier(
            config,
            UpdateVerifierConfig::with_verifier(
                fixture_trusted_keys(),
                Arc::new(FixtureUpdateVerifier),
            ),
            fetcher.clone(),
            Arc::new(RecordingDrainGate::drained(0)),
            restart.clone(),
        );
        let outcome = bridge
            .claim_and_execute(&client, worker_id, wire_ts(1_800_000_100))
            .await;
        let switched = bridge.executor().current_pointer().unwrap().release_id != old;
        let restarted = !restart.plans.lock().unwrap().is_empty();
        let routed = bridge
            .dispatcher()
            .dispatch_for(&dispatch.payload)
            .is_some();
        let requests = server.requests.lock().unwrap().len();
        if outcome.is_ok()
            || restarted
            || routed
            || requests != expected_requests
            || switched != may_install
            || fetcher.calls() != if may_install { 5 } else { 0 }
        {
            failures.push((case, switched, restarted, routed, requests, fetcher.calls()));
        }
    }
    assert!(
        failures.is_empty(),
        "case, swapped, restarted, routed, requests, fetches: {failures:?}"
    );
}

#[tokio::test]
async fn update_bridge_recovers_lost_receipts_without_a_second_swap_or_restart() {
    let worker_id = WorkerId::parse(WORKER_ID_STR).unwrap();
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let dispatch = &bundle.dispatch;
    let claim =
        |value: &WorkerUpdateJobDispatch| (200, serde_json::json!({"job":value}).to_string());
    let statuses = [
        UpdateJobStatus::Verified,
        UpdateJobStatus::Draining,
        UpdateJobStatus::Installed,
        UpdateJobStatus::Restarted,
    ];
    for (lost, status) in statuses.into_iter().enumerate() {
        let env = TestEnv::new();
        let config = update_config(&env, &fixture_trusted_keys());
        let (old, _) = p3_09_support::seed_old_release(&config.update_root);
        let fetcher = Arc::new(FixtureFetcher::new(&bundle.artifacts));
        let restart = Arc::new(RecordingRestartRequester::exit_for_restart());
        let bridge = WorkerUpdateBridge::with_verifier(
            config,
            UpdateVerifierConfig::with_verifier(
                fixture_trusted_keys(),
                Arc::new(FixtureUpdateVerifier),
            ),
            fetcher.clone(),
            Arc::new(RecordingDrainGate::drained(0)),
            restart.clone(),
        );
        let mut responses = vec![claim(dispatch)];
        for &earlier in &statuses[..lost] {
            responses.push((200, job_view_json(dispatch, worker_id, earlier)));
        }
        responses.push((0, String::new())); // read the whole POST, drop its response
        let mut resume = dispatch.clone();
        if !status.is_terminal() {
            resume.status = status;
            resume.attempt += 1;
            responses.push(claim(&resume));
        }
        for &next in &statuses[lost..] {
            responses.push((200, job_view_json(&resume, worker_id, next)));
        }
        let server = start_fake_worker_server(responses).await;
        let client = WorkerClient::from_url_and_token(
            &server.base_url,
            atrium_worker::config::SecretToken::new(WORKER_TOKEN),
        )
        .unwrap();
        let err = bridge
            .claim_and_execute(&client, worker_id, wire_ts(1_800_000_100))
            .await
            .unwrap_err();
        assert!(err.is_retryable() || err == atrium_worker::client::ClientError::Decode);
        assert_eq!(
            restart.plans.lock().unwrap().len(),
            usize::from(status.is_terminal()),
            "{status:?}"
        );
        assert_eq!(
            bridge.executor().current_pointer().unwrap().release_id == old,
            lost < 2,
            "{status:?}"
        );
        assert!(
            bridge
                .dispatcher()
                .dispatch_for(&dispatch.payload)
                .is_none()
        );
        let outcome = bridge
            .claim_and_execute(&client, worker_id, wire_ts(1_800_000_110))
            .await
            .unwrap();
        assert_eq!(
            outcome,
            UpdateJobOutcome::Executed {
                job_id: dispatch.job_id.clone(),
                succeeded: true,
                restart_exit_code: Some(75)
            }
        );
        assert_eq!(fetcher.calls(), 5);
        assert_eq!(restart.plans.lock().unwrap().len(), 1);
        let requests = server.requests.lock().unwrap();
        let expected = if status.is_terminal() { 6 } else { 7 };
        assert_eq!(requests.len(), expected, "{status:?}");
        if status.is_terminal() {
            assert_eq!(requests[4].body, requests[5].body);
        } else {
            for request in &requests[lost + 3..] {
                let body: serde_json::Value = serde_json::from_str(&request.body).unwrap();
                assert_eq!(body["attempt"], 2, "{status:?}");
            }
        }
    }
}

#[tokio::test]
async fn update_bridge_does_not_replace_an_installed_release_that_was_rolled_back_locally() {
    let worker_id = WorkerId::parse(WORKER_ID_STR).unwrap();
    let env = TestEnv::new();
    let config = update_config(&env, &fixture_trusted_keys());
    let (old, _) = p3_09_support::seed_old_release(&config.update_root);
    let mut bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let dispatch = &mut bundle.dispatch;
    dispatch.attempt = 2;
    dispatch.status = UpdateJobStatus::Installed;
    let mut failure: serde_json::Value =
        serde_json::from_str(&job_view_json(dispatch, worker_id, UpdateJobStatus::Failed)).unwrap();
    failure["job"]["last_error_code"] = serde_json::json!("install_conflict");
    failure["job"]["last_error_message"] =
        serde_json::json!("The local release no longer matches the verified update.");
    failure["job"]["installed_version"] = serde_json::json!(TARGET_VERSION);
    failure["job"]["drained"] = serde_json::json!(true);
    failure["job"]["restart_scheduled"] = serde_json::json!(false);
    let server = start_fake_worker_server(vec![
        (200, serde_json::json!({"job":dispatch}).to_string()),
        (200, failure.to_string()),
    ])
    .await;
    let client = WorkerClient::from_url_and_token(
        &server.base_url,
        atrium_worker::config::SecretToken::new(WORKER_TOKEN),
    )
    .unwrap();
    let fetcher = Arc::new(FixtureFetcher::new(&bundle.artifacts));
    let restart = Arc::new(RecordingRestartRequester::exit_for_restart());
    let bridge = WorkerUpdateBridge::with_verifier(
        config,
        UpdateVerifierConfig::with_verifier(
            fixture_trusted_keys(),
            Arc::new(FixtureUpdateVerifier),
        ),
        fetcher.clone(),
        Arc::new(RecordingDrainGate::drained(0)),
        restart.clone(),
    );
    let result = bridge
        .claim_and_execute(&client, worker_id, wire_ts(1_800_000_100))
        .await;
    assert_eq!(bridge.executor().current_pointer().unwrap().release_id, old);
    assert_eq!(fetcher.calls(), 0);
    assert!(restart.plans.lock().unwrap().is_empty());
    assert!(
        bridge
            .dispatcher()
            .dispatch_for(&dispatch.payload)
            .is_none()
    );
    assert!(matches!(
        result,
        Ok(UpdateJobOutcome::Executed {
            succeeded: false,
            restart_exit_code: None,
            ..
        })
    ));
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    let report: WorkerUpdateStateReport = serde_json::from_str(&requests[1].body).unwrap();
    assert_eq!(report.status, UpdateJobStatus::Failed);
    assert_eq!(report.error_code.as_deref(), Some("install_conflict"));
}

#[tokio::test]
async fn update_bridge_replays_the_same_failure_until_the_server_confirms_its_evidence() {
    let worker_id = WorkerId::parse(WORKER_ID_STR).unwrap();
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let dispatch = &bundle.dispatch;
    let mut replies = vec![(200, serde_json::json!({"job":dispatch}).to_string())];
    let correct = job_view_json(dispatch, worker_id, UpdateJobStatus::Failed);
    for (field, wrong) in [
        ("installed_version", serde_json::json!(TARGET_VERSION)),
        ("drained", serde_json::json!(true)),
        ("restart_scheduled", serde_json::json!(true)),
        (
            "last_error_message",
            serde_json::json!("Different failure."),
        ),
        ("last_error_message", serde_json::Value::Null),
    ] {
        let mut response: serde_json::Value = serde_json::from_str(&correct).unwrap();
        response["job"][field] = wrong;
        replies.push((200, response.to_string()));
    }
    replies.push((200, correct));
    let server = start_fake_worker_server(replies).await;
    let client = WorkerClient::from_url_and_token(
        &server.base_url,
        atrium_worker::config::SecretToken::new(WORKER_TOKEN),
    )
    .unwrap();
    let env = TestEnv::new();
    let restart = Arc::new(RecordingRestartRequester::exit_for_restart());
    let bridge = WorkerUpdateBridge::new(
        update_config(&env, &fixture_trusted_keys()),
        Arc::new(UnavailableArtifactFetcher),
        Arc::new(RecordingDrainGate::drained(0)),
        restart.clone(),
    );
    for _ in 0..5 {
        let result = bridge
            .claim_and_execute(&client, worker_id, wire_ts(1_800_000_100))
            .await;
        assert_eq!(result, Err(atrium_worker::client::ClientError::Decode));
        assert!(
            bridge
                .dispatcher()
                .dispatch_for(&dispatch.payload)
                .is_none()
        );
    }
    let result = bridge
        .claim_and_execute(&client, worker_id, wire_ts(1_800_000_100))
        .await;
    assert!(matches!(
        result,
        Ok(UpdateJobOutcome::Executed {
            succeeded: false,
            restart_exit_code: None,
            ..
        })
    ));
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 7);
    assert!(
        requests[1..]
            .iter()
            .all(|r| r.body == requests[1].body && r.path == requests[1].path)
    );
    assert!(bridge.executor().current_pointer().is_none());
    assert!(restart.plans.lock().unwrap().is_empty());
}

#[tokio::test]
async fn update_bridge_production_verifier_fails_closed_and_reports_failed() {
    let env = TestEnv::new();
    let worker_id = WorkerId::parse(WORKER_ID_STR).expect("worker id");
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let dispatch = bundle.dispatch.clone();
    let state_view = job_view_json(&dispatch, worker_id, UpdateJobStatus::Failed);
    let claim_body = serde_json::to_string(&atrium_contracts::updates::WorkerUpdateJobResponse {
        job: dispatch.clone(),
    })
    .expect("claim json");
    let server = start_fake_worker_server(vec![(200, claim_body), (200, state_view)]).await;
    let client = WorkerClient::from_url_and_token(
        &server.base_url,
        atrium_worker::config::SecretToken::new(WORKER_TOKEN),
    )
    .expect("client");
    let config = update_config(&env, &fixture_trusted_keys());
    let bridge = WorkerUpdateBridge::new(
        config,
        Arc::new(UnavailableArtifactFetcher),
        Arc::new(RecordingDrainGate::drained(0)),
        Arc::new(RecordingRestartRequester::handed_off()),
    );
    let outcome = bridge
        .claim_and_execute(&client, worker_id, wire_ts(1_800_000_100))
        .await
        .expect("claim and execute");
    assert_eq!(
        outcome,
        UpdateJobOutcome::Executed {
            job_id: dispatch.job_id.clone(),
            succeeded: false,
            restart_exit_code: None,
        }
    );
    let requests = server.requests.lock().expect("requests").clone();
    assert_eq!(requests.len(), 2);
    let report: WorkerUpdateStateReport =
        serde_json::from_str(&requests[1].body).expect("state report");
    assert_eq!(report.status, UpdateJobStatus::Failed);
    assert_eq!(report.error_code.as_deref(), Some("verifier_unavailable"));
    assert!(
        bridge
            .dispatcher()
            .dispatch_for(&dispatch.payload)
            .is_none()
    );
}

#[tokio::test]
async fn update_client_handles_no_job_and_rejects_invalid_job_id() {
    let server = start_fake_worker_server(vec![(204, String::new())]).await;
    let client = WorkerClient::from_url_and_token(
        &server.base_url,
        atrium_worker::config::SecretToken::new(WORKER_TOKEN),
    )
    .expect("client");
    let worker_id = WorkerId::parse(WORKER_ID_STR).expect("worker id");
    assert_eq!(
        client.claim_update_job(worker_id).await.expect("claim"),
        None
    );
    let report = WorkerUpdateStateReport {
        worker_id,
        attempt: 1,
        status: UpdateJobStatus::Failed,
        installed_version: None,
        drained: None,
        restart_scheduled: None,
        error_code: Some("test".to_owned()),
        error_message: None,
    };
    let error = client
        .report_update_state("../escape", &report)
        .await
        .expect_err("invalid job id");
    assert!(matches!(
        error,
        atrium_worker::client::ClientError::InvalidServerUrl(_)
    ));
}

#[test]
fn worker_services_wire_accepted_versions_secret_env_and_owner_config_and_fake_caps() {
    let env = TestEnv::new();
    let secret_value = "TEST_P207_PROVIDER_SECRET_123";
    let env_map = BTreeMap::from([
        (
            SERVER_URL_ENV.to_owned(),
            "https://atrium.example.test".to_owned(),
        ),
        (
            TOKEN_FILE_ENV.to_owned(),
            env.token_file.to_string_lossy().into_owned(),
        ),
        (
            DATA_DIR_ENV.to_owned(),
            env.data_dir.to_string_lossy().into_owned(),
        ),
        (
            REPO_ROOT_ENV.to_owned(),
            env.repo_root.to_string_lossy().into_owned(),
        ),
        (
            WORKTREE_ROOT_ENV.to_owned(),
            env.worktree_root.to_string_lossy().into_owned(),
        ),
        (
            TMP_ROOT_ENV.to_owned(),
            env.tmp_root.to_string_lossy().into_owned(),
        ),
        (TOOLCHAIN_PATH_ENV.to_owned(), env.toolchain_path_string()),
        (OPENCODE_BIN_ENV.to_owned(), "missing-opencode".to_owned()),
        (
            OPENCODE_CONFIG_DIR_ENV.to_owned(),
            env.root
                .join("missing-owner-config")
                .to_string_lossy()
                .into_owned(),
        ),
        (
            OPENCODE_ACCEPTED_VERSIONS_ENV.to_owned(),
            "2, 2.1, 0.15".to_owned(),
        ),
        (
            OPENCODE_SECRET_ENV_ENV.to_owned(),
            "OPENAI_API_KEY".to_owned(),
        ),
        ("OPENAI_API_KEY".to_owned(), secret_value.to_owned()),
        (RUNTIME_ENV.to_owned(), "fake".to_owned()),
    ]);
    let config = WorkerConfig::from_lookup(|name| env_map.get(name).cloned()).expect("config");
    assert_eq!(config.runtime(), WorkerRuntimeKind::Fake);
    let services =
        atrium_worker::runtime::WorkerServices::build(Arc::new(config)).expect("services");
    let opencode = services.opencode_config();
    assert_eq!(
        opencode.accepted_versions,
        vec!["2".to_owned(), "2.1".to_owned(), "0.15".to_owned()]
    );
    assert!(
        opencode
            .owner_config_dir
            .as_deref()
            .is_some_and(|path| path.ends_with("missing-owner-config"))
    );
    assert_eq!(opencode.process_secret_env.len(), 1);
    assert_eq!(opencode.process_secret_env[0].0, "OPENAI_API_KEY");
    assert_eq!(
        opencode.process_secret_env[0].1.expose_secret(),
        secret_value
    );
    let debug = format!("{opencode:?}");
    assert!(!debug.contains(secret_value));
    assert!(debug.contains("[REDACTED]"));

    let config2 = WorkerConfig::from_lookup(|name| env_map.get(name).cloned()).expect("config2");
    let runtime = WorkerRuntime::new(config2, Arc::new(AtriumExecutor::fake())).expect("runtime");
    assert_eq!(runtime.capabilities().opencode.version, "fake");
    assert!(
        runtime
            .capabilities()
            .toolchains
            .iter()
            .any(|toolchain| toolchain.name == "opencode" && toolchain.version == "fake")
    );
    assert!(
        !runtime
            .capabilities()
            .command_kinds
            .contains(&CommandKind::WorkerUpdate)
    );
}
