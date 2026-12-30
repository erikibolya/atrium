//! Linux file and loopback HTTPS handoffs: run `node scripts/ci-managed-worker.mjs` with a disposable
//! loopback `TEST_DATABASE_URL`, cached dependencies and executable temporary storage.
#![cfg(target_os = "linux")]

mod p3_09_support;
#[path = "p3_09_managed/release.rs"]
mod release;
mod support;

use atrium_server::auth::SystemClock;
use atrium_worker::config::{build_commit, worker_version};
use atrium_worker::update::read_current_pointer;
use axum::{
    body::{Body, to_bytes},
    extract::Request,
    http::{Method, StatusCode},
    middleware::{self, Next},
};
use p3_09_support::{
    EXPECTED_COMMIT, TestApp, create_worker_agent_token, login, seed_account, seed_project,
    seed_worker, send_json,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use support::db::TestDatabase;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    process::{Child, Command},
    sync::mpsc,
    time::timeout,
};
use uuid::Uuid;

const KEY: &str = "managed-p309";

async fn serve(
    app: &TestApp,
) -> (
    String,
    mpsc::Receiver<(String, Value)>,
    tokio::task::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel(32);
    let router =
        app.router
            .clone()
            .layer(middleware::from_fn(move |request: Request, next: Next| {
                let tx = tx.clone();
                async move {
                    let path = request.uri().path().to_owned();
                    if !matches!(
                        path.as_str(),
                        "/api/v1/worker/register" | "/api/v1/worker/heartbeat"
                    ) {
                        return next.run(request).await;
                    }
                    let (parts, body) = request.into_parts();
                    let bytes = to_bytes(body, 1024 * 1024).await.unwrap();
                    let payload = serde_json::from_slice(&bytes).unwrap();
                    let response = next
                        .run(Request::from_parts(parts, Body::from(bytes)))
                        .await;
                    if response.status().is_success() {
                        tx.try_send((path, payload)).unwrap();
                    }
                    response
                }
            }));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (url, rx, server)
}

fn worker(root: &Path, url: &str, program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.kill_on_drop(true)
        .stdout(std::process::Stdio::null())
        .current_dir(root)
        .env_clear()
        .env("ATRIUM_SERVER_URL", url)
        .env("ATRIUM_WORKER_NAME", KEY)
        .env("ATRIUM_WORKER_TOKEN_FILE", root.join("token"))
        .env("ATRIUM_WORKER_DATA_DIR", root.join("data"))
        .env("ATRIUM_WORKER_REPO_ROOT", root.join("repos"))
        .env("ATRIUM_WORKER_WORKTREE_ROOT", root.join("trees"))
        .env("ATRIUM_WORKER_TMP_ROOT", root.join("tmp"))
        .env("ATRIUM_WORKER_TOOLCHAIN_PATH", root.join("tools"))
        .env("ATRIUM_WORKER_OPENCODE_BIN", "missing-opencode")
        .env("ATRIUM_WORKER_RUNTIME", "fake")
        .env("ATRIUM_WORKER_DISK_CLEAN_GIB", "2")
        .env("ATRIUM_WORKER_DISK_STOP_GIB", "1")
        .env("RUST_LOG", "warn");
    cmd
}

async fn observe(child: &mut Child, rx: &mut mpsc::Receiver<(String, Value)>, id: Uuid) {
    for route in ["/api/v1/worker/register", "/api/v1/worker/heartbeat"] {
        let (path, body) = tokio::select! {
            status = child.wait() => panic!("worker stopped before {route}: {status:?}"),
            message = rx.recv() => message.unwrap(),
        };
        assert_eq!(path, route);
        assert_eq!(body["version"], release::VERSION);
        assert_eq!(body["build_commit"], EXPECTED_COMMIT);
        if route.ends_with("register") {
            assert_eq!(body["worker_key"], KEY);
        } else {
            assert_eq!(body["worker_id"], id.to_string());
            assert_eq!(body["active_leases"], json!([]));
            assert_eq!(body["load"]["used_slots"], 0);
        }
    }
}

