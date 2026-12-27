//! Real worker registration, update polling, state delivery and restart exit
//! against Axum and PostgreSQL. All release bytes and keys are fixtures.
mod p3_09_support;
mod support;

use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use atrium_contracts::ids::Sha256Hash;
use atrium_contracts::updates::{SignedUpdateManifest, TrustedUpdateKeys, fixture_sign_manifest};
use atrium_worker::config::{
    CAPACITY_ENV, DATA_DIR_ENV, POLL_INTERVAL_ENV, RUNTIME_ENV, SERVER_URL_ENV, TOKEN_FILE_ENV,
    TOOLCHAIN_PATH_ENV, WORKER_KEY_FILE_NAME, WorkerConfig,
};
use atrium_worker::runtime::{
    Cancellation, RuntimeError, UnavailableExecutorHandler, WorkerRuntime,
};
use atrium_worker::update::{
    CheckoutSyncPolicy, FixtureUpdateVerifier, ImmediateDrainGate, RestartMode, RestartOutcome,
    RestartPlan, RestartRequester, UpdateArtifactFetcher, UpdateFailure, UpdateVerifierConfig,
    WorkerUpdateBridge, WorkerUpdateConfig,
};
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::Request;
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use p3_09_support::{
    TARGET_VERSION, TestApp, create_worker_agent_token, fixture_key, fixture_manifest, login,
    seed_account, seed_project, seed_worker, send, send_json,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use support::db::migrated_test_db_or_skip;
use uuid::Uuid;

const KEY: &str = "p309-local-worker";

fn signed_bundle() -> SignedUpdateManifest {
    let mut manifest = fixture_manifest("worker-handoff");
    // The local fetch adapter uses the fixture URL bytes as the file.
    let set = |url: &str, hash: &mut Sha256Hash, size: &mut u64| {
        *hash = Sha256Hash::parse(&format!("sha256:{:x}", Sha256::digest(url))).unwrap();
        *size = url.len() as u64;
    };
    let file = &mut manifest.worker;
    set(&file.artifact_url, &mut file.sha256, &mut file.size_bytes);
    for file in &mut manifest.renderers {
        set(&file.artifact_url, &mut file.sha256, &mut file.size_bytes);
    }
    for file in &mut manifest.dependencies {
        set(&file.artifact_url, &mut file.sha256, &mut file.size_bytes);
    }
    SignedUpdateManifest {
        signing_key_id: fixture_key().key_id,
        signature: fixture_sign_manifest(&fixture_key(), &manifest).unwrap(),
        manifest,
    }
}

#[derive(Default)]
struct Delivery {
    downloads: AtomicUsize,
    restarts: AtomicUsize,
    claims: AtomicUsize,
    reports: AtomicUsize,
    other_work: AtomicUsize,
    replays: AtomicUsize,
    run_heartbeats: AtomicUsize,
    terminal: Mutex<Option<Bytes>>,
    withdraw: Option<sqlx::PgPool>,
}

impl UpdateArtifactFetcher for Delivery {
    fn fetch(&self, url: &str, cap: u64) -> Result<Vec<u8>, UpdateFailure> {
        assert!(url.starts_with("https://updates.atrium.invalid/") && url.len() as u64 <= cap);
        assert_eq!(self.reports.load(Ordering::SeqCst), 2);
        self.downloads.fetch_add(1, Ordering::SeqCst);
        Ok(url.as_bytes().to_vec())
    }
}

impl RestartRequester for Delivery {
    fn request_restart(&self, plan: &RestartPlan) -> Result<RestartOutcome, UpdateFailure> {
        assert_eq!(self.reports.load(Ordering::SeqCst), 3);
        assert_eq!(plan.installed_version, TARGET_VERSION);
        self.restarts.fetch_add(1, Ordering::SeqCst);
        Ok(RestartOutcome::ExitForRestart { exit_code: 75 })
    }
}

impl Delivery {
    async fn forward(&self, req: Request, next: Next) -> Response {
        let path = req.uri().path();
        if path.ends_with("/update-jobs/claim") {
            self.claims.fetch_add(1, Ordering::SeqCst);
        } else if path.ends_with("/claim") {
            self.other_work.fetch_add(1, Ordering::SeqCst);
        } else if path.ends_with("/heartbeat") && self.reports.load(Ordering::SeqCst) == 4 {
            let (parts, body) = next.run(req).await.into_parts();
            let data = to_bytes(body, 65536).await.unwrap();
            let value: serde_json::Value = serde_json::from_slice(&data).unwrap();
            assert_eq!(value["desired_state"], "run");
            self.run_heartbeats.fetch_add(1, Ordering::SeqCst);
            return Response::from_parts(parts, Body::from(data));
        } else if path.ends_with("/state") {
            let (parts, body) = req.into_parts();
            let data = to_bytes(body, 65536).await.unwrap();
            let response = next
                .run(Request::from_parts(parts, Body::from(data.clone())))
                .await;
            let n = self.reports.fetch_add(1, Ordering::SeqCst);
            if n == 4 {
                assert_eq!(self.terminal.lock().unwrap().take().as_ref(), Some(&data));
                if self.withdraw.is_some() {
                    assert_eq!(response.status(), StatusCode::FORBIDDEN);
                    return response;
                }
            }
            assert_eq!(response.status(), StatusCode::OK);
            if n == 3 {
                // The server already allows ordinary work. The original process
                // must still wait for the receipt before it exits.
                *self.terminal.lock().unwrap() = Some(data);
                if let Some(pool) = &self.withdraw {
                    sqlx::query("UPDATE agent_tokens SET scopes=array_remove(scopes,'worker:update') RETURNING id")
                        .fetch_one(pool).await.unwrap();
                }
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            if response
                .headers()
                .contains_key("x-atrium-idempotent-replay")
            {
                self.replays.fetch_add(1, Ordering::SeqCst);
            }
            return response;
        }
        next.run(req).await
    }
}

fn runtime(root: &Path, url: &str, token: &str, delivery: &Arc<Delivery>) -> WorkerRuntime {
    std::fs::create_dir_all(root).unwrap();
    std::fs::write(root.join(WORKER_KEY_FILE_NAME), KEY).unwrap();
    let file = root.join("test-token");
    let mut options = std::fs::OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .write(true)
        .create_new(true)
        .open(&file)
        .unwrap()
        .write_all(token.as_bytes())
        .unwrap();
    let config = WorkerConfig::from_lookup(|key| match key {
        SERVER_URL_ENV => Some(url.to_owned()),
        TOKEN_FILE_ENV => Some(file.to_string_lossy().into_owned()),
        DATA_DIR_ENV | TOOLCHAIN_PATH_ENV => Some(root.to_string_lossy().into_owned()),
        RUNTIME_ENV => Some("fake".into()),
        CAPACITY_ENV => Some("1".into()),
        POLL_INTERVAL_ENV => Some("350".into()),
        _ => None,
    })
    .unwrap();
    std::fs::remove_file(file).unwrap();
    let keys = TrustedUpdateKeys::new(vec![fixture_key()]);
    let bridge = WorkerUpdateBridge::with_verifier(
        WorkerUpdateConfig {
            update_root: root.join("updates"),
            trusted_keys: keys.clone(),
            restart_mode: RestartMode::ExitForRestart,
            max_artifact_bytes: 4096,
            allow_local_remote: false,
            credential_helper: None,
        },
        UpdateVerifierConfig::with_verifier(keys, Arc::new(FixtureUpdateVerifier)),
        delivery.clone(),
        Arc::new(ImmediateDrainGate),
        delivery.clone(),
    );
    WorkerRuntime::new(config, Arc::new(UnavailableExecutorHandler))
        .unwrap()
        .with_updates(Arc::new(bridge))
        .with_checkout_sync_policy(CheckoutSyncPolicy::default())
        .with_delete_cleanup_polling()
}

#[tokio::test]
async fn restart_receipt_precedes_all_new_worker_claims_even_after_a_run_heartbeat() {
    restart_receipt(false).await;
}

#[tokio::test]
async fn withdrawal_of_update_scope_during_handoff_stops_the_original_process() {
    restart_receipt(true).await;
}

async fn serve_worker_api(
    app: &TestApp,
    proxy: Arc<Delivery>,
) -> (String, tokio::task::JoinHandle<()>) {
    let router = app
        .router
        .clone()
        .layer(axum::middleware::from_fn(move |req, next| {
            let proxy = proxy.clone();
            async move { proxy.forward(req, next).await }
        }));
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
    (url, server)
}

async fn restart_receipt(withdraw: bool) {
    let Some(db) = migrated_test_db_or_skip("p309_restart_receipt").await else {
        return;
    };
    let app = TestApp::new(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "updates", owner, None, "dev").await;
    let worker = seed_worker(&app.pool, KEY).await;
    let session = login(&app, "owner@example.test").await;
    let token = create_worker_agent_token(
        &app.pool,
        worker,
        owner,
        &[project],
        &[
            "worker:register",
            "worker:heartbeat",
            "worker:claim",
            "worker:execute",
            "worker:update",
        ],
    )
    .await;
    let scheduled = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        session.mutation_headers(),
        Some(&json!({"worker_ids":[worker], "signed_manifest": signed_bundle()})),
    )
    .await;
    assert_eq!(scheduled.status, StatusCode::OK, "{}", scheduled.text);
    let job = Uuid::parse_str(scheduled.body["jobs"][0]["job_id"].as_str().unwrap()).unwrap();
    let delivery = Arc::new(Delivery {
        withdraw: withdraw.then(|| app.pool.clone()),
        ..Delivery::default()
    });
    let (url, server) = serve_worker_api(&app, delivery.clone()).await;
    let root = app.artifact_root.join("worker");
    let worker = runtime(&root, &url, &token, &delivery);
    let result = tokio::time::timeout(
        Duration::from_secs(8),
        Box::pin(worker.run_with_shutdown(Cancellation::new())),
    )
    .await;
    server.abort();
    let stored = send(
        &app,
        Method::GET,
        &format!("/api/v1/ops/updates/{job}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(stored.body["status"], "restarted", "{}", stored.text);
    assert_eq!(stored.body["attempt"], 1);
    assert_eq!(stored.body["installed_version"], TARGET_VERSION);
    assert_eq!(stored.body["restart_scheduled"], true);
    assert_eq!(stored.body["drained"], true);
    if withdraw {
        assert!(
            matches!(result, Ok(Err(RuntimeError::Auth(_)))),
            "{result:?}"
        );
    } else {
        assert!(
            matches!(
                result,
                Ok(Err(RuntimeError::RestartRequired { exit_code: 75 }))
            ),
            "{result:?}"
        );
    }
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM events WHERE type LIKE 'worker.update_%'),
                (SELECT count(*) FROM audit_events WHERE action LIKE 'worker.update_%' AND target_id=$1)"
    ).bind(job).fetch_one(&app.pool).await.unwrap();
    assert_eq!(counts, (5, 5));
    let current = atrium_worker::update::read_current_pointer(&root.join("updates")).unwrap();
    assert_eq!(current.version, TARGET_VERSION);
    assert_eq!(delivery.restarts.load(Ordering::SeqCst), 1);
    assert_eq!(delivery.downloads.load(Ordering::SeqCst), 5);
    assert_eq!(delivery.claims.load(Ordering::SeqCst), 1);
    assert_eq!(delivery.reports.load(Ordering::SeqCst), 5);
    assert_eq!(
        delivery.replays.load(Ordering::SeqCst),
        usize::from(!withdraw)
    );
    assert!(delivery.terminal.lock().unwrap().is_none());
    assert!(delivery.run_heartbeats.load(Ordering::SeqCst) > 0);
    assert_eq!(delivery.other_work.load(Ordering::SeqCst), 0);
    db.cleanup().await.unwrap();
}
