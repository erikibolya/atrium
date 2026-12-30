//! Opt-in P5-02/04 loopback transfer. Requires PostgreSQL 17, Node 24, built
//! annotations, extension dependencies, ffmpeg (libvpx) and ffprobe.
//! `cargo test -p atrium-server --test p5_04_large_video -- --ignored --nocapture`

mod p2_07_support;
mod p5_02_support;
mod support;

use std::{
    env, fs, io,
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};

use p2_07_support::{TestApp, add_membership, create_pat, seed_account, seed_project};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::Row;
use support::db::TestDatabase;
use tokio::{io::AsyncWriteExt, net::TcpListener, process::Command, sync::oneshot, time::timeout};
use uuid::Uuid;

const SIZE: u64 = 500 * 1024 * 1024;
const DRIVER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/extension/tests/limits/transfer"
);

// This binary runs only this test. The loopback server and PG client are in
// this process; the Node uploader, ffmpeg and the database are separate.
#[cfg(target_os = "linux")]
fn server_peak_kib() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let peak = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .unwrap();
    peak.trim()
        .strip_suffix(" kB")
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

fn node() -> Command {
    let mut command = Command::new("node");
    command
        .current_dir(DRIVER)
        .env_clear()
        .env("PATH", env::var_os("PATH").unwrap())
        .kill_on_drop(true);
    command
}

async fn upload(input: Value) -> Value {
    let mut child = node()
        .arg("upload.mjs")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Keep the project-scoped PAT off the filesystem and command line.
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&input).unwrap())
        .await
        .unwrap();
    let output = timeout(Duration::from_secs(600), child.wait_with_output())
        .await
        .expect("extension upload timed out")
        .unwrap();
    assert!(output.status.success(), "extension upload failed");
    serde_json::from_slice(&output.stdout).unwrap()
}

// Axum services the requests on this test's one runtime thread. The final
// hash and rename must allow other work (e.g. lease renewal) to run too.
async fn responsive_upload(input: Value) -> (Value, Duration) {
    let request = upload(input);
    tokio::pin!(request);
    let mut last = Instant::now();
    let mut worst = Duration::ZERO;
    loop {
        let response = tokio::select! {
            receipt = &mut request => Some(receipt),
            () = tokio::time::sleep(Duration::from_millis(20)) => None,
        };
        let tick = Instant::now();
        worst = worst.max(tick.duration_since(last));
        if let Some(receipt) = response {
            return (receipt, worst);
        }
        last = tick;
    }
}

fn file_count(root: &Path) -> usize {
    fs::read_dir(root)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                file_count(&entry.path())
            } else {
                assert!(entry.file_type().unwrap().is_file());
                1
            }
        })
        .sum()
}

