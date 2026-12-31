//! Annotated evidence through multipart upload, replay and authorized artifact reads.

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
#[path = "support/mod.rs"]
mod support;

use atrium_server::visual::{VisualConfig, install_visual_config};
use axum::http::{HeaderMap, Method, StatusCode};
use p2_07_support::{
    Session, TestResponse, bearer_headers, create_pat, login, seed_account, seed_project, send_json,
};
use p5_support::{
    P5App, annotation_rect, count_rows, create_task, default_app, screenshot_metadata,
    upload_capture,
};
use serde_json::{Value, json};
use support::db::{TestDatabase, migrated_test_db_or_skip};
use uuid::Uuid;

const BASE: [u8; 4] = [12, 34, 56, 128];
const NOTE: &str = "Panel only: move the submit button";
// Production skips optional work when both decoder slots are busy.
static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

fn png() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 512, 256);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .add_text_chunk("Comment".into(), "Private screenshot title".into())
        .unwrap();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&BASE.repeat(512 * 256)).unwrap();
    writer.finish().unwrap();
    bytes
}

fn marked() -> Value {
    let mut rect = annotation_rect(0.25, 0.25, 0.5, 0.5, Some(NOTE));
    rect["style"]["stroke_width"] = json!(4.0 / 256.0);
    screenshot_metadata(512, 256, vec![rect])
}

fn id(value: &Value) -> Uuid {
    Uuid::parse_str(value.as_str().unwrap()).unwrap()
}

fn derived<'a>(summary: &'a Value, kind: &str) -> &'a Value {
    summary["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["kind"] == kind)
        .unwrap_or_else(|| panic!("missing {kind} in {summary}"))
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
        install_visual_config(VisualConfig::from_lookup(|key| {
            matches!(
                key,
                "ATRIUM_VISUAL_PNG_THUMBNAILS" | "ATRIUM_VISUAL_PNG_ANNOTATED"
            )
            .then(|| "1".into())
        }));
        let app = default_app(db);
        let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
        let project = seed_project(&app.pool, "marked", owner).await;
        let session = login(&app, "owner@example.test").await;
        Self {
            app,
            project,
            owner,
            session,
            bytes: png(),
        }
    }

    async fn submit(&self, meta: &Value, key: &str) -> Value {
        let _slot = SLOTS.acquire().await.unwrap();
        let response = upload_capture(
            &self.app,
            self.project,
            &self.session.mutation_headers(),
            meta,
            Some(&self.bytes),
            None,
            Some(key),
            "screen.png",
            Some("image/png"),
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

    async fn corrupt(&self, artifact: Uuid) -> impl FnOnce() + use<> {
        let key: String = sqlx::query_scalar("SELECT storage_key FROM artifacts WHERE id=$1")
            .bind(artifact)
            .fetch_one(&self.app.pool)
            .await
            .unwrap();
        let path = self.app.artifact_root.join(key);
        let original = std::fs::read(&path).unwrap();
        let mut damaged = original.clone();
        damaged[0] ^= 1;
        std::fs::write(&path, damaged).unwrap();
        move || std::fs::write(path, original).unwrap()
    }
}

fn check_png(bytes: &[u8]) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let frame = reader.next_frame(&mut pixels).unwrap();
    reader.finish().unwrap();
    assert_eq!((frame.width, frame.height), (512, 256));
    assert_eq!(frame.color_type, png::ColorType::Rgba);
    assert_eq!(frame.bit_depth, png::BitDepth::Eight);
    // No ancillary chunks, including text before or after the image.
    let mut chunks = &bytes[8..];
    while !chunks.is_empty() {
        let len = u32::from_be_bytes(chunks[..4].try_into().unwrap()) as usize;
        assert!(matches!(&chunks[4..8], b"IHDR" | b"IDAT" | b"IEND"));
        chunks = &chunks[len + 12..];
    }
    // Check the whole canvas outside the four rounded joins. Neither the
    // panel note nor any other label belongs on this rectangle.
    let (rgba, remainder) = pixels.as_chunks::<4>();
    assert_eq!(remainder, &[] as &[u8]);
    for (i, &pixel) in rgba.iter().enumerate() {
        let (x, y) = (i % 512, i / 512);
        let vertical = (126..130).contains(&x) || (382..386).contains(&x);
        let horizontal = (62..66).contains(&y) || (190..194).contains(&y);
        if vertical && horizontal {
            continue;
        }
        let stroke = vertical && (64..192).contains(&y) || horizontal && (128..384).contains(&x);
        assert_eq!(
            pixel,
            if stroke { [20, 184, 166, 255] } else { BASE },
            "at {x},{y}"
        );
    }
}

