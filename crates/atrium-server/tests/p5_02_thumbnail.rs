//! PNG derivation through real capture, artifact and replay routes.
#![allow(clippy::too_many_lines)]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "p4_01_support/mod.rs"]
mod p4_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
#[path = "support/mod.rs"]
mod support;

use atrium_server::visual::{VisualConfig, install_visual_config};
use axum::http::{HeaderMap, Method, StatusCode};
use p2_07_support::{
    TestResponse, bearer_headers, create_pat, login, seed_account, seed_project, send_json,
};
use p5_support::*;
use serde_json::Value;
use support::db::migrated_test_db_or_skip;
use uuid::Uuid;

// The production decoder deliberately declines extra work if both slots
// are busy. Avoid testing saturation accidentally across independent databases.
static TEST_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

fn enabled(db: &support::db::TestDatabase) -> P5App {
    install_visual_config(VisualConfig::from_lookup(|key| {
        (key == "ATRIUM_VISUAL_PNG_THUMBNAILS").then(|| "1".into())
    }));
    default_app(db)
}

fn screenshot() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 640, 320);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .add_text_chunk("Comment".into(), "private metadata".into())
        .unwrap();
    let mut writer = encoder.write_header().unwrap();
    let pixels = [[10, 20, 30, 255].repeat(320), [40, 50, 60, 127].repeat(320)]
        .concat()
        .repeat(320);
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    bytes
}

async fn upload(
    app: &P5App,
    project: Uuid,
    headers: &HeaderMap,
    bytes: &[u8],
    key: Option<&str>,
) -> Value {
    let response = upload_capture(
        app,
        project,
        headers,
        &screenshot_metadata(640, 320, vec![]),
        Some(bytes),
        None,
        key,
        "private.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body
}

async fn get(app: &P5App, path: &str, headers: HeaderMap) -> TestResponse {
    send_json(app, Method::GET, path, headers, None).await
}

async fn preview_reference(app: &P5App, project: Uuid, owner: Uuid, thumbnail: Uuid) -> Uuid {
    let task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::DesignStudy,
        "Review",
    )
    .await;
    let study = new_id();
    let round = new_id();
    let variant = new_id();
    sqlx::query("INSERT INTO design_studies(id,project_id,task_id,title,created_by) VALUES ($1,$2,$3,'Review',$4)")
        .bind(study).bind(project).bind(task).bind(owner).execute(&app.pool).await.unwrap();
    sqlx::query("INSERT INTO design_rounds(id,study_id,round_number) VALUES ($1,$2,1)")
        .bind(round)
        .bind(study)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO design_variants(id,study_id,round_id,variant_key,name,viewport,preview_artifact_id)
        VALUES ($1,$2,$3,'sample','Sample','{}',$4)")
        .bind(variant).bind(study).bind(round).bind(thumbnail).execute(&app.pool).await.unwrap();
    variant
}