async fn persisted(pool: &PgPool, id: Uuid, job: Uuid, stale: bool) {
    let (version, commit) = if stale {
        (worker_version(), build_commit())
    } else {
        (release::VERSION, EXPECTED_COMMIT.into())
    };
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT (SELECT count(*) FROM workers) = 1 AND EXISTS (
           SELECT FROM workers w JOIN worker_build_status b ON b.worker_id=w.id
           JOIN agent_tokens t ON t.worker_id=w.id
           WHERE w.id=$1 AND w.worker_key=$2 AND w.version=$3 AND w.build_commit=$4
           AND b.reported_version=$3 AND b.reported_build_commit=$4 AND b.stale_build=$5
           AND w.last_heartbeat_at IS NOT NULL)
         AND NOT EXISTS (SELECT FROM worker_commands)
         AND NOT EXISTS (SELECT FROM checkout_sync_jobs)
         AND (SELECT count(*) FROM worker_update_jobs)=1 AND EXISTS (
           SELECT FROM worker_update_jobs WHERE id=$6 AND worker_id=$1
           AND status='restarted' AND attempt=1 AND drained AND restart_scheduled)"
        )
        .bind(id)
        .bind(KEY)
        .bind(version)
        .bind(commit)
        .bind(stale)
        .bind(job)
        .fetch_one(pool)
        .await
        .unwrap()
    );
    let events = sqlx::query_scalar::<_, String>(
        "SELECT type FROM events WHERE type LIKE 'worker.update%' ORDER BY seq",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        events,
        [
            "worker.update_requested",
            "worker.update_verified",
            "worker.update_draining",
            "worker.update_installed",
            "worker.update_restarted"
        ]
    );
    let audit = sqlx::query_scalar::<_, String>(
        "SELECT action FROM audit_events WHERE target_id=$1 ORDER BY action",
    )
    .bind(job)
    .fetch_all(pool)
    .await
    .unwrap();
    let mut sorted = events;
    sorted.sort();
    assert_eq!(audit, sorted);
}

#[tokio::test]
#[ignore = "requires Linux worker builds and disposable Postgres: node scripts/ci-managed-worker.mjs"]
async fn managed_registration() {
    run(false).await;
}

#[tokio::test]
#[ignore = "requires Linux worker builds and disposable Postgres: node scripts/ci-managed-worker.mjs"]
async fn managed_https_registration() {
    run(true).await;
}

async fn run(https: bool) {
    let fixed =
        PathBuf::from(env::var_os("P309_FIXED").expect("run scripts/ci-managed-worker.mjs"));
    let replacement =
        PathBuf::from(env::var_os("P309_REPLACEMENT").expect("missing replacement build"));
    assert!(fixed.is_file() && replacement.is_file());
    let db = TestDatabase::create_migrated().await.unwrap();
    timeout(
        Duration::from_secs(120),
        exercise(&db, &fixed, &replacement, https),
    )
    .await
    .expect("managed handoff timed out");
    db.cleanup().await.unwrap();
}

async fn start_https(root: &Path, url: &str, replacement: &Path) -> (Child, String) {
    use std::process::Stdio;

    let program = PathBuf::from(env::var_os("P309_HTTPS").unwrap());
    let mut child = worker(root, url, &program)
        .args([
            "--ignored",
            "--exact",
            "loopback::managed::deliver",
            "--nocapture",
        ])
        .env("P309_CHILD", "https")
        .env("P309_REPLACEMENT", replacement)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Keep the socket bound across signing and enqueue. Skip libtest's banner.
    let mut lines = BufReader::new(child.stdout.as_mut().unwrap()).lines();
    let port = loop {
        let line = lines.next_line().await.unwrap().expect("no HTTPS listener");
        if let Some(port) = line.strip_prefix("P309_PORT=") {
            break port.parse::<u16>().unwrap();
        }
    };
    (child, format!("https://127.0.0.1:{port}/release/"))
}