#[tokio::test]
async fn annotated_task_upload_and_replay_keep_only_original_evidence() {
    let Some(db) = migrated_test_db_or_skip("annotated_task").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    let task = create_task(
        pool,
        f.project,
        f.owner,
        atrium_core::TaskKind::VisualTask,
        "Check layout",
    )
    .await;
    let mut meta = marked();
    meta["task_id"] = json!(task);
    let body = f.submit(&meta, "annotated-replay-01").await;
    let capture = &body["capture"];
    let summary = &capture["derivation"];
    let annotated = derived(summary, "annotated_png");
    let thumb = derived(summary, "thumbnail");
    assert_eq!(summary["artifacts"].as_array().unwrap().len(), 2);
    assert_eq!(summary["status"], "ready");
    assert_eq!(summary, &body["round"]["derivation"]);
    assert_eq!(capture["annotations"][0]["note"], NOTE);
    let original = id(&capture["media"]["artifact_id"]);
    let artifact = id(&annotated["artifact_id"]);
    for item in [thumb, annotated] {
        assert_eq!(id(&item["source_artifact_id"]), original);
    }
    assert_eq!(annotated["mime"], "image/png");
    assert_eq!(annotated["width"], 512);
    assert_eq!(annotated["height"], 256);
    assert_eq!(body["uploaded_parts"].as_array().unwrap().len(), 1);
    assert_eq!(body["round"]["artifacts"].as_array().unwrap().len(), 1);
    assert_eq!(body, f.submit(&meta, "annotated-replay-01").await);
    assert_eq!(count_rows(pool, "artifacts").await, 3);
    assert_eq!(count_rows(pool, "visual_derived_artifacts").await, 2);
    assert_eq!(count_rows(pool, "visual_round_artifacts").await, 1);
    let linked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM visual_derived_artifacts d
         JOIN artifacts a ON a.id=d.artifact_id AND a.project_id=d.project_id
         JOIN artifacts s ON s.id=d.source_artifact_id AND s.project_id=d.project_id
         JOIN visual_round_artifacts e ON e.round_id=d.round_id AND e.artifact_id=s.id
         WHERE d.capture_id=$1 AND d.round_id=$2 AND d.project_id=$3 AND s.id=$4
         AND a.task_id=$5 AND s.task_id=$5 AND d.status='ready' AND a.source='visual'
         AND a.retention_until IS NOT DISTINCT FROM s.retention_until
         AND ((d.kind='annotated_png' AND a.id=$6 AND a.kind='capture_annotated_png' AND a.filename='annotated.png')
           OR (d.kind='thumbnail' AND a.id=$7 AND a.kind='capture_thumbnail'))")
        .bind(id(&capture["id"])).bind(id(&body["round"]["id"])).bind(f.project)
        .bind(original).bind(task).bind(artifact).bind(id(&thumb["artifact_id"]))
        .fetch_one(pool).await.unwrap();
    assert_eq!(linked, 2);
    let download = f.read(&format!("/api/v1/artifacts/{artifact}")).await;
    assert_eq!(annotated["size_bytes"], download.bytes.len());
    assert_eq!(
        annotated["sha256"],
        atrium_server::artifacts::content_sha256(&download.bytes)
    );
    check_png(&download.bytes);
    assert_eq!(
        f.read(&format!("/api/v1/artifacts/{original}")).await.bytes,
        f.bytes
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn missing_or_corrupt_blobs_hide_only_dependent_references() {
    let Some(db) = migrated_test_db_or_skip("annotated_loss").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let meta = marked();
    let body = f.submit(&meta, "annotated-damage-01").await;
    let summary = &body["capture"]["derivation"];
    let annotated = derived(summary, "annotated_png");
    let thumb = derived(summary, "thumbnail");
    let source = id(&annotated["source_artifact_id"]);
    let capture = id(&body["capture"]["id"]);
    let path = format!("/api/v1/captures/{capture}/derivations");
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
    let artifact = format!("/api/v1/artifacts/{}", id(&annotated["artifact_id"]));
    for uri in [&artifact, &path] {
        assert_eq!(
            f.get(uri, bearer_headers(&token)).await.status,
            StatusCode::NOT_FOUND
        );
    }
    for (lost, kept) in [(annotated, thumb), (thumb, annotated)] {
        let lost_id = id(&lost["artifact_id"]);
        let restore = f.app.lose_blob(lost_id).await;
        let remaining = f.read(&path).await.body;
        assert_eq!(remaining["status"], "ready");
        assert_eq!(remaining["artifacts"], json!([kept]));
        let replay = f.submit(&meta, "annotated-damage-01").await;
        assert_eq!(replay["capture"]["derivation"], remaining);
        assert_eq!(replay["round"]["derivation"], remaining);
        restore();
        let restore = f.corrupt(lost_id).await;
        assert_eq!(f.read(&path).await.body, remaining);
        assert_eq!(
            f.get(
                &format!("/api/v1/artifacts/{lost_id}"),
                f.session.read_headers()
            )
            .await
            .status,
            StatusCode::NOT_FOUND
        );
        f.read(&format!("/api/v1/artifacts/{}", id(&kept["artifact_id"])))
            .await;
        restore();
    }
    let restore = f.app.lose_blob(source).await;
    assert_eq!(f.read(&path).await.body["status"], "unavailable");
    assert_eq!(
        f.get(&artifact, f.session.read_headers()).await.status,
        StatusCode::NOT_FOUND
    );
    restore();
    let restore = f.corrupt(source).await;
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
    restore();
    assert_eq!(f.read(&path).await.body, *summary);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn empty_annotations_and_partial_quota_preserve_thumbnail_and_original() {
    let Some(db) = migrated_test_db_or_skip("annotated_quota").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let plain = f
        .submit(&screenshot_metadata(512, 256, vec![]), "annotated-empty-01")
        .await;
    assert_eq!(count_rows(&f.app.pool, "artifacts").await, 2);
    // Two remaining slots: the second original and its thumbnail fit.
    sqlx::query("INSERT INTO project_artifact_quotas(project_id,max_count) VALUES ($1,4)")
        .bind(f.project)
        .execute(&f.app.pool)
        .await
        .unwrap();
    let meta = marked();
    let limited = f.submit(&meta, "annotated-quota-01").await;
    assert_eq!(limited, f.submit(&meta, "annotated-quota-01").await);
    assert_eq!(limited["capture"]["annotations"][0]["note"], NOTE);
    for receipt in [&plain, &limited] {
        let capture = &receipt["capture"];
        let summary = &capture["derivation"];
        assert_eq!(summary["status"], "ready");
        assert_eq!(summary["artifacts"].as_array().unwrap().len(), 1);
        assert_eq!(summary["artifacts"][0]["kind"], "thumbnail");
        let original = id(&capture["media"]["artifact_id"]);
        assert_eq!(
            f.read(&format!("/api/v1/artifacts/{original}")).await.bytes,
            f.bytes
        );
    }
    assert_eq!(count_rows(&f.app.pool, "artifacts").await, 4);
    assert_eq!(count_rows(&f.app.pool, "visual_derived_artifacts").await, 2);
    assert_eq!(count_rows(&f.app.pool, "visual_round_artifacts").await, 2);
    db.cleanup().await.unwrap();
}