async fn verify_storage(app: &TestApp, project: Uuid, receipt: &Value) {
    for (table, count) in [
        ("visual_captures", 1),
        ("visual_rounds", 1),
        ("visual_idempotency_keys", 1),
        ("artifacts", 1),
        ("visual_derived_artifacts", 0),
        ("visual_task_links", 0),
        ("tasks", 0),
        ("runs", 0),
    ] {
        assert_eq!(
            p5_02_support::count_rows(&app.pool, table).await,
            count,
            "{table}"
        );
    }
    let row = sqlx::query(
        "SELECT c.id, r.id AS round_id, a.id AS artifact_id, a.storage_key, a.sha256,
                a.size_bytes, k.response_body
         FROM visual_captures c
         JOIN visual_rounds r ON r.id=c.round_id AND r.capture_id=c.id AND r.project_id=c.project_id
         JOIN artifacts a ON a.id=c.media_artifact_id AND a.project_id=c.project_id
         JOIN visual_idempotency_keys k ON k.response_body #>> '{capture,id}'=c.id::text
         WHERE c.project_id=$1 AND c.source='extension' AND c.kind='video'
           AND c.media_width=320 AND c.media_height=180 AND c.duration_ms=1000
           AND c.frame_count=10 AND c.fps=10 AND c.trace_artifact_id IS NULL
           AND a.kind='capture_media' AND a.mime='video/webm' AND a.deleted_at IS NULL
           AND k.route=$2 AND k.idempotency_key='at-limit' AND k.response_status=200",
    )
    .bind(project)
    .bind(format!("POST /api/v1/projects/{project}/captures"))
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(receipt["capture"], json!(row.get::<Uuid, _>("id")));
    assert_eq!(receipt["round"], json!(row.get::<Uuid, _>("round_id")));
    let part = &receipt["part"];
    assert_eq!(
        part["artifact_id"],
        json!(row.get::<Uuid, _>("artifact_id"))
    );
    assert_eq!(part["sha256"], row.get::<&str, _>("sha256"));
    assert_eq!(
        row.get::<i64, _>("size_bytes"),
        i64::try_from(SIZE).unwrap()
    );
    let cached: Value = row.get("response_body");
    assert_eq!(cached["uploaded_parts"], json!([part]));
    assert_eq!(cached["round"]["id"], receipt["round"]);

    let key = row.get::<&str, _>("storage_key");
    assert!(atrium_server::artifacts::is_valid_storage_key(key));
    assert_eq!(
        file_count(&app.artifact_root),
        1,
        "unexpected staging files"
    );
    let path = app.artifact_root.join(key);
    let mut file = fs::File::open(&path).unwrap();
    let mut digest = Sha256::new();
    assert_eq!(io::copy(&mut file, &mut digest).unwrap(), SIZE);
    assert_eq!(part["sha256"], format!("sha256:{:x}", digest.finalize()));
    let status = node()
        .args([
            "--input-type=module",
            "-e",
            "import {verify} from './webm.mjs'; verify(process.argv[1])",
        ])
        .arg(path)
        .status()
        .await
        .unwrap();
    assert!(status.success(), "stored VP8 decode failed");
}

#[tokio::test]
#[ignore = "two sequential 500 MiB loopback requests; requires isolated TEST_DATABASE_URL"]
async fn extension_video_at_limit() {
    assert!(env::var("TEST_DATABASE_URL").is_ok_and(|s| !s.trim().is_empty()));
    let db = TestDatabase::create_migrated().await.unwrap();
    let app = TestApp::new(&db, 512 * 1024 * 1024);
    let version: i32 = sqlx::query_scalar("SELECT current_setting('server_version_num')::int")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(version / 10000, 17);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "extension@example.test", "member").await;
    let project = seed_project(&app.pool, "video", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let token = create_pat(
        &app.pool,
        member,
        &[project],
        &["project:read", "capture:write"],
        false,
        "Extension",
    )
    .await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let router = app.router.clone();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await
            .unwrap();
    });
    let root = app.artifact_root.clone();
    fs::create_dir_all(&root).unwrap();
    #[cfg(target_os = "linux")]
    let baseline = server_peak_kib();
    let (receipt, worst) = responsive_upload(json!({
        "serverUrl": url, "projectId": project, "token": token, "directory": root,
    }))
    .await;
    stop.send(()).unwrap();
    timeout(Duration::from_secs(10), server)
        .await
        .unwrap()
        .unwrap();
    fs::remove_file(root.join("synthetic.webm")).unwrap();
    verify_storage(&app, project, &receipt).await;
    drop(app);
    assert!(!root.try_exists().unwrap());
    db.cleanup().await.unwrap();
    eprintln!("Longest gap between 20 ms runtime probes: {worst:?}");
    assert!(
        worst < Duration::from_secs(2),
        "upload stalled the Axum runtime"
    );
    #[cfg(target_os = "linux")]
    {
        let peak = server_peak_kib();
        let growth = peak.saturating_sub(baseline);
        eprintln!("Axum process peak RSS {baseline} -> {peak} KiB (+{growth} KiB)");
        // Allow substantial allocator and runtime overhead, but never a
        // complete copy of the media, even during rejection of the last byte.
        assert!(
            growth < 128 * 1024,
            "server buffered a large part of the video"
        );
    }
    eprintln!(
        "PostgreSQL {version}: one capture, round, receipt and {SIZE}-byte artifact; decoded, hashed and cleaned up"
    );
}
