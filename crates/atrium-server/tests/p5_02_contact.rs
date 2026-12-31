//! Synthetic VP8 evidence through multipart upload, PostgreSQL and artifact reads.

#![cfg(target_os = "linux")]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "p4_01_support/mod.rs"]
mod p4_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
#[path = "support/mod.rs"]
mod support;

use std::process::Command;

use atrium_server::visual::{VisualConfig, install_visual_config};
use axum::http::{HeaderMap, Method, StatusCode};
use p2_07_support::{
    Session, TestResponse, bearer_headers, create_pat, login, seed_account, seed_project, send_json,
};
use p5_support::{P5App, count_rows, create_task, default_app, upload_capture, video_metadata};
use serde_json::{Value, json};
use support::db::TestDatabase;
use uuid::Uuid;

const TIMES: [u32; 4] = [0, 250, 500, 750];
// The optional decoder deliberately skips concurrent work.
static SLOT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn video(pts: &str) -> Vec<u8> {
    let output = Command::new("/usr/bin/ffmpeg")
        .env_clear()
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            &format!(
                "color=red:s=320x180:r=4:d=0.25[a];color=lime:s=320x180:r=4:d=0.25[b];\
             color=blue:s=320x180:r=4:d=0.25[c];color=white:s=320x180:r=4:d=0.25[d];\
             [a][b][c][d]concat=n=4:v=1:a=0,setpts={pts}/(4*TB)"
            ),
            "-fps_mode",
            "passthrough",
            "-c:v",
            "libvpx",
            "-g",
            "1",
            "-threads",
            "1",
            "-f",
            "webm",
            "pipe:1",
        ])
        .output()
        .expect("FFmpeg with libvpx required");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn metadata() -> Value {
    let mut meta = video_metadata(320, 180, 1000, vec![]);
    meta["media"]["fps"] = json!(4.0);
    meta["media"]["frame_count"] = json!(4);
    meta
}

fn id(value: &Value) -> Uuid {
    Uuid::parse_str(value.as_str().unwrap()).unwrap()
}

fn check_grid(bytes: &[u8]) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let frame = reader.next_frame(&mut pixels).unwrap();
    reader.finish().unwrap();
    assert_eq!((frame.width, frame.height), (320, 180));
    assert_eq!(frame.bit_depth, png::BitDepth::Eight);
    assert!(matches!(
        frame.color_type,
        png::ColorType::Rgb | png::ColorType::Rgba
    ));
    let colors = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];
    for (i, pixel) in pixels.chunks_exact(frame.color_type.samples()).enumerate() {
        let (x, y) = (i % 320, i / 320);
        let expected = colors[2 * (y / 90) + x / 160];
        for (&channel, target) in pixel.iter().zip(expected) {
            assert!(channel.abs_diff(target) < 10, "{x},{y}: {pixel:?}");
        }
        assert_eq!(pixel.get(3).copied().unwrap_or(255), 255);
    }
}

struct Fixture {
    app: P5App,
    project: Uuid,
    owner: Uuid,
    session: Session,
    bytes: Vec<u8>,
}

impl Fixture {
    async fn new(db: &TestDatabase) -> Self {
        Self::with_pts(db, "N").await
    }

    async fn with_pts(db: &TestDatabase, pts: &str) -> Self {
        install_visual_config(VisualConfig::from_lookup(|key| {
            (key == "ATRIUM_VISUAL_WEBM_CONTACT_SHEETS").then(|| "1".into())
        }));
        let app = default_app(db);
        let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
        let project = seed_project(&app.pool, "contact", owner).await;
        let session = login(&app, "owner@example.test").await;
        Self {
            app,
            project,
            owner,
            session,
            bytes: video(pts),
        }
    }