#[tokio::test]
async fn revoked_source_hides_thumbnail_on_every_artifact_read() {
    let _slot = TEST_SLOTS.acquire().await.unwrap();
    let Some(db) = migrated_test_db_or_skip("thumbnail_reads").await else {
        return;
    };
    let app = enabled(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "thumbnail", owner).await;
    let session = login(&app, "owner@example.test").await;
    let bytes = screenshot();
    let body = upload(&app, project, &session.mutation_headers(), &bytes, None).await;
    let capture = body["capture"]["id"].as_str().unwrap();
    let thumb = &body["capture"]["derivation"]["artifacts"][0];
    let id = Uuid::parse_str(thumb["artifact_id"].as_str().unwrap()).unwrap();
    let source = Uuid::parse_str(thumb["source_artifact_id"].as_str().unwrap()).unwrap();
    let variant = preview_reference(&app, project, owner, id).await;
    let paths = [
        format!("/api/v1/artifacts/{id}"),
        format!("/api/v1/artifacts/{id}/metadata"),
        format!("/api/v1/artifacts/{id}/preview"),
        format!("/api/v1/artifacts/{id}/preview/descriptor"),
        format!("/api/v1/design/variants/{variant}/preview"),
        format!("/api/v1/design/variants/{variant}/preview/descriptor"),
    ];
    let list = format!(
        "/api/v1/projects/{project}/artifacts?include_deleted=true&kind=capture_thumbnail&limit=1"
    );
    for path in &paths {
        let response = get(&app, path, session.read_headers()).await;
        assert_eq!(response.status, StatusCode::OK, "{path}: {}", response.text);
    }
    let page = get(&app, &list, session.read_headers()).await;
    assert_eq!(page.body["items"][0]["id"], id.to_string(), "{}", page.text);
    let design = create_pat(
        &app.pool,
        owner,
        &[project],
        &["design:read"],
        true,
        "Design only",
    )
    .await;
    for path in &paths[2..] {
        assert_eq!(
            get(&app, path, bearer_headers(&design)).await.status,
            StatusCode::FORBIDDEN,
            "{path}"
        );
    }
    let token =
        p4_support::create_agent_token(&app.pool, owner, &[project], &["worker:execute"], None)
            .await;
    assert_eq!(
        get(
            &app,
            &format!("/api/v1/worker/artifacts/{id}"),
            bearer_headers(&token)
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    let blocked = || async {
        for path in &paths {
            let response = get(&app, path, session.read_headers()).await;
            assert_eq!(response.status, StatusCode::NOT_FOUND, "{path}");
        }
        let page = get(&app, &list, session.read_headers()).await;
        assert_eq!(page.status, StatusCode::OK);
        assert_eq!(page.body["items"], serde_json::json!([]));
        let summary = get(
            &app,
            &format!("/api/v1/captures/{capture}/derivations"),
            session.read_headers(),
        )
        .await;
        assert_eq!(summary.body["status"], "unavailable");
        let captures = get(
            &app,
            &format!("/api/v1/projects/{project}/captures"),
            session.read_headers(),
        )
        .await;
        let item = captures.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == capture)
            .unwrap();
        assert_eq!(item["derivation"]["status"], "unavailable");
    };
    sqlx::query("UPDATE artifacts SET deleted_at=now() WHERE id=$1")
        .bind(source)
        .execute(&app.pool)
        .await
        .unwrap();
    blocked().await;
    sqlx::query("UPDATE artifacts SET deleted_at=NULL,retention_until=now()-interval '1 second' WHERE id=$1")
        .bind(source).execute(&app.pool).await.unwrap();
    blocked().await;
    sqlx::query("UPDATE artifacts SET retention_until=NULL WHERE id=$1")
        .bind(source)
        .execute(&app.pool)
        .await
        .unwrap();
    let restore = app.lose_blob(source).await;
    blocked().await;
    restore();
    let other = seed_project(&app.pool, "moved", owner).await;
    sqlx::query("UPDATE artifacts SET project_id=$2 WHERE id=$1")
        .bind(source)
        .bind(other)
        .execute(&app.pool)
        .await
        .unwrap();
    blocked().await;
    sqlx::query("UPDATE artifacts SET project_id=$2 WHERE id=$1")
        .bind(source)
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let source_key =
        atrium_server::artifacts::storage_key_for(&atrium_server::artifacts::sha256_hex(&bytes));
    let source_path = app.artifact_root.join(source_key);
    let mut damaged = bytes.clone();
    damaged[0] ^= 1;
    std::fs::write(&source_path, damaged).unwrap();
    for path in &paths {
        assert_eq!(
            get(&app, path, session.read_headers()).await.status,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    // Same-size corruption requires a hash read, deliberately deferred on lists.
    assert_eq!(
        get(&app, &list, session.read_headers()).await.body["items"][0]["id"],
        id.to_string()
    );
    std::fs::write(source_path, &bytes).unwrap();
    assert_eq!(
        get(&app, &paths[0], session.read_headers()).await.status,
        StatusCode::OK
    );
    sqlx::query("INSERT INTO project_artifact_quotas(project_id,max_count) VALUES ($1,3)")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let different = upload(&app, project, &session.mutation_headers(), &bytes, None).await;
    let foreign = Uuid::parse_str(
        different["capture"]["media"]["artifact_id"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    sqlx::query("UPDATE visual_derived_artifacts SET source_artifact_id=$2 WHERE artifact_id=$1")
        .bind(id)
        .bind(foreign)
        .execute(&app.pool)
        .await
        .unwrap();
    blocked().await;
    sqlx::query("DELETE FROM visual_derived_artifacts WHERE artifact_id=$1")
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    blocked().await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn thumbnail_roundtrip_and_replay() {
    let _slot = TEST_SLOTS.acquire().await.unwrap();
    let Some(db) = migrated_test_db_or_skip("thumbnail_roundtrip").await else {
        return;
    };
    let app = enabled(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "thumbnail", owner).await;
    let session = login(&app, "owner@example.test").await;
    let bytes = screenshot();
    let headers = session.mutation_headers();
    let submit = || {
        upload(
            &app,
            project,
            &headers,
            &bytes,
            Some("thumbnail-roundtrip-01"),
        )
    };
    let body = submit().await;
    let summary = &body["capture"]["derivation"];
    assert_eq!(summary["status"], "ready", "{summary}");
    assert_eq!(summary, &body["round"]["derivation"]);
    assert_eq!(body["uploaded_parts"].as_array().unwrap().len(), 1);
    assert_eq!(body["round"]["artifacts"].as_array().unwrap().len(), 1);
    assert_eq!(body, submit().await);
    assert_eq!(count_rows(&app.pool, "visual_derived_artifacts").await, 1);
    assert_eq!(count_rows(&app.pool, "artifacts").await, 2);
    let thumb = &summary["artifacts"][0];
    assert_eq!(
        thumb["source_artifact_id"],
        body["capture"]["media"]["artifact_id"]
    );
    assert_eq!(thumb["kind"], "thumbnail");
    assert_eq!(thumb["mime"], "image/png");
    assert_eq!(thumb["width"], 320);
    assert_eq!(thumb["height"], 160);
    let capture = body["capture"]["id"].as_str().unwrap();
    let round = body["round"]["id"].as_str().unwrap();
    let path = format!("/api/v1/captures/{capture}/derivations");
    let artifact = format!(
        "/api/v1/artifacts/{}",
        thumb["artifact_id"].as_str().unwrap()
    );
    assert_eq!(
        &get(&app, &path, session.read_headers()).await.body,
        summary
    );
    assert_eq!(
        &get(
            &app,
            &format!("/api/v1/rounds/{round}"),
            session.read_headers()
        )
        .await
        .body["derivation"],
        summary
    );
    let download = get(&app, &artifact, session.read_headers()).await;
    assert_eq!(download.status, StatusCode::OK);
    assert_eq!(download.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(
        download.header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    assert_eq!(thumb["size_bytes"], download.bytes.len());
    assert_eq!(
        thumb["sha256"],
        atrium_server::artifacts::content_sha256(&download.bytes)
    );
    let mut reader = png::Decoder::new(std::io::Cursor::new(&download.bytes))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let frame = reader.next_frame(&mut pixels).unwrap();
    reader.finish().unwrap();
    assert_eq!(reader.info().uncompressed_latin1_text.len(), 0);
    assert_eq!((frame.width, frame.height), (320, 160));
    assert_eq!(&pixels[..4], &[10, 20, 30, 255]);
    assert_eq!(&pixels[pixels.len() - 4..], &[40, 50, 60, 127]);
    let other = seed_project(&app.pool, "other", owner).await;
    let token = create_pat(
        &app.pool,
        owner,
        &[other],
        &["artifact:read", "capture:read", "task:read"],
        true,
        "Other",
    )
    .await;
    for uri in [&path, &artifact] {
        assert_eq!(
            get(&app, uri, bearer_headers(&token)).await.status,
            StatusCode::NOT_FOUND
        );
    }
    let token = create_pat(
        &app.pool,
        owner,
        &[project],
        &["capture:read"],
        true,
        "Metadata",
    )
    .await;
    assert_eq!(
        get(&app, &artifact, bearer_headers(&token)).await.status,
        StatusCode::FORBIDDEN
    );
    let team_pat = create_pat(
        &app.pool,
        owner,
        &[project],
        &["artifact:read", "capture:read", "task:read"],
        true,
        "Team",
    )
    .await;
    assert_eq!(
        get(&app, &artifact, bearer_headers(&team_pat)).await.status,
        StatusCode::OK
    );
    let teams = sqlx::query(
        "INSERT INTO personal_access_token_teams(token_id,team_id,created_at)
        SELECT p.id,t.id,now() FROM personal_access_tokens p CROSS JOIN teams t
        WHERE p.name='Team' AND t.project_id=$1 AND t.is_default",
    )
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    assert_eq!(teams.rows_affected(), 1);
    for uri in [&path, &artifact] {
        assert_eq!(
            get(&app, uri, bearer_headers(&team_pat)).await.status,
            StatusCode::NOT_FOUND
        );
    }
    let id = Uuid::parse_str(thumb["artifact_id"].as_str().unwrap()).unwrap();
    let restore = app.lose_blob(id).await;
    assert_eq!(
        get(&app, &path, session.read_headers()).await.body["status"],
        "unavailable"
    );
    let replay = submit().await;
    assert_eq!(replay["capture"]["id"], capture);
    assert_eq!(replay["capture"]["derivation"]["status"], "unavailable");
    restore();
    assert_eq!(body, submit().await);
    let source = Uuid::parse_str(thumb["source_artifact_id"].as_str().unwrap()).unwrap();
    sqlx::query("UPDATE artifacts SET deleted_at=now() WHERE id=$1")
        .bind(source)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        get(&app, &path, session.read_headers()).await.body["status"],
        "unavailable"
    );
    sqlx::query("UPDATE artifacts SET deleted_at=NULL WHERE id=$1")
        .bind(source)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE artifacts SET retention_until=now()-interval '1 second' WHERE id=$1")
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        get(&app, &artifact, session.read_headers()).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        get(&app, &path, session.read_headers()).await.body["status"],
        "unavailable"
    );
    sqlx::query("UPDATE artifacts SET retention_until=NULL,deleted_at=now() WHERE id=$1")
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        get(&app, &artifact, session.read_headers()).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        submit().await["round"]["derivation"]["status"],
        "unavailable"
    );
    assert_eq!(count_rows(&app.pool, "visual_derived_artifacts").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn unsupported_and_unverified_images_preserve_only_the_upload() {
    let _slot = TEST_SLOTS.acquire().await.unwrap();
    let Some(db) = migrated_test_db_or_skip("thumbnail_invalid").await else {
        return;
    };
    let app = enabled(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "thumbnail", owner).await;
    let session = login(&app, "owner@example.test").await;
    let headers = session.mutation_headers();
    let mut broken = screenshot();
    broken.pop();
    let mut trailing = screenshot();
    trailing.extend_from_slice(b"trailing payload");
    let mut corrupt = screenshot();
    let index = corrupt.windows(4).position(|w| w == b"IDAT").unwrap();
    corrupt[index + 7] ^= 1;
    for image in [
        png_bytes(640, 320, 0),
        jpeg_bytes(640, 320),
        broken,
        trailing,
        corrupt,
    ] {
        let body = upload(&app, project, &headers, &image, None).await;
        assert_eq!(body["capture"]["derivation"]["status"], "unavailable");
        assert_eq!(
            body["round"]["derivation"]["artifacts"],
            serde_json::json!([])
        );
        let id = body["capture"]["media"]["artifact_id"].as_str().unwrap();
        assert_eq!(
            get(
                &app,
                &format!("/api/v1/artifacts/{id}"),
                session.read_headers()
            )
            .await
            .bytes,
            image
        );
    }
    let mut tall = vec![];
    let mut encoder = png::Encoder::new(&mut tall, 1, 8193);
    encoder.set_color(png::ColorType::Rgb);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&vec![0; 8193 * 3])
        .unwrap();
    let result = upload_capture(
        &app,
        project,
        &headers,
        &screenshot_metadata(1, 8193, vec![]),
        Some(&tall),
        None,
        None,
        "tall.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    assert_eq!(
        result.body["capture"]["derivation"]["status"],
        "unavailable"
    );
    assert_eq!(count_rows(&app.pool, "visual_derived_artifacts").await, 0);
    assert_eq!(count_rows(&app.pool, "artifacts").await, 6);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn failed_original_publication_leaves_no_thumbnail_or_receipt() {
    let _slot = TEST_SLOTS.acquire().await.unwrap();
    let Some(db) = migrated_test_db_or_skip("thumbnail_rollback").await else {
        return;
    };
    let app = enabled(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "thumbnail", owner).await;
    let session = login(&app, "owner@example.test").await;
    let mut tiny = Vec::new();
    let mut encoder = png::Encoder::new(&mut tiny, 2, 1);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[10, 20, 30, 40, 50, 60]).unwrap();
    writer.finish().unwrap();
    let metadata = screenshot_metadata(2, 1, vec![]);
    let store = app.state.artifact_store();
    let key = store
        .store_blob(&atrium_server::artifacts::sha256_hex(&tiny), &tiny)
        .unwrap();
    let path = app.artifact_root.join(key);
    std::fs::write(&path, b"broken").unwrap();
    let headers = session.mutation_headers();
    let submit = || {
        upload_capture(
            &app,
            project,
            &headers,
            &metadata,
            Some(&tiny),
            None,
            Some("thumbnail-rollback-01"),
            "tiny.png",
            None,
        )
    };
    assert!(!submit().await.status.is_success());
    assert_eq!(count_rows(&app.pool, "artifacts").await, 0);
    assert_eq!(count_rows(&app.pool, "visual_derived_artifacts").await, 0);
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 0);
    assert_eq!(store.scan_stored_blobs().unwrap().len(), 1);
    assert_eq!(std::fs::read(&path).unwrap(), b"broken");
    std::fs::write(path, &tiny).unwrap();
    let response = submit().await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let capture = &response.body["capture"];
    assert_eq!(capture["derivation"]["status"], "ready");
    assert_ne!(
        capture["derivation"]["artifacts"][0]["sha256"],
        capture["media"]["sha256"]
    );
    assert_eq!(store.scan_stored_blobs().unwrap().len(), 2);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn corrupt_existing_thumbnail_target_rolls_back_optional_publication() {
    let _slot = TEST_SLOTS.acquire().await.unwrap();
    let Some(db) = migrated_test_db_or_skip("thumbnail_storage").await else {
        return;
    };
    let app = enabled(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "thumbnail", owner).await;
    let session = login(&app, "owner@example.test").await;
    let headers = session.mutation_headers();
    let bytes = screenshot();
    let first = upload(&app, project, &headers, &bytes, None).await;
    assert_eq!(first["capture"]["derivation"]["status"], "ready");
    let key: String =
        sqlx::query_scalar("SELECT storage_key FROM artifacts WHERE kind='capture_thumbnail'")
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert!(atrium_server::artifacts::is_valid_storage_key(&key));
    let path = app.artifact_root.join(key);
    let saved = std::fs::read(&path).unwrap();
    std::fs::write(&path, b"broken").unwrap();
    let second = upload(&app, project, &headers, &bytes, Some("storage-failure-01")).await;
    assert_eq!(second["capture"]["derivation"]["status"], "unavailable");
    assert_eq!(
        second,
        upload(&app, project, &headers, &bytes, Some("storage-failure-01")).await
    );
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 2);
    assert_eq!(count_rows(&app.pool, "visual_derived_artifacts").await, 1);
    assert_eq!(count_rows(&app.pool, "artifacts").await, 3);
    std::fs::write(path, saved).unwrap();
    let limited = seed_project(&app.pool, "limited", owner).await;
    sqlx::query("INSERT INTO project_artifact_quotas(project_id,max_count) VALUES ($1,1)")
        .bind(limited)
        .execute(&app.pool)
        .await
        .unwrap();
    let result = upload(&app, limited, &headers, &bytes, None).await;
    assert_eq!(result["capture"]["derivation"]["status"], "unavailable");
    assert_eq!(count_rows(&app.pool, "artifacts").await, 4);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn task_round_owns_a_preview_but_only_the_source_is_evidence() {
    let _slot = TEST_SLOTS.acquire().await.unwrap();
    let Some(db) = migrated_test_db_or_skip("thumbnail_round").await else {
        return;
    };
    let app = enabled(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "thumbnail", owner).await;
    let session = login(&app, "owner@example.test").await;
    let task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Check screenshot",
    )
    .await;
    let shot = screenshot();
    let result = upload_round_multipart(
        &app,
        task,
        &session.mutation_headers(),
        &screenshot_metadata(640, 320, vec![]),
        &shot,
        "private.png",
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    let round = &result.body["round"];
    assert_eq!(round["derivation"]["status"], "ready");
    let id = Uuid::parse_str(round["id"].as_str().unwrap()).unwrap();
    let matches:i64=sqlx::query_scalar(
        "SELECT count(*) FROM visual_derived_artifacts d
         JOIN artifacts a ON a.id=d.artifact_id
         JOIN artifacts s ON s.id=d.source_artifact_id
         JOIN visual_round_artifacts e ON e.round_id=d.round_id AND e.artifact_id=s.id
         WHERE d.round_id=$1 AND d.project_id=$2 AND d.status='ready'
         AND a.task_id=$3 AND s.task_id=$3 AND a.uploaded_by=$4
         AND a.filename='thumbnail.png' AND a.retention_until IS NOT DISTINCT FROM s.retention_until")
        .bind(id).bind(project).bind(task).bind(owner).fetch_one(&app.pool).await.unwrap();
    assert_eq!(matches, 1);
    assert_eq!(count_rows(&app.pool, "visual_round_artifacts").await, 1);
    let page = get(
        &app,
        &format!("/api/v1/tasks/{task}/rounds"),
        session.read_headers(),
    )
    .await;
    assert_eq!(page.body["items"][0]["derivation"], round["derivation"]);
    let original = Uuid::parse_str(
        round["derivation"]["artifacts"][0]["source_artifact_id"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let restore = app.lose_blob(original).await;
    let page = get(
        &app,
        &format!("/api/v1/tasks/{task}/rounds"),
        session.read_headers(),
    )
    .await;
    assert_eq!(page.body["items"][0]["derivation"]["status"], "unavailable");
    restore();
    db.cleanup().await.unwrap();
}
