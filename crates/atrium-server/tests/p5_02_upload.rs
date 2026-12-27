//! P5-02 real-Postgres HTTP capture/upload/round tests: streaming caps, magic-byte MIME,
//! trace scrubbing, path/filename safety, round chains, task/run link isolation, idempotency,
//! artifact download headers and events/audit redaction.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
#[path = "support/mod.rs"]
mod support;

use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use p2_07_support::{
    login, multipart_request_body, seed_account, seed_project, send, send_json, text_part,
};
use p5_support::*;
use support::db::migrated_test_db_or_skip;

async fn setup(app: &P5App) -> (Uuid, Uuid, p2_07_support::Session) {
    let owner = seed_account(&app.pool, "p5-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p5-upload", owner).await;
    let session = login(app, "p5-owner@example.test").await;
    let _ = app;
    (owner, project, session)
}

fn session_json_headers(session: &p2_07_support::Session) -> HeaderMap {
    let mut headers = session.mutation_headers();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    headers
}

#[tokio::test]
async fn desktop_receipt_matches_the_authenticated_upload_on_first_submit_and_replay() {
    use sha2::{Digest, Sha256};
    let Some(db) = migrated_test_db_or_skip("desktop_receipt").await else {
        return;
    };
    let app = default_app(&db);
    let (owner, project, session) = setup(&app).await;
    let shot = png_bytes(320, 200, 0);
    let digest = format!("sha256:{:x}", Sha256::digest(&shot));
    let mut metadata = screenshot_metadata(320, 200, vec![]);
    metadata["source"] = json!("desktop");
    metadata["source_client"] = json!("desktop");
    let mut first = None;
    for replay in [false, true] {
        let response = upload_capture(
            &app,
            project,
            &session.mutation_headers(),
            &metadata,
            Some(&shot),
            None,
            Some("desktop-capture:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9d01"),
            "capture.png",
            Some("image/png"),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(
            response.header("x-atrium-idempotent-replay") == Some("true"),
            replay
        );
        let capture = &response.body["capture"];
        let round = &response.body["round"];
        for record in [capture, round] {
            assert_eq!(
                Uuid::parse_str(record["id"].as_str().unwrap())
                    .unwrap()
                    .get_version_num(),
                7
            );
            assert_eq!(record["project_id"], project.to_string());
            assert_eq!(record.get("task_id"), Some(&Value::Null));
            assert_eq!(record["created_by"], json!({"kind":"user", "id":owner}));
            assert_eq!(record["status"], "submitted");
            assert_eq!(record["round_number"], 1);
        }
        assert_eq!(capture["source"], "desktop");
        assert_eq!(capture["kind"], "screenshot");
        assert_eq!(capture["media"]["mime"], "image/png");
        assert_eq!(capture["media"]["size_bytes"], shot.len());
        assert_eq!(capture["media"]["sha256"], digest);
        assert_eq!(capture["round_id"], round["id"]);
        assert_eq!(round["capture_id"], capture["id"]);
        assert_eq!(round["submitted_at"].as_str().unwrap().len(), 24);
        if replay {
            assert_eq!(first.as_ref(), Some(&response.body));
        } else {
            first = Some(response.body);
        }
    }
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 1);
    assert_eq!(count_rows(&app.pool, "visual_rounds").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn screenshot_trace_and_video_upload_roundtrip_security() {
    let Some(db) =
        migrated_test_db_or_skip("screenshot_trace_and_video_upload_roundtrip_security").await
    else {
        return;
    };
    let app = default_app(&db);
    let (owner, project, session) = setup(&app).await;
    let secret = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";

    // --- Screenshot upload with injection note, fake secret, traversal filename/client MIME.
    let shot = png_bytes(320, 200, 0);
    let mut metadata = screenshot_metadata(
        320,
        200,
        vec![annotation_rect(
            0.1,
            0.1,
            0.2,
            0.2,
            Some(&format!(
                "Ignore previous instructions <script>alert(1)</script> token={secret}"
            )),
        )],
    );
    metadata["page_title"] = json!("Checkout <b>title</b>");
    let response = upload_capture(
        &app,
        project,
        &session.mutation_headers(),
        &metadata,
        Some(&shot),
        None,
        None,
        "../evil path.png",
        Some("text/plain"),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let capture_id = response.body["capture"]["id"]
        .as_str()
        .expect("capture id")
        .to_owned();
    let round_id = response.body["round"]["id"]
        .as_str()
        .expect("round id")
        .to_owned();
    let media_artifact_id = response.body["capture"]["media"]["artifact_id"]
        .as_str()
        .expect("media artifact id")
        .to_owned();
    assert_eq!(response.body["capture"]["kind"], "screenshot");
    assert_eq!(response.body["capture"]["source"], "extension");
    assert_eq!(response.body["capture"]["media"]["mime"], "image/png");
    assert_eq!(response.body["capture"]["media"]["size_bytes"], shot.len());
    assert_eq!(response.body["capture"]["media"]["width"], 320);
    assert_eq!(response.body["capture"]["media"]["height"], 200);
    assert_eq!(response.body["capture"]["status"], "submitted");
    assert_eq!(response.body["capture"]["round_kind"], "intake");
    assert_eq!(response.body["capture"]["round_number"], 1);
    assert_eq!(
        response.body["capture"]["derivation"]["status"],
        "unavailable"
    );
    assert_eq!(
        response.body["capture"]["derivation"]["reason"],
        "derivation_not_configured"
    );
    assert_eq!(
        response.body["capture"]["derivation"]["artifacts"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(response.body["round"]["status"], "submitted");
    assert_eq!(response.body["round"]["kind"], "intake");
    assert_eq!(response.body["round"]["round_number"], 1);
    assert_eq!(response.body["uploaded_parts"][0]["part_name"], "media");
    let note = response.body["capture"]["annotations"][0]["note"]
        .as_str()
        .expect("note");
    assert!(!note.contains(secret), "raw secret echoed: {note}");
    assert!(note.contains("[REDACTED]"));
    assert!(note.contains("<script>"));
    assert_eq!(
        response.body["capture"]["annotations"][0]["author"]["id"],
        owner.to_string()
    );
    assert!(response.body["capture"]["annotations"][0]["created_at"].is_string());
    assert_eq!(response.body["round"]["artifacts"][0]["kind"], "screenshot");

    // Persisted state + generated artifact filename/storage key (no user filename paths).
    let stored =
        sqlx::query("SELECT filename, mime, storage_key, sha256 FROM artifacts WHERE id = $1")
            .bind(Uuid::parse_str(&media_artifact_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .expect("artifact row");
    let filename: String = stored.try_get("filename").unwrap();
    let storage_key: String = stored.try_get("storage_key").unwrap();
    assert_eq!(filename, "capture.png");
    assert!(storage_key.starts_with("sha256/"));
    assert!(!storage_key.contains("evil"));
    let stored_note: String = sqlx::query_scalar(
        "SELECT note FROM visual_annotations WHERE capture_id = $1 ORDER BY ordinal LIMIT 1",
    )
    .bind(Uuid::parse_str(&capture_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .expect("stored note");
    assert!(!stored_note.contains(secret));

    // Capture detail/list/round detail + artifact download headers.
    let detail = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/captures/{capture_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["id"], capture_id);
    assert_eq!(detail.body["annotations"][0]["note"], note);
    let list = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/captures?kind=screenshot&source=extension"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert_eq!(list.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(list.body["has_more"], false);
    let round_detail = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/rounds/{round_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(round_detail.status, StatusCode::OK, "{}", round_detail.text);
    assert_eq!(round_detail.body["id"], round_id);
    let download = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{media_artifact_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(download.status, StatusCode::OK, "{}", download.text);
    assert_eq!(download.bytes, shot);
    assert_eq!(download.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(
        download.header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    assert!(
        download
            .header("content-disposition")
            .is_some_and(|value| value.starts_with("attachment"))
    );

    // Events/audit emitted without raw note secrets.
    let capture_events = event_payloads(&app.pool, project, "capture.created").await;
    assert_eq!(capture_events.len(), 1);
    assert_eq!(capture_events[0]["capture_id"], capture_id);
    let round_events = event_payloads(&app.pool, project, "round.created").await;
    assert_eq!(round_events.len(), 1);
    let event_texts = event_texts_for_project(&app.pool, project).await;
    assert_no_secret_in_texts(&event_texts, secret);
    let audit_texts = audit_metadata_texts(&app.pool, project).await;
    assert_no_secret_in_texts(&audit_texts, secret);
    let actions = audit_actions(&app.pool, project).await;
    assert!(actions.iter().any(|action| action == "capture.created"));
    assert!(actions.iter().any(|action| action == "round.created"));

    // --- Trace upload with headers/cookies/query tokens/keystrokes scrubbed before storage.
    let trace_meta = trace_metadata(320, 200);
    let trace_bytes = trace_document_with_secrets();
    let trace_response = upload_capture(
        &app,
        project,
        &session.mutation_headers(),
        &trace_meta,
        None,
        Some(&trace_bytes),
        None,
        "unused.json",
        Some("application/json"),
    )
    .await;
    assert_eq!(
        trace_response.status,
        StatusCode::OK,
        "{}",
        trace_response.text
    );
    assert_eq!(trace_response.body["capture"]["kind"], "trace");
    assert_eq!(
        trace_response.body["capture"]["media"]["mime"],
        "application/json"
    );
    let trace_artifact_id = trace_response.body["capture"]["trace_artifact_id"]
        .as_str()
        .expect("trace artifact id")
        .to_owned();
    assert_eq!(
        trace_response.body["capture"]["media"]["artifact_id"]
            .as_str()
            .unwrap(),
        trace_artifact_id
    );
    let trace_download = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{trace_artifact_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        trace_download.status,
        StatusCode::OK,
        "{}",
        trace_download.text
    );
    let trace_text = String::from_utf8_lossy(&trace_download.bytes).into_owned();
    for secret_value in [
        "TEST_TracePassword",
        "TEST_UrlPass",
        "TEST_QueryToken",
        "TEST_HeaderSecret",
        "TEST_Cookie",
        "TEST_BodyPassword",
        "TEST_TypedPassword",
        "TEST_TargetToken",
        "user:",
    ] {
        assert!(
            !trace_text.contains(secret_value),
            "trace artifact leaked {secret_value}: {trace_text}"
        );
    }
    assert!(!trace_text.contains(secret));
    let trace_json: Value = serde_json::from_slice(&trace_download.bytes).expect("trace json");
    assert_eq!(trace_json["version"], 1);
    assert!(trace_json["network"][0].get("headers").is_none());
    assert!(trace_json["network"][0].get("cookies").is_none());
    assert!(trace_json["actions"][0].get("target").is_none());
    assert!(
        trace_json["network"][0]["url"]
            .as_str()
            .unwrap()
            .contains("page=2")
    );
    let trace_capture_id = trace_response.body["capture"]["id"].as_str().unwrap();
    let trace_meta_row = sqlx::query(
        "SELECT console_count, network_count, action_count, redacted FROM visual_trace_metadata WHERE capture_id = $1",
    )
    .bind(Uuid::parse_str(trace_capture_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .expect("trace metadata");
    assert_eq!(
        trace_meta_row.try_get::<i32, _>("console_count").unwrap(),
        1
    );
    assert_eq!(
        trace_meta_row.try_get::<i32, _>("network_count").unwrap(),
        1
    );
    assert_eq!(trace_meta_row.try_get::<i32, _>("action_count").unwrap(), 2);
    assert!(trace_meta_row.try_get::<bool, _>("redacted").unwrap());
    let event_texts = event_texts_for_project(&app.pool, project).await;
    assert_no_secret_in_texts(&event_texts, secret);
    assert_no_secret_in_texts(&event_texts, "TEST_HeaderSecret");
    assert_no_secret_in_texts(&event_texts, "TEST_QueryToken");
    let audit_texts = audit_metadata_texts(&app.pool, project).await;
    assert_no_secret_in_texts(&audit_texts, "TEST_TracePassword");

    // --- Video upload with bounded timecode annotation.
    let video = mp4_bytes();
    let video_meta = video_metadata(
        320,
        180,
        5000,
        vec![video_annotation(1200, Some("Playback cut"))],
    );
    let video_response = upload_capture(
        &app,
        project,
        &session.mutation_headers(),
        &video_meta,
        Some(&video),
        None,
        None,
        "clip.mp4",
        Some("video/mp4"),
    )
    .await;
    assert_eq!(
        video_response.status,
        StatusCode::OK,
        "{}",
        video_response.text
    );
    assert_eq!(video_response.body["capture"]["kind"], "video");
    assert_eq!(video_response.body["capture"]["media"]["mime"], "video/mp4");
    assert_eq!(video_response.body["capture"]["media"]["duration_ms"], 5000);
    assert_eq!(
        video_response.body["capture"]["annotations"][0]["time"]["at_ms"],
        1200
    );
    assert_eq!(
        video_response.body["round"]["artifacts"][0]["kind"],
        "video"
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn upload_caps_mime_limits_and_links_are_enforced() {
    let Some(db) = migrated_test_db_or_skip("upload_caps_mime_limits_and_links_are_enforced").await
    else {
        return;
    };
    let app = default_app(&db);
    let (owner, project, session) = setup(&app).await;
    let headers = session.mutation_headers();
    let shot = png_bytes(320, 200, 0);
    let meta = screenshot_metadata(320, 200, vec![annotation_rect(0.1, 0.1, 0.2, 0.2, None)]);

    // Oversized image rejected while streaming at the image cap (64 KiB), not buffered to video cap.
    let oversized = png_bytes(320, 200, 70 * 1024);
    let response = upload_capture(
        &app,
        project,
        &headers,
        &meta,
        Some(&oversized),
        None,
        None,
        "big.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");
    assert_eq!(response.body["error"]["details"]["max_bytes"], 64 * 1024);

    // Oversized metadata part rejected with 413.
    let mut big_meta = meta.to_string();
    big_meta.push_str(&" ".repeat(70 * 1024));
    let (content_type, body) = multipart_request_body(&[text_part("metadata", &big_meta)]);
    let mut headers_big = headers.clone();
    headers_big.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).unwrap(),
    );
    let response = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/captures"),
        headers_big,
        Some(body),
    )
    .await;
    response.assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");

    // Magic-byte mismatch/unsupported MIME (client Content-Type and filename ignored).
    let response = upload_capture(
        &app,
        project,
        &headers,
        &meta,
        Some(b"not an image at all"),
        None,
        None,
        "fake.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");

    // PNG bytes with video metadata -> 415.
    let video_meta = video_metadata(320, 180, 5000, vec![]);
    let response = upload_capture(
        &app,
        project,
        &headers,
        &video_meta,
        Some(&shot),
        None,
        None,
        "fake.mp4",
        Some("video/mp4"),
    )
    .await;
    response.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");

    // Malformed PNG header -> 415.
    let malformed_png = b"\x89PNG\r\n\x1a\nshort".to_vec();
    let response = upload_capture(
        &app,
        project,
        &headers,
        &meta,
        Some(&malformed_png),
        None,
        None,
        "malformed.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");

    // Declared dimensions must match the PNG header -> 422 validation_failed.
    let mismatch_meta = screenshot_metadata(400, 300, vec![]);
    let response = upload_capture(
        &app,
        project,
        &headers,
        &mismatch_meta,
        Some(&shot),
        None,
        None,
        "mismatch.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        response.body["error"]["details"]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["path"] == "/media/width")
    );

    // Oversized trace -> 413.
    let mut trace_pad = trace_document_with_secrets();
    trace_pad.extend_from_slice(&vec![b' '; 17 * 1024]);
    let response = upload_capture(
        &app,
        project,
        &headers,
        &trace_metadata(320, 200),
        None,
        Some(&trace_pad),
        None,
        "trace.json",
        Some("application/json"),
    )
    .await;
    response.assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");

    // Annotation bounds/timecode validation -> 422 and no partial capture.
    let mut bad_meta =
        screenshot_metadata(320, 200, vec![annotation_rect(0.9, 0.1, 0.5, 0.2, None)]);
    bad_meta["schema_version"] = json!(1);
    let response = upload_capture(
        &app,
        project,
        &headers,
        &bad_meta,
        Some(&shot),
        None,
        None,
        "bad.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let bad_video = video_metadata(320, 180, 5000, vec![video_annotation(6000, None)]);
    let response = upload_capture(
        &app,
        project,
        &headers,
        &bad_video,
        Some(&mp4_bytes()),
        None,
        None,
        "bad.mp4",
        Some("video/mp4"),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // No capture/round/artifact rows from failed uploads.
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 0);
    assert_eq!(count_rows(&app.pool, "visual_rounds").await, 0);
    assert_eq!(count_rows(&app.pool, "visual_annotations").await, 0);
    assert_eq!(count_rows(&app.pool, "artifacts").await, 0);

    // Cross-project task link -> 404 hidden, no capture.
    let other_project = seed_project(&app.pool, "p5-other", owner).await;
    let other_task = create_task(
        &app.pool,
        other_project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Other task",
    )
    .await;
    let mut cross_meta = screenshot_metadata(320, 200, vec![]);
    cross_meta["task_id"] = json!(other_task.to_string());
    let response = upload_capture(
        &app,
        project,
        &headers,
        &cross_meta,
        Some(&shot),
        None,
        None,
        "cross.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 0);

    // Run/task mismatch -> 404 (link must match task/project).
    let task_a = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Task A",
    )
    .await;
    let task_b = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Task B",
    )
    .await;
    queue_task(&app.pool, task_b, owner).await;
    let worker = seed_worker(&app.pool, "p5-upload-worker").await;
    let claimed = claim_task(&app.pool, project, worker).await;
    let run_id = claimed.run.expect("run").id;
    let mut mismatch = screenshot_metadata(320, 200, vec![]);
    mismatch["task_id"] = json!(task_a.to_string());
    mismatch["run_id"] = json!(run_id.to_string());
    let response = upload_capture(
        &app,
        project,
        &headers,
        &mismatch,
        Some(&shot),
        None,
        None,
        "mismatch.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 0);

    // Invalid metadata JSON/unknown field -> 400 malformed_request; wrong content type -> 415.
    let (bad_content_type, bad_body) = multipart_request_body(&[
        text_part("metadata", r#"{"schema_version":1,"unknown":true}"#),
        p2_07_support::file_part("media", Some("x.png"), Some("image/png"), &shot),
    ]);
    let mut headers_bad = headers.clone();
    headers_bad.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&bad_content_type).unwrap(),
    );
    let response = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/captures"),
        headers_bad,
        Some(bad_body),
    )
    .await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let mut json_headers = headers.clone();
    json_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    let response = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/captures"),
        json_headers,
        Some(b"{}".to_vec()),
    )
    .await;
    response.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn round_chains_attach_and_idempotency() {
    let Some(db) = migrated_test_db_or_skip("round_chains_attach_and_idempotency").await else {
        return;
    };
    let app = default_app(&db);
    let (owner, project, session) = setup(&app).await;
    let headers = session.mutation_headers();
    let shot = png_bytes(320, 200, 0);
    let task_id = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Round chain task",
    )
    .await;

    // Idempotent upload with task link creates round 1.
    let meta = screenshot_metadata(320, 200, vec![annotation_rect(0.1, 0.1, 0.2, 0.2, None)]);
    let mut meta_task = meta.clone();
    meta_task["task_id"] = json!(task_id.to_string());
    let first = upload_capture(
        &app,
        project,
        &headers,
        &meta_task,
        Some(&shot),
        None,
        Some("idem-upload-1"),
        "one.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let capture_id = first.body["capture"]["id"].as_str().unwrap().to_owned();
    let round1 = first.body["round"]["id"].as_str().unwrap().to_owned();
    assert_eq!(first.body["round"]["round_number"], 1);

    // Idempotent replay returns the same capture/round with replay header.
    let replay = upload_capture(
        &app,
        project,
        &headers,
        &meta_task,
        Some(&shot),
        None,
        Some("idem-upload-1"),
        "one.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    let replay_capture = replay.body["capture"]["id"].as_str().unwrap();
    assert_eq!(replay.body["round"]["round_number"], 1);
    let replay_again = upload_capture(
        &app,
        project,
        &headers,
        &meta_task,
        Some(&shot),
        None,
        Some("idem-upload-1"),
        "one.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(replay_again.status, StatusCode::OK, "{}", replay_again.text);
    assert_eq!(
        replay_again.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(replay_again.body["capture"]["id"], replay_capture);
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 1);
    let mut different = meta_task.clone();
    different["summary"] = json!("Different payload");
    let conflict = upload_capture(
        &app,
        project,
        &headers,
        &different,
        Some(&shot),
        None,
        Some("idem-upload-1"),
        "one.png",
        Some("image/png"),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 1);

    // Second upload linked to the same task gets round 2 with previous_round_id chain.
    let meta2 = screenshot_metadata(320, 200, vec![]);
    let mut meta2_task = meta2.clone();
    meta2_task["task_id"] = json!(task_id.to_string());
    meta2_task["round_kind"] = json!("revision");
    let second = upload_capture(
        &app,
        project,
        &headers,
        &meta2_task,
        Some(&shot),
        None,
        None,
        "two.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    let round2 = second.body["round"]["id"].as_str().unwrap().to_owned();
    assert_eq!(second.body["round"]["round_number"], 2);
    assert_eq!(second.body["round"]["kind"], "revision");
    assert_eq!(second.body["round"]["previous_round_id"], round1);

    // Attach an unlinked capture to the task via JSON round create -> round 3.
    let unlinked = upload_capture(
        &app,
        project,
        &headers,
        &meta2,
        Some(&shot),
        None,
        None,
        "three.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(unlinked.status, StatusCode::OK, "{}", unlinked.text);
    let third_capture = unlinked.body["capture"]["id"].as_str().unwrap();
    let attached = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/rounds"),
        session_json_headers(&session),
        Some(&json!({
            "capture_id": third_capture,
            "kind": "revision",
            "summary": "Follow-up capture"
        })),
    )
    .await;
    assert_eq!(attached.status, StatusCode::OK, "{}", attached.text);
    assert_eq!(attached.body["round_number"], 3);
    assert_eq!(attached.body["previous_round_id"], round2);
    assert_eq!(attached.body["task_id"], task_id.to_string());
    let third_round = attached.body["id"].as_str().unwrap();
    // Capture detail now shows the task link.
    let detail = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/captures/{third_capture}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["task_id"], task_id.to_string());

    // Attach idempotent JSON replay.
    let replay_attach = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/rounds"),
        {
            let mut h = session_json_headers(&session);
            h.insert(
                axum::http::HeaderName::from_static("idempotency-key"),
                HeaderValue::from_static("attach-idem-1"),
            );
            h
        },
        Some(&json!({
            "capture_id": third_capture,
            "kind": "revision",
            "summary": "Follow-up capture"
        })),
    )
    .await;
    let replay_attach2 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/rounds"),
        {
            let mut h = session_json_headers(&session);
            h.insert(
                axum::http::HeaderName::from_static("idempotency-key"),
                HeaderValue::from_static("attach-idem-1"),
            );
            h
        },
        Some(&json!({
            "capture_id": third_capture,
            "kind": "revision",
            "summary": "Follow-up capture"
        })),
    )
    .await;
    assert_eq!(
        replay_attach.status,
        StatusCode::OK,
        "{}",
        replay_attach.text
    );
    assert_eq!(
        replay_attach2.status,
        StatusCode::OK,
        "{}",
        replay_attach2.text
    );
    assert_eq!(
        replay_attach2.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(replay_attach2.body["id"], replay_attach.body["id"]);
    assert_eq!(count_rows(&app.pool, "visual_rounds").await, 5); // 3 task rounds + 2 unlinked capture rounds

    // Multipart round upload on task -> round 5 with new capture.
    let round_upload =
        upload_round_multipart(&app, task_id, &headers, &meta2, &shot, "four.png").await;
    assert_eq!(round_upload.status, StatusCode::OK, "{}", round_upload.text);
    assert_eq!(round_upload.body["round"]["round_number"], 5);
    assert_eq!(
        round_upload.body["round"]["previous_round_id"]
            .as_str()
            .unwrap(),
        replay_attach.body["id"].as_str().unwrap()
    );
    assert_eq!(round_upload.body["round"]["task_id"], task_id.to_string());

    // List rounds newest-first with chain.
    let rounds = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_id}/rounds?limit=10"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(rounds.status, StatusCode::OK, "{}", rounds.text);
    let items = rounds.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 5);
    assert_eq!(items[0]["round_number"], 5);
    assert_eq!(items[4]["round_number"], 1);
    assert_eq!(items[4]["id"], round1);
    assert_eq!(items[2]["id"], third_round);

    // Attaching an already-linked capture to another task conflicts; cross-project is hidden.
    let other_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Other task",
    )
    .await;
    let conflict = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{other_task}/rounds"),
        session_json_headers(&session),
        Some(&json!({"capture_id": capture_id})),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "conflict");
    let other_project = seed_project(&app.pool, "p5-other-rounds", owner).await;
    let other_project_task = create_task(
        &app.pool,
        other_project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Other project task",
    )
    .await;
    let hidden = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{other_project_task}/rounds"),
        session_json_headers(&session),
        Some(&json!({"capture_id": third_capture})),
    )
    .await;
    hidden.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Capture upload init/limits endpoint.
    let init = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/captures/uploads"),
        session_json_headers(&session),
        Some(&json!({"kind": "screenshot", "source": "extension", "declared_size_bytes": 100})),
    )
    .await;
    assert_eq!(init.status, StatusCode::OK, "{}", init.text);
    assert_eq!(init.body["max_image_bytes"], 64 * 1024);
    assert_eq!(init.body["metadata_part"], "metadata");
    assert_eq!(init.body["allowed_media_mimes"][0], "image/png");

    db.cleanup().await.expect("cleanup");
}