#[allow(clippy::too_many_lines)]
async fn exercise(db: &TestDatabase, fixed: &Path, replacement: &Path, https: bool) {
    let app = TestApp::with_platform(db, Some(EXPECTED_COMMIT), Arc::new(SystemClock), |key| {
        (key == "ATRIUM_EXPECTED_VERSION").then(|| release::VERSION.into())
    });
    let pool = &app.pool;
    let email = "managed@example.test";
    let owner = seed_account(pool, email, "owner").await;
    let project = seed_project(pool, "managed", owner, None, "dev").await;
    let id = seed_worker(pool, KEY).await;
    let token = create_worker_agent_token(
        pool,
        id,
        owner,
        &[project],
        &[
            "worker:register",
            "worker:heartbeat",
            "worker:update",
            "worker:claim",
            "worker:execute",
        ],
    )
    .await;
    let root = &app.artifact_root;
    fs::create_dir(root).unwrap();
    fs::set_permissions(root, fs::Permissions::from_mode(0o700)).unwrap();
    for name in ["data", "data/updates", "tmp", "repos", "trees", "tools"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    let updates = root.join("data/updates");
    fs::set_permissions(&updates, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(root.join("data/worker_key"), KEY).unwrap();
    fs::write(root.join("token"), token).unwrap();
    fs::set_permissions(root.join("token"), fs::Permissions::from_mode(0o600)).unwrap();
    let (url, mut rx, server) = serve(&app).await;
    let (helper, base) = if https {
        let (child, base) = start_https(root, &url, replacement).await;
        (Some(child), base)
    } else {
        (None, release::BASE.to_owned())
    };
    let (signed, keys, pin) = release::sign(replacement, &base).await;
    let session = login(&app, email).await;
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        session.mutation_headers(),
        Some(&json!({"worker_ids":[id],"signed_manifest":signed})),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let job: Uuid = serde_json::from_value(response.body["jobs"][0]["job_id"].clone()).unwrap();
    let approved = |program: &Path| {
        let mut cmd = worker(root, &url, program);
        cmd.env("ATRIUM_WORKER_UPDATE_TRUSTED_KEYS", &keys)
            .env("ATRIUM_WORKER_UPDATE_JOB_ID", job.to_string())
            .env("ATRIUM_WORKER_UPDATE_RELEASE_BASE", &base)
            .env("ATRIUM_WORKER_UPDATE_MANIFEST_SHA256", &pin)
            .env("ATRIUM_WORKER_UPDATE_RESTART_APPROVAL", &pin);
        cmd
    };
    let status = if let Some(mut child) = helper {
        let approval = serde_json::to_vec(&(job, &keys, &pin, &signed.manifest)).unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(&approval).await.unwrap();
        drop(stdin);
        child.wait().await.unwrap()
    } else {
        approved(&env::current_exe().unwrap())
            .args(["--ignored", "--exact", "release::deliver", "--nocapture"])
            .env("P309_CHILD", "deliver")
            .env("P309_REPLACEMENT", replacement)
            .status()
            .await
            .unwrap()
    };
    assert_eq!(status.code(), Some(75));
    persisted(pool, id, job, true).await;
    let (path, old) = rx.try_recv().unwrap();
    assert_eq!(path, "/api/v1/worker/register");
    assert_eq!(old["worker_key"], KEY);
    assert_eq!(old["version"], worker_version());
    assert_eq!(old["build_commit"], build_commit());
    assert_ne!(build_commit(), EXPECTED_COMMIT);
    while let Ok((path, _)) = rx.try_recv() {
        assert_eq!(path, "/api/v1/worker/heartbeat");
    }
    let receipt = updates.join(format!("restart-{}", &pin[7..]));
    let committed = fs::read(updates.join("committed")).unwrap();
    let pointer = read_current_pointer(&updates).unwrap();
    assert_eq!(pointer.manifest_hash, pin);
    assert_eq!(pointer.version, release::VERSION);
    assert_eq!(pointer.commit, EXPECTED_COMMIT);
    let installed = updates
        .join("releases")
        .join(pointer.release_id)
        .join("worker/atrium-worker");
    assert!(fs::read(&installed).unwrap() == fs::read(replacement).unwrap());
    // Committed bytes alone cannot authorize a launch after consent is removed.
    let denied = approved(fixed)
        .env_remove("ATRIUM_WORKER_UPDATE_RESTART_APPROVAL")
        .arg("--launch-managed")
        .status()
        .await
        .unwrap();
    assert_eq!(denied.code(), Some(3));
    assert!(rx.is_empty());
    for _ in 0..2 {
        let mut child = approved(fixed).arg("--launch-managed").spawn().unwrap();
        observe(&mut child, &mut rx, id).await;
        let exe = format!("/proc/{}/exe", child.id().unwrap());
        assert_eq!(fs::read_link(exe).unwrap(), installed);
        child.kill().await.unwrap();
        persisted(pool, id, job, false).await;
        assert_eq!(fs::read_to_string(&receipt).unwrap(), job.to_string());
        assert_eq!(fs::read(updates.join("committed")).unwrap(), committed);
        assert!(!updates.join("pending").exists());
        assert_eq!(
            fs::read_to_string(root.join("data/worker_key")).unwrap(),
            KEY
        );
    }
    server.abort();
}