    async fn submit(&self, meta: &Value, key: &str) -> Value {
        let _slot = SLOT.lock().await;
        let response = upload_capture(
            &self.app,
            self.project,
            &self.session.mutation_headers(),
            meta,
            Some(&self.bytes),
            None,
            Some(key),
            "colors.webm",
            Some("video/webm"),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    }

    async fn get(&self, path: &str, headers: HeaderMap) -> TestResponse {
        send_json(&self.app, Method::GET, path, headers, None).await
    }

    async fn read(&self, path: &str) -> TestResponse {
        let response = self.get(path, self.session.read_headers()).await;
        assert_eq!(response.status, StatusCode::OK, "{path}: {}", response.text);
        response
    }

    async fn check_original(&self, body: &Value) {
        let media = &body["capture"]["media"];
        assert_eq!(media["mime"], "video/webm");
        let path = format!("/api/v1/artifacts/{}", id(&media["artifact_id"]));
        assert_eq!(self.read(&path).await.bytes, self.bytes);
    }
}

#[tokio::test]
#[ignore = "requires PostgreSQL, Linux user namespaces, bubblewrap, prlimit and FFmpeg with libvpx"]
async fn streaming_webm_keeps_last_pts_at_duration() {
    check_end("N", TIMES).await;
}

#[tokio::test]
#[ignore = "requires PostgreSQL, Linux user namespaces, bubblewrap, prlimit and FFmpeg with libvpx"]
async fn streaming_webm_keeps_last_pts_at_ten_second_cap() {
    check_end("floor(N*40/3)", [0, 3250, 6500, 10_000]).await;
}

async fn check_end(pts: &str, times: [u32; 4]) {
    let db = TestDatabase::create_migrated().await.unwrap();
    let f = Fixture::with_pts(&db, pts).await;
    let duration = times[3];
    let mut meta = metadata();
    let task = create_task(
        &f.app.pool,
        f.project,
        f.owner,
        atrium_core::TaskKind::VisualTask,
        "Check final frame",
    )
    .await;
    meta["task_id"] = json!(task);
    let key = format!("contact-end-{duration}");
    meta["media"]["duration_ms"] = json!(duration);
    let body = f.submit(&meta, &key).await;
    let capture = &body["capture"];
    let stored: Option<Value> = sqlx::query_scalar(
        "SELECT metadata->'timestamps_ms' FROM visual_derived_artifacts
         WHERE capture_id=$1 AND kind='contact_sheet' AND status='ready'",
    )
    .bind(id(&capture["id"]))
    .fetch_optional(&f.app.pool)
    .await
    .unwrap();
    assert_eq!(stored, Some(json!(times)));
    let summary = &capture["derivation"];
    assert_eq!(summary["status"], "ready", "{summary}");
    let item = &summary["artifacts"][0];
    assert_eq!(item["timestamps_ms"], json!(times));
    assert_eq!(capture["media"]["duration_ms"], duration);
    assert_eq!(&body["round"]["derivation"], summary);
    let sheet = id(&item["artifact_id"]);
    let variant = preview_reference(&f, sheet).await;
    check_reads(&f, &body, task, variant, summary).await;
    assert_eq!(body, f.submit(&meta, &key).await);
    f.check_original(&body).await;

    // Test persisted metadata independently of the decoder, including direct
    // artifact reads that never deserialize the capture's derivation summary.
    sqlx::query(
        "UPDATE visual_derived_artifacts
         SET metadata=jsonb_set(metadata, '{timestamps_ms,3}', $2) WHERE artifact_id=$1",
    )
    .bind(sheet)
    .bind(json!(duration + 1))
    .execute(&f.app.pool)
    .await
    .unwrap();
    let replay = f.submit(&meta, &key).await;
    let unavailable = &replay["capture"]["derivation"];
    assert_eq!(unavailable["status"], "unavailable");
    assert_eq!(unavailable["artifacts"], json!([]));
    assert_eq!(&replay["round"]["derivation"], unavailable);
    check_reads(&f, &body, task, variant, unavailable).await;
    f.check_original(&replay).await;

    // Same real packets, but the final PTS now exceeds the upload duration.
    meta["media"]["duration_ms"] = json!(duration - 1);
    let short = f.submit(&meta, "contact-short-01").await;
    assert_eq!(short["capture"]["derivation"]["status"], "unavailable");
    assert_eq!(count_rows(&f.app.pool, "visual_derived_artifacts").await, 1);
    f.check_original(&short).await;
    db.cleanup().await.unwrap();
}

async fn preview_reference(f: &Fixture, sheet: Uuid) -> Uuid {
    let task = create_task(
        &f.app.pool,
        f.project,
        f.owner,
        atrium_core::TaskKind::DesignStudy,
        "Review",
    )
    .await;
    let variant = p5_support::new_id();
    sqlx::query(
        "WITH study AS (
            INSERT INTO design_studies(id,project_id,task_id,title,created_by)
            VALUES ($1,$2,$3,'Review',$4) RETURNING id
         ), round AS (
            INSERT INTO design_rounds(id,study_id,round_number)
            SELECT $5,id,1 FROM study RETURNING id,study_id
         )
         INSERT INTO design_variants(id,study_id,round_id,variant_key,name,viewport,preview_artifact_id)
         SELECT $6,study_id,id,'sample','Sample','{}',$7 FROM round",
    )
    .bind(p5_support::new_id())
    .bind(f.project)
    .bind(task)
    .bind(f.owner)
    .bind(p5_support::new_id())
    .bind(variant)
    .bind(sheet)
    .execute(&f.app.pool)
    .await
    .unwrap();
    variant
}

