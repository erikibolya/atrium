//! Header validation is independent of preview generation.
#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::capture::CaptureKind;
use atrium_server::visual::media::{VisualConfig, detect_and_validate_media};
use axum::http::StatusCode;
use p2_07_support::{login, seed_account, seed_project};
use p5_support::{count_rows, default_app, upload_capture, video_annotation, video_metadata};
use serde_json::json;
use support::db::TestDatabase;

// VisualConfig is process-wide. Restart against the same isolated database and
// artifact root with a stricter header duration limit, without editing receipts.
#[tokio::test]
async fn replay_after_header_limit_change() {
    use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
    use atrium_server::auth::{AuthConfig, PasswordHasher, SystemClock};
    use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
    use std::process::{Command, Stdio};
    use uuid::Uuid;
    const CHILD: &str = "ATRIUM_TEST_VIDEO_REPLAY_CHILD";
    let bytes = webm(&[], Some(2000.0));
    let meta = video_metadata(320, 180, 1000, vec![]);
    let email = "replay@example.test";
    if std::env::var_os(CHILD).is_some() {
        let (url, root, project, receipt): (String, std::path::PathBuf, Uuid, serde_json::Value) =
            serde_json::from_reader(std::io::stdin()).unwrap();
        let mut config = VisualConfig::default();
        config.caps.max_duration_ms = 1500;
        assert!(atrium_server::visual::install_visual_config(config));
        let config =
            ServerConfig::from_lookup(|k| (k == DATABASE_URL_ENV).then(|| url.clone())).unwrap();
        let auth =
            AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
        let pool = sqlx::PgPool::connect(&url).await.unwrap();
        let store = ArtifactStore::new(ArtifactConfig::new(root, 512 * 1024 * 1024));
        let state = atrium_server::AppState::with_auth(
            pool.clone(),
            config,
            auth,
            std::sync::Arc::new(SystemClock),
        )
        .with_artifact_store(store);
        let app = p2_07_support::TestApp {
            router: atrium_server::build_router(state.clone()),
            state,
            pool,
            // The parent owns and cleans the shared root.
            artifact_root: std::env::temp_dir().join(Uuid::now_v7().to_string()),
        };
        let session = login(&app, email).await;
        let send = async |key: &str| {
            upload_capture(
                &app,
                project,
                &session.mutation_headers(),
                &meta,
                Some(&bytes),
                None,
                Some(key),
                "clip.webm",
                Some("video/webm"),
            )
            .await
        };
        send("new-video-key")
            .await
            .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        let replay = send("previous-video-key").await;
        assert_eq!(
            replay.header("x-atrium-idempotent-replay"),
            Some("true"),
            "{}",
            replay.text
        );
        assert_eq!(replay.body, receipt);
        return;
    }
    let Some(db) = support::db::migrated_test_db_or_skip("video_replay").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, email, "owner").await;
    let project = seed_project(&app.pool, "previous", owner).await;
    let session = login(&app, email).await;
    let receipt = upload_capture(
        &app,
        project,
        &session.mutation_headers(),
        &meta,
        Some(&bytes),
        None,
        Some("previous-video-key"),
        "clip.webm",
        Some("video/webm"),
    )
    .await;
    assert_eq!(receipt.status, StatusCode::OK, "{}", receipt.text);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "replay_after_header_limit_change"])
        .env(CHILD, "1")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(
        child.stdin.take().unwrap(),
        &(db.url(), &app.artifact_root, project, receipt.body),
    )
    .unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 1);
    assert_eq!(count_rows(&app.pool, "visual_idempotency_keys").await, 1);
    db.cleanup().await.unwrap();
}

fn element(id: &[u8], data: &[u8]) -> Vec<u8> {
    assert!(data.len() < 127);
    [id, &[0x80 | u8::try_from(data.len()).unwrap()], data].concat()
}

fn webm(extra: &[u8], duration: Option<f64>) -> Vec<u8> {
    let mut bytes = element(b"\x1a\x45\xdf\xa3", b"\x42\x82\x84webm");
    bytes.extend(b"\x18\x53\x80\x67\xff");
    let info = duration.map_or_else(Vec::new, |d| element(b"\x44\x89", &d.to_be_bytes()));
    bytes.extend(element(b"\x15\x49\xa9\x66", &info));
    let mut track = b"\xd7\x81\x01\x73\xc5\x81\x01\x83\x81\x01\x86\x85V_VP8".to_vec();
    track.extend(element(
        b"\xe0",
        &[&b"\xb0\x82\x01\x40\xba\x81\xb4"[..], extra].concat(),
    ));
    bytes.extend(element(b"\x16\x54\xae\x6b", &element(b"\xae", &track)));
    bytes.extend(b"\x1f\x43\xb6\x75\xff\xe7\x81\x00");
    bytes
}

#[test]
fn live_webm_requires_unambiguous_geometry() {
    let config = VisualConfig::default();
    let check =
        |bytes: &[u8]| detect_and_validate_media(CaptureKind::Video, 320, 181, bytes, &config);
    let bytes = webm(&[], None);
    assert_eq!(
        check(&bytes).unwrap_err().code(),
        atrium_server::ErrorCode::ValidationFailed
    );
    for extra in [
        &b"\x54\xaa\x81\x01"[..],
        b"\x54\xb0\x82\x02\x80",
        b"\x76\x70\x80",
        b"\xba\x81\xb4",
    ] {
        check(&webm(extra, None)).unwrap();
    }
    check(&bytes[..bytes.len() - 9]).unwrap();
    let tracks = bytes
        .windows(4)
        .position(|w| w == b"\x16\x54\xae\x6b")
        .unwrap();
    let mut duplicate = bytes.clone();
    duplicate.splice(
        tracks..tracks,
        bytes[tracks..bytes.len() - 8].iter().copied(),
    );
    check(&duplicate).unwrap();
    // Void elements: exhausting the header budget must not use a partial result.
    let mut excessive = bytes.clone();
    excessive.splice(bytes.len() - 8..bytes.len() - 8, [0xec, 0x80].repeat(2048));
    check(&excessive).unwrap();
    let mut audio = bytes;
    let i = audio.windows(3).position(|w| w == [0x83, 0x81, 1]).unwrap();
    audio[i + 2] = 2;
    check(&audio).unwrap();
}

