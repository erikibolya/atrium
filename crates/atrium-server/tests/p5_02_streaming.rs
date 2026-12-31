//! P5-02: hold an authenticated multipart body open across observable storage/DB checks.
mod p2_07_support;
mod p5_02_support;
mod support;

use std::{
    fs, io,
    sync::{
        Arc, Once,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use atrium_server::visual::{VisualConfig, install_visual_config};
use axum::{
    body::{Body, Bytes, to_bytes},
    http::{Request, StatusCode},
    response::Response,
};
use p2_07_support::{
    MultipartPart, Session, TestApp, file_part, multipart_request_body, seed_project, text_part,
};
use p5_02_support::*;
use serde_json::Value;
use sha2::{Digest, Sha256};
use support::db::{TestDatabase, migrated_test_db_or_skip};
use tokio::{
    sync::mpsc,
    task::JoinHandle,
    time::{sleep, timeout},
};
use tokio_stream::wrappers::ReceiverStream;
use tower::ServiceExt;
use uuid::Uuid;

const MIB: usize = 1024 * 1024;
const WAIT: Duration = Duration::from_secs(10);

struct Fixture {
    app: TestApp,
    project: Uuid,
    session: Session,
}

impl Fixture {
    async fn new(db: &TestDatabase) -> Self {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            let mut config = VisualConfig::default();
            config.caps.max_image_bytes = 64 * 1024;
            config.caps.max_video_bytes = 4 * 1024 * 1024;
            assert!(install_visual_config(config));
        });
        let app = TestApp::new(db, 8 * 1024 * 1024);
        let (owner, session) =
            seed_user_and_login(&app, &app.pool, "stream@example.test", "owner").await;
        let project = seed_project(&app.pool, "stream", owner).await;
        Self {
            app,
            project,
            session,
        }
    }

    fn start(&self, parts: &[MultipartPart], key: &str) -> Upload {
        let (content_type, body) = multipart_request_body(parts);
        let (tx, rx) = mpsc::channel(1);
        let mut request = Request::post(format!("/api/v1/projects/{}/captures", self.project))
            .header("content-type", content_type)
            .header("idempotency-key", key)
            .body(Body::from_stream(ReceiverStream::new(rx)))
            .unwrap();
        request
            .headers_mut()
            .extend(self.session.mutation_headers());
        let router = self.app.router.clone();
        let task = tokio::spawn(async move { router.oneshot(request).await.unwrap() });
        Upload {
            tx,
            task,
            body: body.into(),
        }
    }

    fn temp_sizes(&self) -> Vec<u64> {
        let entries = match fs::read_dir(self.app.artifact_root.join(".tmp")) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return vec![],
            Err(e) => panic!("{e}"),
        };
        entries
            .filter_map(|entry| match entry.unwrap().metadata() {
                Ok(meta) => Some(meta.len()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => panic!("{e}"),
            })
            .collect()
    }

    async fn rows(&self, expected: i64) {
        for table in [
            "artifacts",
            "visual_captures",
            "visual_rounds",
            "visual_idempotency_keys",
        ] {
            assert_eq!(count_rows(&self.app.pool, table).await, expected, "{table}");
        }
    }

    async fn settled(&self, expected: i64) {
        timeout(WAIT, async {
            while !self.temp_sizes().is_empty() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("staged files leaked");
        self.rows(expected).await;
    }

    async fn unlocked(&self) {
        let mut tx = self.app.pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM projects WHERE id=$1 FOR UPDATE NOWAIT")
            .bind(self.project)
            .fetch_one(&mut *tx)
            .await
            .expect("project locked before EOF");
        tx.rollback().await.unwrap();
        self.rows(0).await;
    }
}

struct Upload {
    tx: mpsc::Sender<io::Result<Bytes>>,
    task: JoinHandle<Response>,
    body: Bytes,
}

impl Upload {
    async fn prefix(&mut self, len: usize) {
        timeout(WAIT, async {
            let mut bytes = self.body.split_to(len);
            while !bytes.is_empty() {
                self.tx
                    .send(Ok(bytes.split_to(bytes.len().min(128 * 1024))))
                    .await
                    .unwrap();
            }
            // Capacity one: the router has pulled the last chunk, but cannot see EOF.
            drop(self.tx.reserve().await.unwrap());
        })
        .await
        .expect("router stopped reading");
        assert!(!self.task.is_finished());
    }

    async fn finish(self, status: StatusCode, replay: bool) -> Value {
        self.tx.send(Ok(self.body)).await.unwrap();
        drop(self.tx);
        response(self.task, status, replay).await
    }
}

async fn response(task: JoinHandle<Response>, status: StatusCode, replay: bool) -> Value {
    let response = timeout(WAIT, task).await.unwrap().unwrap();
    let actual = response.status();
    let header = response.headers().get("x-atrium-idempotent-replay");
    assert_eq!(header.is_some_and(|v| v == "true"), replay);
    let bytes = to_bytes(response.into_body(), MIB).await.unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(actual, status, "{json}");
    json
}

fn video(size: usize) -> [MultipartPart; 2] {
    let mut bytes = mp4_bytes();
    bytes.resize(size, 0x42);
    [
        text_part(
            "metadata",
            &video_metadata(320, 180, 5000, vec![]).to_string(),
        ),
        file_part("media", Some("clip.mp4"), Some("video/mp4"), &bytes),
    ]
}

#[tokio::test]
async fn always_ready_source_is_stopped_near_the_part_cap_and_framing_is_bounded() {
    let Some(db) = migrated_test_db_or_skip("stream_read_ahead").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let (content_type, start) = multipart_request_body(&video(4096));
    let media = start.windows(8).position(|w| &w[4..] == b"ftyp").unwrap();
    for (first, status, bound) in [
        (
            Bytes::copy_from_slice(&start[..media]),
            StatusCode::PAYLOAD_TOO_LARGE,
            5 * MIB,
        ),
        (
            Bytes::from_static(b"unterminated multipart preamble"),
            StatusCode::BAD_REQUEST,
            2 * MIB,
        ),
        (
            Bytes::copy_from_slice(&start[..media - 4]),
            StatusCode::BAD_REQUEST,
            2 * MIB,
        ),
    ] {
        let pulled = Arc::new(AtomicUsize::new(0));
        let tracked = pulled.clone();
        let block = Bytes::from(vec![b'x'; 64 * 1024]);
        let chunks = std::iter::once(first)
            .chain((0..256).map(move |_| {
                tracked.fetch_add(block.len(), Ordering::Relaxed);
                block.clone()
            }))
            .chain(std::iter::once(Bytes::copy_from_slice(&start[media..])));
        // Unlike a socket, the producer never has to wait to yield the next
        // frame. The multipart reader still has to return control to the caps.
        let mut request = Request::post(format!("/api/v1/projects/{}/captures", f.project))
            .header("content-type", &content_type)
            .body(Body::from_stream(tokio_stream::iter(
                chunks.map(Ok::<_, io::Error>),
            )))
            .unwrap();
        request.headers_mut().extend(f.session.mutation_headers());
        let result = f.app.router.clone().oneshot(request).await.unwrap();
        assert_eq!(result.status(), status);
        let read = pulled.load(Ordering::Relaxed);
        assert!(
            read <= bound,
            "multipart parser consumed {read} bytes (budget {bound})"
        );
        f.settled(0).await;
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn altering_the_staged_bytes_cannot_publish_or_commit_a_receipt() {
    let Some(db) = migrated_test_db_or_skip("stream_corruption").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let parts = video(4 * MIB);
    let mut upload = f.start(&parts, "stream-altered");
    upload.prefix(3 * MIB).await;
    let staged = fs::read_dir(f.app.artifact_root.join(".tmp"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut file = fs::OpenOptions::new().write(true).open(staged).unwrap();
    assert!(file.metadata().unwrap().len() >= 2 * MIB as u64);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
    }
    // Keep length and headers valid. A check of only the ingress digest
    // would publish a different file under the original content address.
    io::Seek::seek(&mut file, io::SeekFrom::Start(MIB as u64)).unwrap();
    io::Write::write_all(&mut file, b"changed").unwrap();
    drop(file);
    let error = upload.finish(StatusCode::SERVICE_UNAVAILABLE, false).await;
    assert_eq!(error["error"]["code"], "dependency_unavailable");
    f.settled(0).await;
    assert_eq!(
        f.app
            .state
            .artifact_store()
            .scan_stored_blobs()
            .unwrap()
            .len(),
        0
    );
    f.start(&parts, "stream-altered")
        .finish(StatusCode::OK, false)
        .await;
    f.settled(1).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn late_image_metadata_rejects_an_oversized_file_before_the_next_part_arrives() {
    let Some(db) = migrated_test_db_or_skip("stream_late_cap").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let parts = [
        file_part("media", None, None, &png_bytes(320, 180, 65536)),
        text_part(
            "metadata",
            &screenshot_metadata(320, 180, vec![]).to_string(),
        ),
        file_part("trace", None, None, &vec![b' '; 4096]),
    ];
    let mut upload = f.start(&parts, "late-image");
    let len = upload.body.len() - 2048;
    upload.tx.send(Ok(upload.body.split_to(len))).await.unwrap();
    let json = response(upload.task, StatusCode::PAYLOAD_TOO_LARGE, false).await;
    assert_eq!(json["error"]["details"]["max_bytes"], 64 * 1024);
    drop(upload.tx);
    f.settled(0).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn video_has_staged_bytes_before_eof_and_no_project_lock_or_claim() {
    let Some(db) = migrated_test_db_or_skip("stream_before_eof").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let mut upload = f.start(&video(4 * MIB), "stream-before-eof");
    upload.prefix(3 * MIB).await;
    f.unlocked().await;
    let staged = timeout(WAIT, async {
        while !matches!(f.temp_sizes().as_slice(), [n] if *n >= 2 * 1024 * 1024) {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    let sizes = f.temp_sizes();
    assert!(!upload.task.is_finished());
    f.unlocked().await;
    upload.task.abort();
    assert!(upload.task.await.unwrap_err().is_cancelled());
    f.settled(0).await;
    db.cleanup().await.unwrap();
    assert!(
        staged.is_ok(),
        "3 MiB delivered, still waiting for EOF; .tmp file sizes: {sizes:?}"
    );
}

#[tokio::test]
async fn disconnect_limit_late_metadata_and_duplicate_release_staging() {
    let Some(db) = migrated_test_db_or_skip("stream_rejections").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let key = "stream-rejected";
    let mut broken = f.start(&video(4 * MIB), key);
    broken.prefix(3 * MIB).await;
    broken
        .tx
        .send(Err(io::ErrorKind::ConnectionReset.into()))
        .await
        .unwrap();
    response(broken.task, StatusCode::BAD_REQUEST, false).await;
    f.settled(0).await;

    let mut large = f.start(&video(4 * MIB + 4096), key);
    large.prefix(3 * MIB).await;
    // Exceed the part cap without sending the closing boundary or EOF.
    large
        .tx
        .send(Ok(large.body.split_to(MIB + 2048)))
        .await
        .unwrap();
    response(large.task, StatusCode::PAYLOAD_TOO_LARGE, false).await;
    drop(large.tx);
    f.settled(0).await;

    let late = text_part(
        "metadata",
        &screenshot_metadata(320, 180, vec![]).to_string(),
    );
    let image = file_part(
        "media",
        Some("shot.png"),
        Some("image/png"),
        &png_bytes(320, 180, 65536),
    );
    f.start(&[image, late], key)
        .finish(StatusCode::PAYLOAD_TOO_LARGE, false)
        .await;
    f.settled(0).await;
    let [metadata, media] = video(MIB);
    let [_, extra] = video(24);
    let duplicate = f
        .start(&[metadata, media, extra], key)
        .finish(StatusCode::UNPROCESSABLE_ENTITY, false)
        .await;
    assert!(duplicate.to_string().contains("duplicate"));
    f.settled(0).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn completed_video_replay_and_new_capture_share_one_blob() {
    let Some(db) = migrated_test_db_or_skip("stream_replay").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let parts = video(4 * MIB);
    let digest = format!("sha256:{:x}", Sha256::digest(&parts[1].data));
    let mut upload = f.start(&parts, "stream-first");
    upload.prefix(3 * MIB).await;
    let first = upload.finish(StatusCode::OK, false).await;
    assert_eq!(first["capture"]["media"]["sha256"], digest);
    assert_eq!(first["capture"]["media"]["size_bytes"], 4 * MIB);
    f.settled(1).await;
    let replay = f
        .start(&parts, "stream-first")
        .finish(StatusCode::OK, true)
        .await;
    assert_eq!(first, replay);
    f.settled(1).await;
    let second = f
        .start(&parts, "stream-second")
        .finish(StatusCode::OK, false)
        .await;
    assert_ne!(first["capture"]["id"], second["capture"]["id"]);
    f.settled(2).await;
    let keys: Vec<String> = sqlx::query_scalar("SELECT DISTINCT storage_key FROM artifacts")
        .fetch_all(&f.app.pool)
        .await
        .unwrap();
    assert_eq!(keys.len(), 1);
    assert!(fs::read(f.app.artifact_root.join(&keys[0])).unwrap() == parts[1].data);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn raw_trace_stays_off_disk_until_redaction() {
    let Some(db) = migrated_test_db_or_skip("stream_trace").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let mut raw = trace_document_with_secrets();
    raw.resize(8192, b' ');
    let mut upload = f.start(
        &[
            text_part("metadata", &trace_metadata(320, 200).to_string()),
            file_part("trace", Some("trace.json"), Some("application/json"), &raw),
        ],
        "stream-trace",
    );
    upload.prefix(4096).await;
    upload.prefix(2048).await;
    f.unlocked().await;
    assert_eq!(f.temp_sizes(), [] as [u64; 0]);
    upload.finish(StatusCode::OK, false).await;
    f.settled(1).await;
    let key: String = sqlx::query_scalar("SELECT storage_key FROM artifacts")
        .fetch_one(&f.app.pool)
        .await
        .unwrap();
    let stored = fs::read_to_string(f.app.artifact_root.join(key)).unwrap();
    assert!(!stored.contains("TEST_"));
    let trace: Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(trace["network"][0]["status"], 401);
    assert!(trace["network"][0].get("headers").is_none());
    db.cleanup().await.unwrap();
}