async fn check_reads(f: &Fixture, body: &Value, task: Uuid, variant: Uuid, expected: &Value) {
    let capture = format!("/api/v1/captures/{}", id(&body["capture"]["id"]));
    let round = format!("/api/v1/rounds/{}", id(&body["round"]["id"]));
    let project = format!("/api/v1/projects/{}", f.project);
    let item = &body["capture"]["derivation"]["artifacts"][0];
    let sheet = id(&item["artifact_id"]);
    let artifact = format!("/api/v1/artifacts/{sheet}");
    let design = format!("/api/v1/design/variants/{variant}");
    let summary = f.read(&format!("{capture}/derivations")).await.body;
    assert_eq!(&summary, expected);
    for path in [capture, round] {
        assert_eq!(&f.read(&path).await.body["derivation"], expected, "{path}");
    }
    for path in [
        format!("{project}/captures"),
        format!("/api/v1/tasks/{task}/rounds"),
    ] {
        assert_eq!(
            &f.read(&path).await.body["items"][0]["derivation"],
            expected,
            "{path}"
        );
    }
    let list = f
        .read(&format!("{project}/artifacts?kind=capture_contact_sheet"))
        .await
        .body;
    if expected["status"] == "ready" {
        assert_eq!(list["items"][0]["id"], item["artifact_id"]);
        f.read(&format!("{artifact}/metadata")).await;
        let download = f.read(&artifact).await.bytes;
        assert_eq!(
            atrium_server::artifacts::content_sha256(&download),
            item["sha256"]
        );
        for path in [artifact, design] {
            let descriptor = f.read(&format!("{path}/preview/descriptor")).await.body;
            assert_eq!(descriptor["sha256"], item["sha256"]);
            assert_eq!(f.read(&format!("{path}/preview")).await.bytes, download);
        }
        check_grid(&download);
    } else {
        assert_eq!(list["items"], json!([]));
        for path in [
            format!("{artifact}/metadata"),
            format!("{artifact}/preview"),
            format!("{artifact}/preview/descriptor"),
            format!("{design}/preview"),
            format!("{design}/preview/descriptor"),
            artifact,
        ] {
            assert_eq!(
                f.get(&path, f.session.read_headers()).await.status,
                StatusCode::NOT_FOUND,
                "{path}"
            );
        }
    }
    let token = p4_support::create_agent_token(
        &f.app.pool,
        f.owner,
        &[f.project],
        &["worker:execute"],
        None,
    )
    .await;
    let worker = format!("/api/v1/worker/artifacts/{sheet}");
    assert_eq!(
        f.get(&worker, bearer_headers(&token)).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL, Linux user namespaces, bubblewrap, prlimit and FFmpeg with libvpx"]
async fn task_video_persists_one_contact_sheet_and_replays_original_evidence() {
    let db = TestDatabase::create_migrated().await.unwrap();
    let f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    let task = create_task(
        pool,
        f.project,
        f.owner,
        atrium_core::TaskKind::VisualTask,
        "Check playback",
    )
    .await;
    let mut meta = metadata();
    meta["task_id"] = json!(task);
    let body = f.submit(&meta, "contact-replay-01").await;
    let capture = &body["capture"];
    let summary = &capture["derivation"];
    assert_eq!(summary["status"], "ready", "{summary}");
    assert_eq!(summary, &body["round"]["derivation"]);
    assert_eq!(summary["artifacts"].as_array().unwrap().len(), 1);
    let item = &summary["artifacts"][0];
    let source = id(&capture["media"]["artifact_id"]);
    let sheet = id(&item["artifact_id"]);
    assert_eq!(id(&item["source_artifact_id"]), source);
    assert_eq!(item["kind"], "contact_sheet");
    assert_eq!(item["width"], 320);
    assert_eq!(item["height"], 180);
    assert_eq!(item["timestamps_ms"], json!(TIMES));
    assert_eq!(item["mime"], "image/png");
    assert_eq!(body["uploaded_parts"].as_array().unwrap().len(), 1);
    assert_eq!(body["round"]["artifacts"].as_array().unwrap().len(), 1);
    assert_eq!(body["round"]["artifacts"][0]["kind"], "video");
    assert_eq!(body, f.submit(&meta, "contact-replay-01").await);
    assert_eq!(count_rows(pool, "artifacts").await, 2);
    assert_eq!(count_rows(pool, "visual_derived_artifacts").await, 1);
    assert_eq!(count_rows(pool, "visual_round_artifacts").await, 1);
    let stored: Value = sqlx::query_scalar(
        "SELECT d.metadata FROM visual_derived_artifacts d
         JOIN artifacts a ON a.id=d.artifact_id AND a.project_id=d.project_id
         JOIN artifacts s ON s.id=d.source_artifact_id AND s.project_id=d.project_id
         JOIN visual_round_artifacts e ON e.round_id=d.round_id AND e.artifact_id=s.id
         WHERE d.capture_id=$1 AND d.round_id=$2 AND d.project_id=$3 AND s.id=$4
         AND a.task_id=$5 AND s.task_id=$5 AND a.id=$6 AND d.status='ready'
         AND d.kind='contact_sheet' AND a.kind='capture_contact_sheet' AND a.source='visual'
         AND a.filename='contact-sheet.png' AND a.mime='image/png' AND s.mime='video/webm'
         AND a.retention_until IS NOT DISTINCT FROM s.retention_until",
    )
    .bind(id(&capture["id"]))
    .bind(id(&body["round"]["id"]))
    .bind(f.project)
    .bind(source)
    .bind(task)
    .bind(sheet)
    .fetch_one(pool)
    .await
    .unwrap();
    for field in ["width", "height", "timestamps_ms"] {
        assert_eq!(stored[field], item[field]);
    }
    let download = f.read(&format!("/api/v1/artifacts/{sheet}")).await;
    assert_eq!(item["size_bytes"], download.bytes.len());
    assert_eq!(
        item["sha256"],
        atrium_server::artifacts::content_sha256(&download.bytes)
    );
    check_grid(&download.bytes);
    f.check_original(&body).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
#[ignore = "requires PostgreSQL, Linux user namespaces, bubblewrap, prlimit and FFmpeg with libvpx"]
async fn contact_sheet_requires_project_access_and_both_intact_blobs() {
    let db = TestDatabase::create_migrated().await.unwrap();
    let f = Fixture::new(&db).await;
    let meta = metadata();
    let body = f.submit(&meta, "contact-loss-01").await;
    let capture = &body["capture"];
    let summary = &capture["derivation"];
    assert_eq!(summary["status"], "ready", "{summary}");
    let sheet = id(&summary["artifacts"][0]["artifact_id"]);
    let source = id(&capture["media"]["artifact_id"]);
    let path = format!("/api/v1/captures/{}/derivations", id(&capture["id"]));
    let artifact = format!("/api/v1/artifacts/{sheet}");
    let other = seed_project(&f.app.pool, "other", f.owner).await;
    let token = create_pat(
        &f.app.pool,
        f.owner,
        &[other],
        &["artifact:read", "capture:read", "task:read"],
        true,
        "Other",
    )
    .await;
    for uri in [&artifact, &path] {
        assert_eq!(
            f.get(uri, bearer_headers(&token)).await.status,
            StatusCode::NOT_FOUND
        );
    }
    for lost in [sheet, source] {
        let key: String = sqlx::query_scalar("SELECT storage_key FROM artifacts WHERE id=$1")
            .bind(lost)
            .fetch_one(&f.app.pool)
            .await
            .unwrap();
        let file = f.app.artifact_root.join(key);
        let original = std::fs::read(&file).unwrap();
        let mut damaged = original.clone();
        damaged[0] ^= 1;
        for corrupt in [false, true] {
            if corrupt {
                std::fs::write(&file, &damaged).unwrap();
            } else {
                std::fs::remove_file(&file).unwrap();
            }
            let unavailable = f.read(&path).await.body;
            assert_eq!(unavailable["status"], "unavailable");
            assert_eq!(unavailable["artifacts"], json!([]));
            for suffix in ["", "/metadata", "/preview"] {
                assert_eq!(
                    f.get(&format!("{artifact}{suffix}"), f.session.read_headers())
                        .await
                        .status,
                    StatusCode::NOT_FOUND
                );
            }
            if lost == sheet {
                let replay = f.submit(&meta, "contact-loss-01").await;
                assert_eq!(replay["capture"]["derivation"], unavailable);
                assert_eq!(replay["round"]["derivation"], unavailable);
                f.check_original(&replay).await;
            }
            std::fs::write(&file, &original).unwrap();
            assert_eq!(f.read(&path).await.body, *summary);
        }
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
#[ignore = "requires PostgreSQL, Linux user namespaces, bubblewrap, prlimit and FFmpeg with libvpx"]
async fn invalid_stored_timestamps_hide_the_sheet_but_keep_the_video_readable() {
    let db = TestDatabase::create_migrated().await.unwrap();
    let f = Fixture::new(&db).await;
    let meta = metadata();
    let body = f.submit(&meta, "contact-times-01").await;
    let capture = &body["capture"];
    let path = format!("/api/v1/captures/{}/derivations", id(&capture["id"]));
    let sheet = id(&capture["derivation"]["artifacts"][0]["artifact_id"]);
    assert_eq!(capture["media"]["duration_ms"], 1000);
    let download = format!("/api/v1/artifacts/{sheet}");
    let details = format!("{download}/metadata");
    f.read(&download).await;
    f.read(&details).await;
    let mut exposed = Vec::new();
    for times in [
        json!([0, 250, 500, 1001]),
        json!([0, 250, 500, 1500]),
        json!([0, 250, 500]),
        json!([0, 250, 500, 750, 900]),
        json!([0, "250", 500, 750]),
        json!([0, 250, 500.5, 750]),
        json!([-1, 250, 500, 750]),
        json!([null, 250, 500, 750]),
        json!({"0": 0, "1": 250, "2": 500, "3": 750}),
        json!(false),
        json!([0, 250, 250, 750]),
        json!([0, 500, 250, 750]),
        json!([0, 250, 500, 10_000]),
    ] {
        sqlx::query(
            "UPDATE visual_derived_artifacts
             SET metadata=jsonb_set(metadata, '{timestamps_ms}', $2) WHERE artifact_id=$1",
        )
        .bind(sheet)
        .bind(&times)
        .execute(&f.app.pool)
        .await
        .unwrap();
        let summary = f.read(&path).await.body;
        if summary["status"] != "unavailable" || summary["artifacts"] != json!([]) {
            exposed.push(format!("{times}: derivations {}", summary["status"]));
        }
        for uri in [&details, &download] {
            let status = f.get(uri, f.session.read_headers()).await.status;
            if status != StatusCode::NOT_FOUND {
                exposed.push(format!("{times}: {uri} {status}"));
            }
        }
        let replay = f.submit(&meta, "contact-times-01").await;
        assert_eq!(replay["capture"]["derivation"], summary);
        assert_eq!(replay["round"]["derivation"], summary);
        f.check_original(&replay).await;
    }
    db.cleanup().await.unwrap();
    assert!(exposed.is_empty(), "{}", exposed.join("\n"));
}

#[tokio::test]
#[ignore = "requires PostgreSQL, Linux user namespaces, bubblewrap, prlimit and FFmpeg with libvpx"]
async fn streaming_webm_rejects_mismatched_dimensions_before_derivation() {
    let db = TestDatabase::create_migrated().await.unwrap();
    let f = Fixture::new(&db).await;
    let mut wrong = metadata();
    wrong["media"]["width"] = json!(318);
    let response = upload_capture(
        &f.app,
        f.project,
        &f.session.mutation_headers(),
        &wrong,
        Some(&f.bytes),
        None,
        Some("contact-mismatch-01"),
        "colors.webm",
        Some("video/webm"),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        response.body["error"]["details"]["issues"][0]["path"],
        "/media/width"
    );
    for table in [
        "visual_captures",
        "visual_rounds",
        "artifacts",
        "visual_round_artifacts",
        "visual_derived_artifacts",
        "visual_idempotency_keys",
    ] {
        assert_eq!(count_rows(&f.app.pool, table).await, 0, "{table}");
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
#[ignore = "requires PostgreSQL, Linux user namespaces, bubblewrap, prlimit and FFmpeg with libvpx"]
async fn exhausted_preview_quota_preserves_original() {
    let db = TestDatabase::create_migrated().await.unwrap();
    let f = Fixture::new(&db).await;
    sqlx::query("INSERT INTO project_artifact_quotas(project_id,max_count) VALUES ($1,1)")
        .bind(f.project)
        .execute(&f.app.pool)
        .await
        .unwrap();
    let meta = metadata();
    let limited = f.submit(&meta, "contact-quota-01").await;
    assert_eq!(limited, f.submit(&meta, "contact-quota-01").await);
    let summary = &limited["capture"]["derivation"];
    assert_eq!(summary["status"], "unavailable");
    assert_eq!(summary["artifacts"], json!([]));
    assert_eq!(summary, &limited["round"]["derivation"]);
    f.check_original(&limited).await;
    assert_eq!(count_rows(&f.app.pool, "artifacts").await, 1);
    assert_eq!(count_rows(&f.app.pool, "visual_round_artifacts").await, 1);
    assert_eq!(count_rows(&f.app.pool, "visual_derived_artifacts").await, 0);
    db.cleanup().await.unwrap();
}
