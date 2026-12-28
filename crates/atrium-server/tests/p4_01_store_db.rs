//! P4-01 real-Postgres + filesystem store/API tests: streaming upload, MIME sniffing, decoder
//! caps, filename safety, dedupe, hash verification, download headers, pagination and quotas.

#![allow(clippy::too_many_lines)]

mod p4_01_support;
mod support;

use atrium_server::artifacts::{ArtifactActor, ArtifactService, CleanupPolicy, content_sha256};
use axum::http::{HeaderValue, Method, StatusCode, header};
use time::OffsetDateTime;
use uuid::Uuid;

use p4_01_support::{
    TestApp, add_membership, create_pat, file_part, login, mp4_bytes, png_bytes,
    png_with_dimensions, seed_account, seed_project, seed_run_and_lease, seed_worker, send,
    send_json, text_part, upload_project_artifact, upload_run_artifact,
};
use support::db::migrated_test_db_or_skip;

#[tokio::test]
async fn artifact_project_api_upload_download_dedup_media_validation_and_pagination() {
    let Some(db) = migrated_test_db_or_skip(
        "artifact_project_api_upload_download_dedup_media_validation_and_pagination",
    )
    .await
    else {
        return;
    };
    let app = TestApp::with_config(&db, |config| {
        config.max_bytes = 2 * 1024 * 1024;
        config.max_video_duration_ms = 10_000;
        config.max_image_dimension = 16_384;
    });
    let owner = seed_account(&app.pool, "store-owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "store-member@example.test", "member").await;
    let project = seed_project(&app.pool, "store-project", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let other_project = seed_project(&app.pool, "store-other", owner).await;
    let member_session = login(&app, "store-member@example.test").await;
    let project_url = format!("/api/v1/projects/{project}/artifacts");
    let png = png_bytes();
    let png_hash = content_sha256(&png);

    // Member uploads PNG with a spoofed client Content-Type; magic bytes win.
    let uploaded = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[
            text_part("kind", "screenshot"),
            file_part("file", Some("screenshot.png"), Some("text/plain"), &png),
        ],
    )
    .await;
    assert_eq!(uploaded.status, StatusCode::CREATED, "{}", uploaded.text);
    let artifact_id = uploaded.body["id"].as_str().expect("id").to_owned();
    assert_eq!(uploaded.body["project_id"], project.to_string());
    assert_eq!(uploaded.body["filename"], "screenshot.png");
    assert_eq!(uploaded.body["mime"], "image/png");
    assert_eq!(uploaded.body["size_bytes"], png.len());
    assert_eq!(uploaded.body["sha256"], png_hash);
    assert_eq!(uploaded.body["kind"], "screenshot");
    assert_eq!(uploaded.body["uploaded_by"], member.to_string());
    assert_eq!(uploaded.body["source"], "upload");
    assert_eq!(uploaded.body["revision"], 1);
    assert_eq!(uploaded.body["active_content"], false);
    assert_eq!(uploaded.body["metadata"]["media"]["width"], 2);
    assert_eq!(uploaded.body["metadata"]["media"]["height"], 2);
    assert!(uploaded.body.get("storage_key").is_none());
    assert!(uploaded.header("etag").is_some());
    assert!(!uploaded.text.contains("sha256/"));
    assert!(
        !uploaded
            .text
            .contains(&app.artifact_root.to_string_lossy().to_string())
    );

    let (storage_key, mime_db, size_db): (String, String, i64) =
        sqlx::query_as("SELECT storage_key, mime, size_bytes FROM artifacts WHERE id = $1")
            .bind(Uuid::parse_str(&artifact_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .expect("row");
    assert_eq!(
        storage_key,
        format!(
            "sha256/{}/{}/{}",
            &png_hash[7..9],
            &png_hash[9..11],
            &png_hash[7..]
        )
    );
    assert_eq!(mime_db, "image/png");
    assert_eq!(size_db, i64::try_from(png.len()).unwrap());
    let stored_path = app.artifact_root.join(&storage_key);
    assert_eq!(std::fs::read(&stored_path).expect("blob"), png);
    assert!(!app.artifact_root.join("screenshot.png").exists());
    let event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'artifact.created' AND payload->>'artifact_id' = $1",
    )
    .bind(&artifact_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(event_count, 1);

    // Dedupe: same content with a different filename creates a second metadata row but one blob.
    let dedup = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[file_part("file", Some("copy.png"), None, &png)],
    )
    .await;
    assert_eq!(dedup.status, StatusCode::CREATED, "{}", dedup.text);
    let dedup_id = dedup.body["id"].as_str().unwrap();
    assert_ne!(dedup_id, artifact_id);
    assert_eq!(dedup.body["sha256"], png_hash);
    let distinct_keys: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT storage_key) FROM artifacts WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(distinct_keys, 1);
    assert_eq!(
        app.state
            .artifact_store()
            .scan_stored_blobs()
            .expect("scan")
            .len(),
        1
    );

    // Download headers and verified bytes.
    let download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(download.status, StatusCode::OK, "{}", download.text);
    assert_eq!(download.bytes, png);
    assert_eq!(download.header("content-type"), Some("image/png"));
    let disposition = download.header("content-disposition").expect("disposition");
    assert!(disposition.starts_with("attachment;"));
    assert!(disposition.contains("filename=\"screenshot.png\""));
    assert_eq!(download.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(
        download.header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    assert_eq!(
        download.header("content-length"),
        Some(png.len().to_string().as_str())
    );
    assert!(download.header("etag").expect("etag").contains(&png_hash));
    assert!(
        download
            .header("content-security-policy")
            .expect("csp")
            .contains("default-src 'none'")
    );

    let metadata = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}/metadata"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(metadata.status, StatusCode::OK, "{}", metadata.text);
    assert_eq!(metadata.body["id"], artifact_id);
    assert_eq!(metadata.body["sha256"], png_hash);
    assert_eq!(metadata.body["source"], "upload");
    assert!(metadata.body.get("storage_key").is_none());

    // Raw octet-stream upload with PNG magic sniffed as HTML active content.
    let html = b"<!doctype html><html><body><script>alert(1)</script></body></html>";
    let mut raw_headers = member_session.mutation_headers();
    raw_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    raw_headers.insert("x-artifact-filename", HeaderValue::from_static("page.html"));
    raw_headers.insert("x-artifact-kind", HeaderValue::from_static("preview_html"));
    let raw_upload = send(
        &app,
        Method::POST,
        &project_url,
        raw_headers,
        Some(html.to_vec()),
    )
    .await;
    assert_eq!(
        raw_upload.status,
        StatusCode::CREATED,
        "{}",
        raw_upload.text
    );
    assert_eq!(raw_upload.body["mime"], "text/html");
    assert_eq!(raw_upload.body["active_content"], true);
    assert_eq!(raw_upload.body["security_flags"]["active_content"], true);
    assert_eq!(raw_upload.body["kind"], "preview_html");
    assert_eq!(raw_upload.body["filename"], "page.html");

    for (name, data, expected_mime, active) in [
        (
            "diagram.svg",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"><rect/></svg>".to_vec(),
            "image/svg+xml",
            true,
        ),
        (
            "style.css",
            b"body { color: red; }".to_vec(),
            "text/css",
            true,
        ),
        (
            "data.json",
            br#"{"ok":true}"#.to_vec(),
            "application/json",
            false,
        ),
        ("notes.log", b"hello world\n".to_vec(), "text/plain", false),
    ] {
        let uploaded = upload_project_artifact(
            &app,
            &project.to_string(),
            &member_session.mutation_headers(),
            &[file_part(
                "file",
                Some(name),
                Some("application/octet-stream"),
                &data,
            )],
        )
        .await;
        assert_eq!(
            uploaded.status,
            StatusCode::CREATED,
            "{name}: {}",
            uploaded.text
        );
        assert_eq!(uploaded.body["mime"], expected_mime, "{name}");
        assert_eq!(uploaded.body["active_content"], active, "{name}");
    }

    // Client filename/Content-Type does not override sniffed type; unknown binary rejected 415.
    let spoof = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[file_part(
            "file",
            Some("fake.png"),
            Some("image/png"),
            b"hello world this is text",
        )],
    )
    .await;
    assert_eq!(spoof.status, StatusCode::CREATED, "{}", spoof.text);
    assert_eq!(spoof.body["mime"], "text/plain");
    let count_before_unknown: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let unknown = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[file_part("file", Some("evil.bin"), None, &[0, 1, 2, 3])],
    )
    .await;
    unknown.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM artifacts")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        count_before_unknown
    );

    // Decoder caps: malformed PNG headers and dimension bombs rejected without metadata/blob.
    let malformed = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[file_part(
            "file",
            Some("bad.png"),
            None,
            &png_with_dimensions(0, 0),
        )],
    )
    .await;
    malformed.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        malformed.body["error"]["details"]["issues"][0]["path"],
        "/file"
    );
    assert_eq!(
        malformed.body["error"]["details"]["issues"][0]["code"],
        "invalid_media"
    );
    let bomb = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[file_part(
            "file",
            Some("bomb.png"),
            None,
            &png_with_dimensions(20_000, 10),
        )],
    )
    .await;
    bomb.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        bomb.body["error"]["details"]["issues"][0]["code"],
        "out_of_range"
    );
    let mp4_ok = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[file_part("file", Some("clip.mp4"), None, &mp4_bytes(5_000))],
    )
    .await;
    assert_eq!(mp4_ok.status, StatusCode::CREATED, "{}", mp4_ok.text);
    assert_eq!(mp4_ok.body["mime"], "video/mp4");
    assert_eq!(mp4_ok.body["metadata"]["media"]["duration_ms"], 5_000);
    let mp4_long = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[file_part(
            "file",
            Some("long.mp4"),
            None,
            &mp4_bytes(20_000),
        )],
    )
    .await;
    mp4_long.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        mp4_long.body["error"]["details"]["issues"][0]["code"],
        "out_of_range"
    );

    // Malicious filenames are rejected before storage.
    let count_before_names: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    for bad_name in [
        "../evil.png",
        "sub/evil.png",
        "CON.txt",
        "COM0.txt",
        "a:b.png",
        ".env",
        "bad\\name.png",
    ] {
        let rejected = upload_project_artifact(
            &app,
            &project.to_string(),
            &member_session.mutation_headers(),
            &[file_part("file", Some(bad_name), None, &png)],
        )
        .await;
        rejected.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert_eq!(
            rejected.body["error"]["details"]["issues"][0]["path"],
            "/file"
        );
    }
    // A valid request ID can contain the same three hex digits as the filename prefix.
    let request_id = "019b99f1-55d0-744a-9b15-b1ac7b2febad";
    let mut nul_headers = member_session.mutation_headers();
    nul_headers.insert("x-request-id", HeaderValue::from_static(request_id));
    let nul_headers_rejected = upload_project_artifact(
        &app,
        &project.to_string(),
        &nul_headers,
        &[file_part("file", Some("bad\u{0000}name.png"), None, &png)],
    )
    .await;
    assert!(
        matches!(
            nul_headers_rejected.status,
            StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
        ),
        "NUL filename must be rejected safely: {}",
        nul_headers_rejected.text
    );
    assert_eq!(
        nul_headers_rejected.header("x-request-id"),
        Some(request_id)
    );
    let mut envelope = nul_headers_rejected.body;
    assert_eq!(envelope["error"]["request_id"].take(), request_id);
    let remaining = envelope.to_string();
    assert!(!remaining.contains("bad"));
    assert!(!remaining.contains("name.png"));
    let mut bad_raw_headers = member_session.mutation_headers();
    bad_raw_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    bad_raw_headers.insert(
        "x-artifact-filename",
        HeaderValue::from_static("../evil.png"),
    );
    let bad_raw = send(
        &app,
        Method::POST,
        &project_url,
        bad_raw_headers,
        Some(png.clone()),
    )
    .await;
    bad_raw.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM artifacts")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        count_before_names
    );
    assert_eq!(
        app.state
            .artifact_store()
            .scan_stored_blobs()
            .expect("scan")
            .len(),
        8
    );

    // Secrets in text/JSON/active content are rejected before storage, never echoed.
    let secret = "TEST_P401_StoreSecretValue";
    let text_secret = format!("login password={secret}\n");
    let count_before_secret: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    for (name, data) in [
        ("secret.log", text_secret.into_bytes()),
        (
            "secret.json",
            format!("{{\"password\":\"{secret}\"}}").into_bytes(),
        ),
        (
            "secret.html",
            format!("<html><body>token={secret}</body></html>").into_bytes(),
        ),
    ] {
        let rejected = upload_project_artifact(
            &app,
            &project.to_string(),
            &member_session.mutation_headers(),
            &[file_part("file", Some(name), None, &data)],
        )
        .await;
        rejected.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert_eq!(
            rejected.body["error"]["details"]["issues"][0]["code"],
            "secret_detected"
        );
        assert!(!rejected.text.contains(secret));
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM artifacts")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        count_before_secret
    );
    let rejected_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'artifact.upload_rejected' AND outcome = 'denied'",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(rejected_audit >= 3);
    let audit_metadata: Vec<String> = sqlx::query_scalar(
        "SELECT metadata::text FROM audit_events WHERE action = 'artifact.upload_rejected'",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert!(
        audit_metadata
            .iter()
            .all(|row| !row.contains(secret) && !row.contains("secret.log"))
    );

    // Run-scoped upload keeps P2 compatibility (200 OK, task/run linked, source=run).
    let worker = seed_worker(&app.pool, "store-worker").await;
    let run = seed_run_and_lease(&app, project, worker).await;
    let run_upload = upload_run_artifact(
        &app,
        &run.run_id.to_string(),
        &member_session.mutation_headers(),
        &[file_part("file", Some("evidence.png"), None, &png)],
    )
    .await;
    assert_eq!(run_upload.status, StatusCode::OK, "{}", run_upload.text);
    assert_eq!(run_upload.body["task_id"], run.task_id.to_string());
    assert_eq!(run_upload.body["run_id"], run.run_id.to_string());
    assert_eq!(run_upload.body["source"], "run");
    let listed = atrium_server::artifacts::list_artifacts_for_run(&app.pool, run.run_id)
        .await
        .expect("run artifacts");
    assert_eq!(listed.len(), 1);
    assert_eq!(
        listed[0].id.as_uuid(),
        Uuid::parse_str(run_upload.body["id"].as_str().unwrap()).unwrap()
    );

    // Same-project link validation on project uploads.
    let other_worker = seed_worker(&app.pool, "store-worker-other").await;
    let other_run = seed_run_and_lease(&app, other_project, other_worker).await;
    let wrong_run = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[
            text_part("run_id", &other_run.run_id.to_string()),
            file_part("file", Some("cross.txt"), None, b"hello"),
        ],
    )
    .await;
    wrong_run.assert_error(StatusCode::NOT_FOUND, "not_found");
    let malformed_id = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[
            text_part("task_id", "not-a-uuid"),
            file_part("file", Some("bad.txt"), None, b"hello"),
        ],
    )
    .await;
    malformed_id.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let extra_task = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, 'Other task')")
        .bind(extra_task)
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let mismatch = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[
            text_part("task_id", &extra_task.to_string()),
            text_part("run_id", &run.run_id.to_string()),
            file_part("file", Some("mismatch.txt"), None, b"hello"),
        ],
    )
    .await;
    mismatch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Cursor pagination, cursor scope binding and query validation.
    let mut created_ids = Vec::new();
    for (index, body) in ["page-a", "page-b", "page-c"].iter().enumerate() {
        let response = upload_project_artifact(
            &app,
            &project.to_string(),
            &member_session.mutation_headers(),
            &[
                text_part("kind", "list_page"),
                file_part("file", Some(&format!("{body}.txt")), None, body.as_bytes()),
            ],
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::CREATED,
            "page {index}: {}",
            response.text
        );
        created_ids.push(response.body["id"].as_str().unwrap().to_owned());
    }
    let page1 = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/artifacts?kind=list_page&limit=2"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page1.status, StatusCode::OK, "{}", page1.text);
    assert_eq!(page1.body["items"].as_array().unwrap().len(), 2);
    assert_eq!(page1.body["has_more"], true);
    let cursor = page1.body["next_cursor"]
        .as_str()
        .expect("cursor")
        .to_owned();
    let page2 = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/artifacts?kind=list_page&limit=2&cursor={cursor}"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page2.status, StatusCode::OK, "{}", page2.text);
    assert_eq!(page2.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(page2.body["has_more"], false);
    assert!(page2.body.get("next_cursor").is_none());
    let all_ids: Vec<&str> = page1.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .chain(page2.body["items"].as_array().unwrap())
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    for id in &created_ids {
        assert!(all_ids.contains(&id.as_str()));
    }
    let bad_scope = send_json(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{project}/artifacts?kind=list_page&limit=2&include_deleted=true&cursor={cursor}"
        ),
        member_session.read_headers(),
        None,
    )
    .await;
    bad_scope.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    for (query, expected_status, expected_code) in [
        (
            "limit=0",
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
        (
            "limit=201",
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
        ("bogus=1", StatusCode::BAD_REQUEST, "malformed_request"),
        (
            "include_deleted=maybe",
            StatusCode::BAD_REQUEST,
            "malformed_request",
        ),
        (
            "run_id=not-a-uuid",
            StatusCode::BAD_REQUEST,
            "malformed_request",
        ),
        ("kind=BadKind", StatusCode::BAD_REQUEST, "malformed_request"),
    ] {
        let response = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/projects/{project}/artifacts?{query}"),
            member_session.read_headers(),
            None,
        )
        .await;
        response.assert_error(expected_status, expected_code);
    }

    // PAT scope checks on project list and top-level metadata.
    let pat_read = create_pat(
        &app.pool,
        member,
        &[project],
        &["artifact:read"],
        false,
        "store-read-pat",
    )
    .await;
    let pat_list = send_json(
        &app,
        Method::GET,
        &project_url,
        p4_01_support::bearer_headers(&pat_read),
        None,
    )
    .await;
    assert_eq!(pat_list.status, StatusCode::OK, "{}", pat_list.text);
    let pat_write = create_pat(
        &app.pool,
        member,
        &[project],
        &["artifact:read", "artifact:write"],
        false,
        "store-rw-pat",
    )
    .await;
    let pat_upload = upload_project_artifact(
        &app,
        &project.to_string(),
        &p4_01_support::bearer_headers(&pat_write),
        &[file_part("file", Some("pat.txt"), None, b"pat upload")],
    )
    .await;
    assert_eq!(
        pat_upload.status,
        StatusCode::CREATED,
        "{}",
        pat_upload.text
    );

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn artifact_concurrent_same_hash_uploads_and_downloads_are_safe() {
    let Some(db) =
        migrated_test_db_or_skip("artifact_concurrent_same_hash_uploads_and_downloads_are_safe")
            .await
    else {
        return;
    };
    let app = TestApp::with_config(&db, |config| {
        config.max_bytes = 4096;
    });
    let owner = seed_account(&app.pool, "race-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "race-project", owner).await;
    let session = login(&app, "race-owner@example.test").await;
    let mut data = png_bytes();
    data.extend_from_slice(b"concurrent-unique-payload");
    let expected_hash = content_sha256(&data);
    let project_id = project.to_string();
    let headers_a = session.mutation_headers();
    let headers_b = session.mutation_headers();
    let parts_a = [file_part("file", Some("race-a.png"), None, &data)];
    let parts_b = [file_part("file", Some("race-b.png"), None, &data)];
    let (first, second) = tokio::join!(
        upload_project_artifact(&app, &project_id, &headers_a, &parts_a),
        upload_project_artifact(&app, &project_id, &headers_b, &parts_b)
    );
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.text);
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.text);
    assert_eq!(first.body["sha256"], expected_hash);
    assert_eq!(second.body["sha256"], expected_hash);
    assert_ne!(first.body["id"], second.body["id"]);
    let rows: i64 =
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM artifacts WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(rows, 2);
    assert_eq!(
        app.state
            .artifact_store()
            .scan_stored_blobs()
            .expect("scan")
            .len(),
        1
    );
    assert_eq!(
        app.state
            .artifact_store()
            .count_temp_files()
            .expect("temps"),
        0
    );
    let first_id = first.body["id"].as_str().unwrap();
    let second_id = second.body["id"].as_str().unwrap();
    let first_url = format!("/api/v1/artifacts/{first_id}");
    let second_url = format!("/api/v1/artifacts/{second_id}");
    let (download_a, download_b) = tokio::join!(
        send(&app, Method::GET, &first_url, session.read_headers(), None,),
        send(&app, Method::GET, &second_url, session.read_headers(), None,)
    );
    assert_eq!(download_a.status, StatusCode::OK, "{}", download_a.text);
    assert_eq!(download_b.status, StatusCode::OK, "{}", download_b.text);
    assert_eq!(download_a.bytes, data);
    assert_eq!(download_b.bytes, data);
    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn artifact_size_caps_apply_during_streaming_and_leave_no_temp_or_rows() {
    let Some(db) = migrated_test_db_or_skip(
        "artifact_size_caps_apply_during_streaming_and_leave_no_temp_or_rows",
    )
    .await
    else {
        return;
    };
    let app = TestApp::with_config(&db, |config| {
        config.max_bytes = 4096;
        config.image_max_bytes = 160;
        config.text_max_bytes = 64;
        config.max_image_dimension = 100;
    });
    let owner = seed_account(&app.pool, "cap-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "cap-project", owner).await;
    let session = login(&app, "cap-owner@example.test").await;
    let upload = |parts: Vec<p4_01_support::MultipartPart>| {
        let url_project = project.to_string();
        let headers = session.mutation_headers();
        let app_ref = &app;
        async move { upload_project_artifact(app_ref, &url_project, &headers, &parts).await }
    };

    let mut big_png = png_bytes();
    big_png.extend(vec![0_u8; 300]);
    let image_too_large = upload(vec![file_part("file", Some("big.png"), None, &big_png)]).await;
    image_too_large.assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");
    assert_eq!(image_too_large.body["error"]["details"]["max_bytes"], 160);
    let text_too_large = upload(vec![file_part("file", Some("big.txt"), None, &[b'a'; 65])]).await;
    text_too_large.assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");
    assert_eq!(text_too_large.body["error"]["details"]["max_bytes"], 64);
    let at_limit = upload(vec![file_part(
        "file",
        Some("limit.txt"),
        None,
        &[b'a'; 64],
    )])
    .await;
    assert_eq!(at_limit.status, StatusCode::CREATED, "{}", at_limit.text);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
    assert_eq!(
        app.state
            .artifact_store()
            .count_temp_files()
            .expect("temps"),
        0
    );
    assert_eq!(
        app.state
            .artifact_store()
            .scan_stored_blobs()
            .expect("scan")
            .len(),
        1
    );
    let audit_denied: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'artifact.upload_rejected' AND outcome = 'denied'",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(audit_denied >= 2);
    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn artifact_project_quota_caps_overrides_soft_delete_and_purge_accounting() {
    let Some(db) = migrated_test_db_or_skip(
        "artifact_project_quota_caps_overrides_soft_delete_and_purge_accounting",
    )
    .await
    else {
        return;
    };
    let app = TestApp::with_config(&db, |config| {
        config.max_bytes = 4096;
        config.project_max_bytes = Some(100);
        config.project_max_count = Some(3);
        config.soft_delete_grace_seconds = 0;
        config.tombstone_retention_seconds = 0;
    });
    let owner = seed_account(&app.pool, "quota-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "quota-project", owner).await;
    let other = seed_project(&app.pool, "quota-other", owner).await;
    let session = login(&app, "quota-owner@example.test").await;
    let service = ArtifactService::new(app.pool.clone(), app.state.artifact_store().clone());
    let actor = ArtifactActor::User {
        account_id: owner,
        token_id: None,
    };

    let upload_text = |project_id: Uuid, name: &str, len: usize| {
        let headers = session.mutation_headers();
        let project_string = project_id.to_string();
        let file_name = name.to_owned();
        let app_ref = &app;
        async move {
            upload_project_artifact(
                app_ref,
                &project_string,
                &headers,
                &[file_part("file", Some(&file_name), None, &vec![b'q'; len])],
            )
            .await
        }
    };

    let first = upload_text(project, "a.txt", 60).await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.text);
    let first_id = Uuid::parse_str(first.body["id"].as_str().unwrap()).unwrap();
    let over_bytes = upload_text(project, "b.txt", 50).await;
    over_bytes.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        over_bytes.body["error"]["details"]["limit"],
        "project_bytes"
    );
    assert_eq!(over_bytes.body["error"]["details"]["max_bytes"], 100);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts WHERE project_id = $1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
    let second = upload_text(project, "c.txt", 10).await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.text);
    let third = upload_text(project, "d.txt", 1).await;
    assert_eq!(third.status, StatusCode::CREATED, "{}", third.text);
    let over_count = upload_text(project, "e.txt", 1).await;
    over_count.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        over_count.body["error"]["details"]["limit"],
        "project_count"
    );
    assert_eq!(over_count.body["error"]["details"]["max_count"], 3);

    // Quota rejection is transactional: no metadata row, blob or temp file left behind.
    assert_eq!(
        app.state
            .artifact_store()
            .scan_stored_blobs()
            .expect("scan")
            .len(),
        3
    );
    assert_eq!(
        app.state
            .artifact_store()
            .count_temp_files()
            .expect("temps"),
        0
    );

    // Per-project override persists and applies on top of central config defaults.
    service
        .set_project_quota(
            other,
            Some(50),
            Some(1),
            actor,
            OffsetDateTime::now_utc(),
            None,
        )
        .await
        .expect("quota override other");
    let other_quota = service.project_quota(other).await.expect("quota");
    assert_eq!(other_quota.max_bytes, Some(50));
    assert_eq!(other_quota.max_count, Some(1));
    let override_reject = upload_text(other, "o1.txt", 60).await;
    override_reject.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        override_reject.body["error"]["details"]["limit"],
        "project_bytes"
    );
    assert_eq!(override_reject.body["error"]["details"]["max_bytes"], 50);
    let override_ok = upload_text(other, "o2.txt", 20).await;
    assert_eq!(
        override_ok.status,
        StatusCode::CREATED,
        "{}",
        override_ok.text
    );
    let override_count = upload_text(other, "o3.txt", 1).await;
    override_count.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        override_count.body["error"]["details"]["limit"],
        "project_count"
    );

    service
        .set_project_quota(
            project,
            Some(1000),
            Some(10),
            actor,
            OffsetDateTime::now_utc(),
            None,
        )
        .await
        .expect("override project quota");
    let quota_after = service.project_quota(project).await.expect("quota");
    assert_eq!(quota_after.max_bytes, Some(1000));
    assert_eq!(quota_after.max_count, Some(10));

    // Soft delete still counts toward quota until purge; cleanup purges and frees bytes.
    service
        .soft_delete(first_id, actor, OffsetDateTime::now_utc(), None)
        .await
        .expect("soft delete");
    assert!(
        service.check_quota(project, 950, 1).await.is_err(),
        "soft-deleted bytes still count"
    );
    let now = OffsetDateTime::now_utc() + time::Duration::seconds(5);
    let report = service
        .cleanup(
            now,
            CleanupPolicy::from_config(&app.config),
            ArtifactActor::System,
            None,
        )
        .await
        .expect("cleanup");
    assert!(report.purged_artifacts >= 1);
    assert!(report.blobs_removed >= 1);
    assert!(report.tombstones_deleted >= 1);
    assert!(
        service.check_quota(project, 950, 1).await.is_ok(),
        "purged artifacts stop counting toward quota"
    );
    let audit_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'artifact.upload_rejected'",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(audit_rows >= 3);
    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn artifact_total_quota_caps_bytes_and_count_across_projects() {
    let Some(db) =
        migrated_test_db_or_skip("artifact_total_quota_caps_bytes_and_count_across_projects").await
    else {
        return;
    };
    let app = TestApp::with_config(&db, |config| {
        config.max_bytes = 4096;
        config.project_max_bytes = Some(500);
        config.project_max_count = Some(100);
        config.total_max_bytes = Some(170);
        config.total_max_count = Some(4);
    });
    let owner = seed_account(&app.pool, "total-owner@example.test", "owner").await;
    let project_a = seed_project(&app.pool, "total-a", owner).await;
    let project_b = seed_project(&app.pool, "total-b", owner).await;
    let session = login(&app, "total-owner@example.test").await;
    let upload_text = |project_id: Uuid, name: &str, len: usize| {
        let headers = session.mutation_headers();
        let project_string = project_id.to_string();
        let file_name = name.to_owned();
        let app_ref = &app;
        async move {
            upload_project_artifact(
                app_ref,
                &project_string,
                &headers,
                &[file_part("file", Some(&file_name), None, &vec![b't'; len])],
            )
            .await
        }
    };
    let first = upload_text(project_a, "a1.txt", 60).await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.text);
    let second = upload_text(project_a, "a2.txt", 10).await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.text);
    let third = upload_text(project_a, "a3.txt", 1).await;
    assert_eq!(third.status, StatusCode::CREATED, "{}", third.text);
    let fourth = upload_text(project_b, "b1.txt", 90).await;
    assert_eq!(fourth.status, StatusCode::CREATED, "{}", fourth.text);
    let over_bytes = upload_text(project_b, "b2.txt", 20).await;
    over_bytes.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(over_bytes.body["error"]["details"]["limit"], "total_bytes");
    assert_eq!(over_bytes.body["error"]["details"]["max_bytes"], 170);
    let over_count = upload_text(project_b, "b3.txt", 5).await;
    over_count.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(over_count.body["error"]["details"]["limit"], "total_count");
    assert_eq!(over_count.body["error"]["details"]["max_count"], 4);
    drop(app);
    db.cleanup().await.expect("cleanup");
}