#[tokio::test]
async fn known_duration_bounds_annotations_before_commit() {
    let Some(db) = support::db::migrated_test_db_or_skip("video_header_annotations").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "timeline", owner).await;
    let session = login(&app, "owner@example.test").await;
    let template = video_annotation(0, None);
    let submit = async |bytes: &[u8], time: serde_json::Value, key: &str| {
        let mut marker = if key == "timeline-01" {
            template.clone()
        } else {
            video_annotation(0, None)
        };
        marker["time"] = time;
        upload_capture(
            &app,
            project,
            &session.mutation_headers(),
            &video_metadata(320, 180, 5000, vec![marker]),
            Some(bytes),
            None,
            Some(key),
            "clip.webm",
            Some("video/webm"),
        )
        .await
    };
    let bytes = webm(&[], Some(1000.0));
    for time in [json!({"at_ms":1001}), json!({"start_ms":1,"end_ms":1001})] {
        let response = submit(&bytes, time, "timeline-01").await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(
            response.body["error"]["details"]["issues"][0]["path"]
                .as_str()
                .unwrap()
                .starts_with("/annotations/0/time")
        );
        for table in [
            "visual_captures",
            "visual_rounds",
            "visual_annotations",
            "artifacts",
            "visual_idempotency_keys",
        ] {
            assert_eq!(count_rows(&app.pool, table).await, 0, "{table}");
        }
    }
    let receipt = submit(&bytes, json!({"at_ms":1000}), "timeline-01").await;
    assert_eq!(receipt.status, StatusCode::OK, "{}", receipt.text);
    let replay = submit(&bytes, json!({"at_ms":1000}), "timeline-01").await;
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(receipt.body, replay.body);
    // The existing receipt is checked before applying new header constraints.
    let conflict = submit(&bytes, json!({"at_ms":1001}), "timeline-01").await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    let original =
        serde_json::from_value(receipt.body["capture"]["media"]["artifact_id"].clone()).unwrap();
    let restore = app.lose_blob(original).await;
    let unavailable = submit(&bytes, json!({"at_ms":1000}), "timeline-01").await;
    unavailable.assert_error(StatusCode::CONFLICT, "conflict");
    restore();
    assert_eq!(
        receipt.body,
        submit(&bytes, json!({"at_ms":1000}), "timeline-01")
            .await
            .body
    );
    let live = submit(&webm(&[], None), json!({"at_ms":4500}), "timeline-02").await;
    assert_eq!(live.status, StatusCode::OK, "{}", live.text);
    assert_eq!(count_rows(&app.pool, "visual_annotations").await, 2);
    let over = submit(
        &webm(&[], Some(60_001.0)),
        json!({"at_ms":1}),
        "timeline-03",
    )
    .await;
    over.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        over.body["error"]["details"]["issues"][0]["path"],
        "/media/duration_ms"
    );
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 2);
    db.cleanup().await.unwrap();
}

#[tokio::test]
#[ignore = "requires isolated PostgreSQL and FFmpeg"]
async fn mp4_with_trailing_moov_and_audio_first() {
    let db = TestDatabase::create_migrated().await.unwrap();
    let app = default_app(&db);
    let path = app.artifact_root.join("clip.mp4");
    std::fs::create_dir_all(&app.artifact_root).unwrap();
    let status = std::process::Command::new("/usr/bin/ffmpeg")
        .env_clear()
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=d=1",
            "-f",
            "lavfi",
            "-i",
            "color=red:s=320x180:r=4:d=1",
            "-map",
            "0:a",
            "-map",
            "1:v",
            "-c:v",
            "mpeg4",
            "-threads",
            "1",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let bytes = std::fs::read(path).unwrap();
    let pos = |kind: &[u8]| bytes.windows(4).position(|w| w == kind).unwrap();
    assert!(pos(b"mdat") < pos(b"moov") && pos(b"soun") < pos(b"vide"));
    let config = VisualConfig::default();
    let check =
        |w, data: &[u8]| detect_and_validate_media(CaptureKind::Video, w, 180, data, &config);
    check(320, &bytes).unwrap();
    assert_eq!(
        check(318, &bytes).unwrap_err().code(),
        atrium_server::ErrorCode::ValidationFailed
    );
    check(318, &bytes[..bytes.len() - 1]).unwrap();
    let mut transformed = bytes.clone();
    let matrix = bytes.windows(4).rposition(|w| w == b"tkhd").unwrap() + 4 + 40;
    transformed[matrix + 1] = 0;
    check(318, &transformed).unwrap();
    let mut scaled = bytes.clone();
    scaled[pos(b"pasp") + 7] = 2;
    check(318, &scaled).unwrap();
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "movie", owner).await;
    let session = login(&app, "owner@example.test").await;
    let response = upload_capture(
        &app,
        project,
        &session.mutation_headers(),
        &video_metadata(320, 180, 5000, vec![video_annotation(1500, None)]),
        Some(&bytes),
        None,
        None,
        "clip.mp4",
        Some("video/mp4"),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        response.body["error"]["details"]["issues"][0]["path"],
        "/annotations/0/time"
    );
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 0);
    db.cleanup().await.unwrap();
}
