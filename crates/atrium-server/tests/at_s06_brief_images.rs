//! AT-S06 Brief reference images (real Postgres + shared content-addressed artifact store):
//! private original import, metadata-only revision saves, second-client original dimensions and
//! pixel-mapped active regions, project isolation, unavailable-original preview fallback and
//! repeated-import deduplication. Synthetic PNG bytes are generated in code; no private image
//! fixtures are committed.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "support/mod.rs"]
mod support;

use std::collections::BTreeSet;

use atrium_server::db::migrations;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode, header};
use serde_json::json;
use sqlx::PgPool;
use tokio::sync::{mpsc, oneshot};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::ReceiverStream;
use tower::ServiceExt;
use uuid::Uuid;

use p2_07_support::{
    TestApp, add_membership, bearer_headers, create_pat, file_part, login, multipart_request_body,
    seed_account, seed_project, send, send_json, text_part,
};
use support::db::migrated_test_db_or_skip;

fn mutation_json(session: &p2_07_support::Session, extra: &[(&str, &str)]) -> HeaderMap {
    let mut headers = session.mutation_headers();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    for (name, value) in extra {
        headers.insert(
            axum::http::HeaderName::from_bytes(name.as_bytes()).expect("header name"),
            HeaderValue::from_str(value).expect("header value"),
        );
    }
    headers
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0_u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut a = 1_u32;
    let mut b = 0_u32;
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn push_png_chunk(output: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    output.extend_from_slice(&u32::try_from(data.len()).expect("chunk size").to_be_bytes());
    let crc_start = output.len();
    output.extend_from_slice(&kind);
    output.extend_from_slice(data);
    output.extend_from_slice(&crc32(&output[crc_start..]).to_be_bytes());
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut output = vec![0x78, 0x01];
    if data.is_empty() {
        output.extend_from_slice(&[0x01, 0x00, 0x00, 0xff, 0xff]);
    } else {
        let chunks: Vec<&[u8]> = data.chunks(65_535).collect();
        for (index, chunk) in chunks.iter().enumerate() {
            let last = index + 1 == chunks.len();
            output.push(u8::from(last));
            let len = u16::try_from(chunk.len()).expect("stored deflate block fits");
            output.extend_from_slice(&len.to_le_bytes());
            output.extend_from_slice(&(!len).to_le_bytes());
            output.extend_from_slice(chunk);
        }
    }
    output.extend_from_slice(&adler32(data).to_be_bytes());
    output
}

/// Builds a valid synthetic PNG (real CRCs, zlib IDAT and IEND) entirely in code.
fn synthetic_png(width: u32, height: u32, seed: &[u8]) -> Vec<u8> {
    let width_usize = usize::try_from(width).expect("width fits usize");
    let height_usize = usize::try_from(height).expect("height fits usize");
    let mut raw = Vec::with_capacity((1 + width_usize * 3) * height_usize);
    for y in 0..height_usize {
        raw.push(0);
        let y_byte = u8::try_from(y & 0xff).expect("y byte");
        for x in 0..width_usize {
            let salt = if seed.is_empty() {
                0
            } else {
                seed[(x + y) % seed.len()]
            };
            let x_byte = u8::try_from(x & 0xff).expect("x byte");
            raw.push(x_byte.wrapping_add(salt).wrapping_add(1));
            raw.push(y_byte.wrapping_mul(3).wrapping_add(salt));
            raw.push((x_byte ^ y_byte).wrapping_add(salt));
        }
    }
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    push_png_chunk(&mut bytes, *b"IHDR", &ihdr);
    push_png_chunk(&mut bytes, *b"IDAT", &zlib_stored(&raw));
    push_png_chunk(&mut bytes, *b"IEND", &[]);
    bytes
}

async fn create_brief(
    app: &TestApp,
    project: Uuid,
    session: &p2_07_support::Session,
    title: &str,
) -> String {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        mutation_json(session, &[]),
        Some(&json!({"title": title})),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body["id"].as_str().expect("brief id").to_owned()
}

async fn upload_image(
    app: &TestApp,
    project: Uuid,
    brief: &str,
    session: &p2_07_support::Session,
    parts: &[p2_07_support::MultipartPart],
) -> p2_07_support::TestResponse {
    let (content_type, body) = multipart_request_body(parts);
    let mut headers = session.mutation_headers();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).expect("multipart content type"),
    );
    send(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief}/images"),
        headers,
        Some(body),
    )
    .await
}

struct InFlightUpload {
    started: oneshot::Receiver<()>,
    remainder: mpsc::Sender<Result<Vec<u8>, std::io::Error>>,
    rest: Vec<u8>,
    handle: tokio::task::JoinHandle<p2_07_support::TestResponse>,
}

impl InFlightUpload {
    async fn wait_started(&mut self) {
        (&mut self.started)
            .await
            .expect("server began reading multipart body");
    }

    async fn finish(self) -> p2_07_support::TestResponse {
        self.remainder
            .send(Ok(self.rest))
            .await
            .expect("send remaining multipart body");
        drop(self.remainder);
        self.handle.await.expect("in-flight upload task")
    }
}

/// Starts a multipart import and pauses after the server polls the first body chunk: the handler
/// has already passed its pre-upload authorization/brief checks and is reading the multipart
/// stream while the caller can commit a concurrent membership or brief-state change.
async fn start_in_flight_upload(
    app: &TestApp,
    project: Uuid,
    brief: &str,
    session: &p2_07_support::Session,
    parts: &[p2_07_support::MultipartPart],
) -> InFlightUpload {
    let (content_type, body) = multipart_request_body(parts);
    let split = (body.len() / 3).max(1);
    let (first, rest) = body.split_at(split);
    let (chunk_tx, chunk_rx) = mpsc::channel::<Result<Vec<u8>, std::io::Error>>(4);
    let (started_tx, started) = oneshot::channel();
    chunk_tx
        .send(Ok(first.to_vec()))
        .await
        .expect("queue first multipart chunk");
    let mut started_tx = Some(started_tx);
    let stream = ReceiverStream::new(chunk_rx).map(move |chunk| {
        if let Some(notify) = started_tx.take() {
            let _ = notify.send(());
        }
        chunk
    });
    let mut headers = session.mutation_headers();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).expect("multipart content type"),
    );
    headers.insert(
        header::USER_AGENT,
        HeaderValue::from_static("AtriumP207Test/1.0"),
    );
    let mut builder = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/v1/projects/{project}/briefs/{brief}/images"));
    for (name, value) in &headers {
        builder = builder.header(name, value);
    }
    let request = builder
        .body(Body::from_stream(stream))
        .expect("streaming request");
    let router = app.router.clone();
    let handle = tokio::spawn(async move {
        let response = router.oneshot(request).await.expect("infallible response");
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
            .await
            .expect("read body")
            .to_vec();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let body = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
        p2_07_support::TestResponse {
            status,
            headers,
            body,
            text,
            bytes,
        }
    });
    InFlightUpload {
        started,
        remainder: chunk_tx,
        rest: rest.to_vec(),
        handle,
    }
}

async fn assert_no_brief_image_side_effects(app: &TestApp, project: Uuid, brief: &str) {
    let brief_uuid = Uuid::parse_str(brief).expect("brief uuid");
    let attachments: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM brief_images WHERE project_id = $1 AND brief_id = $2",
    )
    .bind(project)
    .bind(brief_uuid)
    .fetch_one(&app.pool)
    .await
    .expect("attachment count");
    assert_eq!(
        attachments, 0,
        "in-flight rejection must not add attachments"
    );
    let artifacts: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts WHERE project_id = $1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .expect("artifact count");
    assert_eq!(artifacts, 0, "in-flight rejection must not add artifacts");
    let regions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM brief_image_regions WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("region count");
    assert_eq!(regions, 0, "in-flight rejection must not add regions");
    let import_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'brief.image_imported'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("import event count");
    assert_eq!(
        import_events, 0,
        "in-flight rejection must not emit import events"
    );
}

fn regions_json() -> String {
    json!([
        {
            "label": "Primary card",
            "note": "Active area compared with the HTML card",
            "active": true,
            "html_selector": "main > .card",
            "x": 0.1,
            "y": 0.2,
            "width": 0.3,
            "height": 0.4
        },
        {
            "label": "Secondary note",
            "note": "Muted area",
            "active": false,
            "x": 0.5,
            "y": 0.5,
            "width": 0.25,
            "height": 0.25
        }
    ])
    .to_string()
}

struct Import {
    app: TestApp,
    project: Uuid,
    owner: Uuid,
    brief: String,
    session: p2_07_support::Session,
    original: Vec<u8>,
    preview: Vec<u8>,
}

impl Import {
    async fn new(db: &support::db::TestDatabase) -> Self {
        let app = TestApp::new(db, 2 * 1024 * 1024);
        let owner = seed_account(&app.pool, "image-owner@example.test", "owner").await;
        let project = seed_project(&app.pool, "image-import", owner).await;
        let session = login(&app, "image-owner@example.test").await;
        let brief = create_brief(&app, project, &session, "Image pair").await;
        Self {
            app,
            project,
            owner,
            brief,
            session,
            original: synthetic_png(32, 24, b"full"),
            preview: synthetic_png(16, 12, b"small"),
        }
    }

    async fn submit(&self) -> p2_07_support::TestResponse {
        upload_image(
            &self.app,
            self.project,
            &self.brief,
            &self.session,
            &[
                file_part("file", Some("full.png"), None, &self.original),
                file_part("preview", Some("small.png"), None, &self.preview),
                text_part("regions", &regions_json()),
            ],
        )
        .await
    }

    fn path(&self, bytes: &[u8]) -> std::path::PathBuf {
        self.app
            .artifact_root
            .join(atrium_server::artifacts::storage_key_for(
                &atrium_server::artifacts::sha256_hex(bytes),
            ))
    }

    async fn empty(&self) {
        assert_no_brief_image_side_effects(&self.app, self.project, &self.brief).await;
        assert!(
            !self.path(&self.original).exists(),
            "original was installed before commit"
        );
        assert_eq!(
            self.app.state.artifact_store().count_temp_files().unwrap(),
            0
        );
    }
}

#[tokio::test]
async fn brief_pair_edit_revoked_while_saving_preserves_title_and_regions() {
    let Some(db) = migrated_test_db_or_skip("brief_pair_edit").await else {
        return;
    };
    let i = Import::new(&db).await;
    let saved = i.submit().await;
    let id = saved.body["image"]["id"].as_str().unwrap();
    let url = format!(
        "/api/v1/projects/{}/briefs/{}/images/{id}",
        i.project, i.brief
    );
    let response = support::db::during_write(
        &i.app.pool,
        "audit_events",
        send_json(
            &i.app,
            Method::PATCH,
            &url,
            mutation_json(&i.session, &[("if-match", "W/\"1\"")]),
            Some(&json!({"title":"Updated","regions":[]})),
        ),
        async {
            sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
                .bind(i.owner)
                .fetch_one(&i.app.pool)
                .await
                .unwrap();
        },
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    let session = login(&i.app, "image-owner@example.test").await;
    let reloaded = send_json(&i.app, Method::GET, &url, session.read_headers(), None).await;
    assert_eq!(reloaded.body, saved.body["image"]);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn brief_pair_quota_failure_leaves_no_original_and_can_be_retried() {
    let Some(db) = migrated_test_db_or_skip("brief_pair_quota").await else {
        return;
    };
    let i = Import::new(&db).await;
    sqlx::query("INSERT INTO project_artifact_quotas(project_id,max_count) VALUES ($1,1)")
        .bind(i.project)
        .execute(&i.app.pool)
        .await
        .unwrap();
    i.submit()
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    i.empty().await;
    assert!(!i.path(&i.preview).exists());
    sqlx::query("UPDATE project_artifact_quotas SET max_count=2 WHERE project_id=$1")
        .bind(i.project)
        .execute(&i.app.pool)
        .await
        .unwrap();
    let ok = support::db::with_one_connection(&i.app.pool, i.submit()).await;
    assert_eq!(ok.status, StatusCode::CREATED, "{}", ok.text);
    assert_eq!(ok.body["image"]["available"], true);
    assert_eq!(ok.body["image"]["preview_available"], true);
    assert_eq!(i.submit().await.body["deduplicated"], true);
    assert_eq!(
        i.app
            .state
            .artifact_store()
            .scan_stored_blobs()
            .unwrap()
            .len(),
        2
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn brief_pair_revocation_before_attachment_commit_discards_both_files() {
    let Some(db) = migrated_test_db_or_skip("brief_pair_revoke").await else {
        return;
    };
    let i = Import::new(&db).await;
    let response = support::db::during_write(&i.app.pool, "brief_images", i.submit(), async {
        sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
            .bind(i.owner)
            .fetch_one(&i.app.pool)
            .await
            .unwrap();
    })
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    i.empty().await;
    assert!(!i.path(&i.preview).exists());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn brief_pair_failed_preview_preserves_the_existing_file_without_a_new_original() {
    let Some(db) = migrated_test_db_or_skip("brief_pair_failed_preview").await else {
        return;
    };
    let i = Import::new(&db).await;
    let path = i.path(&i.preview);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let changed = vec![3; i.preview.len()];
    std::fs::write(&path, &changed).unwrap();
    i.submit()
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable");
    i.empty().await;
    assert_eq!(std::fs::read(path).unwrap(), changed);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn brief_pair_waits_for_quota_before_taking_shared_content_locks() {
    let Some(db) = migrated_test_db_or_skip("brief_pair_lock_order").await else {
        return;
    };
    let i = Import::new(&db).await;
    let pool = &i.app.pool;
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('artifact_quota_total',0::bigint))")
        .execute(blocker.as_mut())
        .await
        .unwrap();
    let request = i.submit();
    tokio::pin!(request);
    tokio::select! {
        reply=&mut request => panic!("missing quota check: {}",reply.status),
        ()=support::db::wait_for_lock_wait(pool,"artifact_quota_total",Some(true),"image import") => {}
    }
    for data in [&i.original, &i.preview] {
        let acquired: bool =
            sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended($1,0::bigint))")
                .bind(format!(
                    "artifact_blob:{}",
                    atrium_server::artifacts::content_sha256(data)
                ))
                .fetch_one(blocker.as_mut())
                .await
                .unwrap();
        assert!(acquired, "quota holder could deadlock on shared content");
    }
    blocker.rollback().await.unwrap();
    assert_eq!(request.await.status, StatusCode::CREATED);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn brief_pair_reimport_respects_retention_and_does_not_replace_a_missing_preview_with_other_bytes()
 {
    let Some(db) = migrated_test_db_or_skip("brief_pair_retention").await else {
        return;
    };
    let mut i = Import::new(&db).await;
    let saved = i.submit().await;
    assert_eq!(saved.status, StatusCode::CREATED);
    let path = i.path(&i.preview);
    let preview = std::mem::replace(&mut i.preview, synthetic_png(16, 12, b"different"));
    std::fs::remove_file(&path).unwrap();
    i.submit()
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    assert!(!path.exists());
    assert!(!i.path(&i.preview).exists());
    i.preview = preview;
    sqlx::query("UPDATE artifacts SET retention_until=now() WHERE sha256=$1 RETURNING id")
        .bind(atrium_server::artifacts::content_sha256(&i.preview))
        .fetch_one(&i.app.pool)
        .await
        .unwrap();
    i.submit()
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    assert!(!path.exists());
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(&i.app.pool)
        .await
        .unwrap();
    assert_eq!(count, 2);
    assert_eq!(i.app.state.artifact_store().count_temp_files().unwrap(), 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn brief_pair_exact_reimport_repairs_missing_bytes_without_changing_the_attachment() {
    let Some(db) = migrated_test_db_or_skip("brief_pair_repair").await else {
        return;
    };
    let i = Import::new(&db).await;
    let first = i.submit().await;
    assert_eq!(first.status, StatusCode::CREATED);
    for file in [&i.original, &i.preview] {
        let path = i.path(file);
        std::fs::remove_file(&path).unwrap();
        let repaired = i.submit().await;
        assert_eq!(repaired.status, StatusCode::OK, "{}", repaired.text);
        assert_eq!(repaired.body["image"], first.body["image"]);
        assert_eq!(repaired.body["deduplicated"], true);
        assert_eq!(&std::fs::read(path).unwrap(), file);
    }
    let rows: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM artifacts),(SELECT count(*) FROM brief_images),
          (SELECT count(*) FROM audit_events WHERE action='brief.image_imported')",
    )
    .fetch_one(&i.app.pool)
    .await
    .unwrap();
    assert_eq!(rows, (2, 1, 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn image_pat_requires_both_scopes_and_project_access() {
    let Some(db) = migrated_test_db_or_skip("at_s06_pat").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "image-pat@example.test", "owner").await;
    let project = seed_project(&app.pool, "image-pat", owner).await;
    let other = seed_project(&app.pool, "image-other", owner).await;
    let session = login(&app, "image-pat@example.test").await;
    let brief = create_brief(&app, project, &session, "PAT").await;
    let path = format!("/api/v1/projects/{project}/briefs/{brief}/images");
    let original = synthetic_png(40, 30, b"original");
    let preview = synthetic_png(4, 3, b"preview");
    let parts = [
        file_part("file", Some("original.png"), None, &original),
        file_part("preview", Some("preview.png"), None, &preview),
    ];
    let both = &["task:read", "task:write", "artifact:read", "artifact:write"][..];
    let mut image = String::new();
    for (name, allowed, scopes, read_only, get, post) in [
        ("both", project, both, false, 200, 201),
        (
            "task-only",
            project,
            &["task:read", "task:write"][..],
            false,
            403,
            403,
        ),
        (
            "artifact-only",
            project,
            &["artifact:read", "artifact:write"][..],
            false,
            403,
            403,
        ),
        ("read-only", project, both, true, 200, 403),
        (
            "project-read",
            project,
            &["project:read", "artifact:read"][..],
            true,
            200,
            403,
        ),
        (
            "read",
            project,
            &["task:read", "artifact:read"][..],
            false,
            200,
            403,
        ),
        ("other", other, both, false, 404, 404),
    ] {
        let token = create_pat(&app.pool, owner, &[allowed], scopes, read_only, name).await;
        let (mime, body) = multipart_request_body(&parts);
        let mut headers = bearer_headers(&token);
        headers.insert(header::CONTENT_TYPE, mime.parse().unwrap());
        let response = send(&app, Method::POST, &path, headers, Some(body)).await;
        assert_eq!(response.status.as_u16(), post, "{name} import");
        if post == 201 {
            image = response.body["image"]["id"].as_str().unwrap().to_owned();
        }
        for (suffix, bytes) in [("content", &original), ("preview", &preview)] {
            let url = format!("{path}/{image}/{suffix}");
            let result = send(&app, Method::GET, &url, bearer_headers(&token), None).await;
            assert_eq!(result.status.as_u16(), get, "{name} {suffix}");
            if get == 200 {
                assert_eq!(&result.bytes, bytes);
            }
        }
    }
    let (main, thumb): (Uuid, Uuid) = sqlx::query_as(
        "SELECT artifact_id, preview_artifact_id FROM brief_images WHERE brief_id=$1",
    )
    .bind(Uuid::parse_str(&brief).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let list = format!("/api/v1/projects/{project}/artifacts");
    let mut protected = vec![main, thumb];
    let unrelated = synthetic_png(5, 5, b"other");
    // Generic uploads create separate records on the same content-addressed blobs.
    for data in [&original, &preview, &unrelated] {
        let (mime, body) =
            multipart_request_body(&[file_part("file", Some("generic.png"), None, data)]);
        let mut headers = session.mutation_headers();
        headers.insert(header::CONTENT_TYPE, mime.parse().unwrap());
        let upload = send(&app, Method::POST, &list, headers, Some(body)).await;
        assert_eq!(upload.status, StatusCode::CREATED, "{}", upload.text);
        protected.push(Uuid::parse_str(upload.body["id"].as_str().unwrap()).unwrap());
    }
    let ordinary = protected.pop().unwrap();
    assert_ne!(protected[0], protected[2]);
    assert_ne!(protected[1], protected[3]);
    for (name, scopes, visible) in [
        ("artifact-read", &["artifact:read"][..], false),
        ("combined-read", &["artifact:read", "task:read"][..], true),
        (
            "project-artifact-read",
            &["artifact:read", "project:read"][..],
            true,
        ),
    ] {
        let token = create_pat(&app.pool, owner, &[project], scopes, true, name).await;
        let page = send(&app, Method::GET, &list, bearer_headers(&token), None).await;
        assert_eq!(page.status, StatusCode::OK);
        let mut exposed = Vec::new();
        for id in protected.iter().chain([&ordinary]) {
            let allowed = visible || *id == ordinary;
            let listed = page.text.contains(&id.to_string());
            if listed != allowed {
                exposed.push(format!("{id} list={listed}"));
            }
            for suffix in ["", "/metadata", "/preview", "/preview/descriptor"] {
                let url = format!("/api/v1/artifacts/{id}{suffix}");
                let read = send(&app, Method::GET, &url, bearer_headers(&token), None).await;
                if allowed && suffix.is_empty() {
                    let expected = if *id == ordinary {
                        &unrelated
                    } else if [main, protected[2]].contains(id) {
                        &original
                    } else {
                        &preview
                    };
                    assert_eq!(&read.bytes, expected);
                }
                if !allowed && !matches!(read.status, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND)
                    || allowed && !read.status.is_success()
                {
                    exposed.push(format!("{id}{suffix} {}", read.status));
                }
            }
        }
        assert!(exposed.is_empty(), "{name}: {exposed:?}");
    }
    // Generic previews normally accept Design credentials. These are insufficient
    // for a Brief image even if the caller also holds task:read.
    let token = create_pat(
        &app.pool,
        owner,
        &[project],
        &["design:read", "task:read"],
        true,
        "design",
    )
    .await;
    for id in protected {
        let url = format!("/api/v1/artifacts/{id}/preview");
        let response = send(&app, Method::GET, &url, bearer_headers(&token), None).await;
        assert_eq!(response.status, StatusCode::FORBIDDEN);
    }
    // Sharing storage between projects does not transfer a project's Brief policy.
    let (mime, body) =
        multipart_request_body(&[file_part("file", Some("generic.png"), None, &original)]);
    let mut headers = session.mutation_headers();
    headers.insert(header::CONTENT_TYPE, mime.parse().unwrap());
    let upload = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{other}/artifacts"),
        headers,
        Some(body),
    )
    .await;
    assert_eq!(upload.status, StatusCode::CREATED);
    let token = create_pat(
        &app.pool,
        owner,
        &[other],
        &["artifact:read"],
        true,
        "separate",
    )
    .await;
    let url = format!("/api/v1/artifacts/{}", upload.body["id"].as_str().unwrap());
    let read = send(&app, Method::GET, &url, bearer_headers(&token), None).await;
    assert_eq!(read.status, StatusCode::OK);
    assert_eq!(read.bytes, original);
}

// Synthetic 2x2 red and blue lossless WebP images generated with Pillow.
const WEBP: &str = "UklGRhwAAABXRUJQVlA4TA8AAAAvAUAAAAcQ/Y/+ByKi/wEA";
const BLUE: &str = "UklGRhwAAABXRUJQVlA4TA8AAAAvAUAAAAcQ0f/+ByKi/wEA";

#[tokio::test]
async fn quota_still_rejects_the_65th_distinct_image_but_accepts_reimport() {
    let Some(db) = migrated_test_db_or_skip("at_s06_attachment_limit").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "limit@example.test", "owner").await;
    let project = seed_project(&app.pool, "attachment-limit", owner).await;
    let session = login(&app, "limit@example.test").await;
    let brief = create_brief(&app, project, &session, "Image limit").await;
    for seed in (0..=64).chain([0]) {
        let bytes = synthetic_png(2, 2, &[seed]);
        let parts = [file_part(
            "file",
            Some("test.png"),
            Some("image/png"),
            &bytes,
        )];
        let response = upload_image(&app, project, &brief, &session, &parts).await;
        if seed == 64 {
            response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
            assert!(response.text.contains("too_many"));
        } else {
            assert!(response.status.is_success(), "{}", response.text);
        }
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM brief_images WHERE project_id=$1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(count, 64);
}

#[tokio::test]
async fn identical_originals_have_distinct_stable_journey_bindings() {
    let Some(db) = migrated_test_db_or_skip("at_s06_shared_original").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "shared@example.test", "owner").await;
    let project = seed_project(&app.pool, "shared-original", owner).await;
    let session = login(&app, "shared@example.test").await;
    let brief = create_brief(&app, project, &session, "Shared bytes").await;
    let url = format!("/api/v1/projects/{project}/briefs/{brief}");
    let bytes = synthetic_png(44, 32, b"same");
    let mut ws = json!({
        "journey_images":["a.png","b.png","c.png"], "journey_previews":[WEBP,WEBP,BLUE],
        "journey_original_ids":{}
    });
    let mut ids = Vec::new();
    for (i, name) in ["a.png", "b.png"].into_iter().enumerate() {
        let parts = [file_part("file", Some(name), Some("image/png"), &bytes)];
        let upload = upload_image(&app, project, &brief, &session, &parts).await;
        assert_eq!(upload.body["deduplicated"], i == 1);
        ids.push(upload.body["image"]["id"].as_str().unwrap().to_owned());
        ws["journey_original_ids"][i.to_string()] = json!(ids[i]);
        let saved = send_json(
            &app,
            Method::PATCH,
            &url,
            mutation_json(&session, &[]),
            Some(&json!({"expected_revision":i+1,"workspace":ws})),
        )
        .await;
        assert_eq!(saved.status, StatusCode::OK, "{name}: {}", saved.text);
        ws = saved.body["workspace"].clone();
    }
    assert_eq!(ids[0], ids[1]);
    let linked = ws.clone();
    let a = &linked["journey_original_bindings"]["0"];
    let b = &linked["journey_original_bindings"]["1"];
    assert!(a.is_string() && b.is_string() && a != b);
    ws["journey_images"] = json!(["b.png", "c.png", "a.png"]);
    ws["journey_previews"] = json!([WEBP, BLUE, WEBP]);
    let stale = send_json(
        &app,
        Method::PATCH,
        &url,
        mutation_json(&session, &[]),
        Some(&json!({"expected_revision":3,"workspace":ws})),
    )
    .await;
    stale.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    ws["journey_original_ids"] = json!({"0":ids[1],"2":ids[0]});
    ws["journey_original_bindings"] = json!({"0":a,"2":"forged"});
    for revision in 3..=5 {
        match revision {
            4 => ws["journey_images"][2] = json!("renamed.png"),
            5 => ws["journey_previews"][2] = json!(BLUE),
            _ => {}
        }
        let saved = send_json(
            &app,
            Method::PATCH,
            &url,
            mutation_json(&session, &[]),
            Some(&json!({"expected_revision":revision,"workspace":ws})),
        )
        .await;
        assert_eq!(
            saved.status,
            StatusCode::OK,
            "revision {revision}: {}",
            saved.text
        );
        ws = saved.body["workspace"].clone();
        assert_eq!(ws["journey_original_bindings"], json!({"0":b,"2":a}));
        assert_eq!(ws["journey_original_ids"], json!({"0":ids[1],"2":ids[0]}));
    }
    let restored = send_json(
        &app,
        Method::POST,
        &format!("{url}/revisions/3/restore"),
        mutation_json(&session, &[]),
        Some(&json!({"expected_revision":6})),
    )
    .await;
    assert_eq!(restored.body["workspace"], linked);
    // The quota counts attachments, not named references to one attachment.
    let names: Vec<_> = (0..65).map(|i| format!("source-{i}.png")).collect();
    let links: serde_json::Map<_, _> = (0..65).map(|i| (i.to_string(), json!(ids[0]))).collect();
    let many = send_json(
        &app,
        Method::PATCH,
        &url,
        mutation_json(&session, &[]),
        Some(&json!({"expected_revision":7,"workspace":{
            "journey_images": names, "journey_previews": vec![WEBP;65],
            "journey_original_ids":links
        }})),
    )
    .await;
    assert_eq!(many.status, StatusCode::OK, "{}", many.text);
    let bindings = many.body["workspace"]["journey_original_bindings"]
        .as_object()
        .unwrap();
    assert_eq!(
        bindings
            .values()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        65
    );
    let keys: Vec<String> =
        sqlx::query_scalar("SELECT storage_key FROM artifacts WHERE project_id=$1")
            .bind(project)
            .fetch_all(&app.pool)
            .await
            .unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(
        app.state
            .artifact_store()
            .scan_stored_blobs()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(app.state.artifact_store().count_temp_files().unwrap(), 0);
    let blob = app.state.artifact_store().open_blob_path(&keys[0]).unwrap();
    assert_eq!(std::fs::read(blob).unwrap(), bytes);
    let downloaded = send(
        &app,
        Method::GET,
        &format!("{url}/images/{}/content", ids[0]),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(downloaded.bytes, bytes);
}

#[tokio::test]
async fn journey_preview_note_history_and_restore_preserve_identity() {
    let Some(db) = migrated_test_db_or_skip("at_s06_history").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "journey@example.test", "owner").await;
    let project = seed_project(&app.pool, "journey", owner).await;
    let session = login(&app, "journey@example.test").await;
    let base = format!("/api/v1/projects/{project}/briefs");
    let workspace = json!({
        "schema_version":2, "mode":"existing_project", "journey_images":["a.png","b.png","c.png"],
        "journey_previews":[WEBP,BLUE,WEBP], "spec_nodes":[
            {"id":"a","kind":"screen","title":"A","frames":[{"image":0,"label":"A"}]},
            {"id":"b","kind":"screen","title":"B","frames":[{"image":1,"label":"B"}]}
        ], "spec_edges":[{"id":"go","from":"a","to":"b","kind":"navigation","spot":[10,20,30,40]}]
    });
    let created = send_json(
        &app,
        Method::POST,
        &base,
        mutation_json(&session, &[]),
        Some(&json!({"title":"History","workspace":workspace})),
    )
    .await;
    assert_eq!(created.body["workspace"], workspace);
    let id = created.body["id"].as_str().unwrap();
    let url = format!("{base}/{id}");
    let png = synthetic_png(20, 20, b"journey");
    let parts = [file_part(
        "file",
        Some("original.png"),
        Some("image/png"),
        &png,
    )];
    let upload = upload_image(&app, project, id, &session, &parts).await;
    let image = upload.body["image"]["id"].as_str().unwrap();
    let mut linked = workspace.clone();
    linked["journey_original_ids"] = json!({"0":image});
    linked["journey_original_sha256"] = json!({"0":"forged"});
    let save = send_json(
        &app,
        Method::PATCH,
        &url,
        mutation_json(&session, &[]),
        Some(&json!({"expected_revision":1,"workspace":linked})),
    )
    .await;
    assert_eq!(save.status, StatusCode::OK, "{}", save.text);
    let note = send_json(
        &app,
        Method::PATCH,
        &url,
        mutation_json(&session, &[]),
        Some(&json!({"expected_revision":2,"description":"Only a note"})),
    )
    .await;
    assert_eq!(
        note.body["workspace"]["journey_previews"],
        json!([WEBP, BLUE, WEBP])
    );
    let stored: Vec<String> = sqlx::query_scalar(
        "SELECT workspace::text FROM brief_revisions WHERE brief_id=$1 UNION ALL SELECT workspace::text FROM brief_documents WHERE id=$1")
        .bind(Uuid::parse_str(id).unwrap()).fetch_all(&app.pool).await.unwrap();
    assert_eq!(stored.len(), 4);
    assert!(
        stored
            .iter()
            .all(|w| !w.contains(WEBP) && !w.contains(BLUE))
    );
    assert_eq!(
        save.body["workspace"]["journey_original_sha256"]["0"],
        upload.body["image"]["sha256"]
    );
    let mut reordered = linked.clone();
    reordered["journey_images"] = json!(["b.png", "a.png", "c.png"]);
    reordered["journey_previews"] = json!([BLUE, WEBP, WEBP]);
    reordered["spec_nodes"][0]["frames"][0]["image"] = json!(1);
    reordered["spec_nodes"][1]["frames"][0]["image"] = json!(0);
    let stale = send_json(
        &app,
        Method::PATCH,
        &url,
        mutation_json(&session, &[]),
        Some(&json!({"expected_revision":3,"workspace":reordered})),
    )
    .await;
    stale.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    reordered["journey_original_ids"] = json!({"1":image});
    let moved = send_json(
        &app,
        Method::PATCH,
        &url,
        mutation_json(&session, &[]),
        Some(&json!({"expected_revision":3,"workspace":reordered})),
    )
    .await;
    assert_eq!(moved.body["workspace"]["journey_original_ids"]["1"], image);
    assert_eq!(
        moved.body["workspace"]["journey_previews"],
        json!([BLUE, WEBP, WEBP])
    );
    let history = send(
        &app,
        Method::GET,
        &format!("{url}/revisions"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        history.body["items"][1]["content"]["workspace"],
        save.body["workspace"]
    );
    let restored = send_json(
        &app,
        Method::POST,
        &format!("{url}/revisions/2/restore"),
        mutation_json(&session, &[]),
        Some(&json!({"expected_revision":4})),
    )
    .await;
    assert_eq!(restored.body["workspace"], save.body["workspace"]);
    let mut regenerated = restored.body["workspace"].clone();
    regenerated["journey_images"][0] = json!("renamed.png");
    regenerated["journey_previews"][0] = json!(BLUE);
    let changed = send_json(
        &app,
        Method::PATCH,
        &url,
        mutation_json(&session, &[]),
        Some(&json!({"expected_revision":5,"workspace":regenerated})),
    )
    .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    assert_eq!(
        changed.body["workspace"]["journey_original_ids"]["0"],
        image
    );
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM brief_journey_previews WHERE brief_id=$1")
            .bind(Uuid::parse_str(id).unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(count, 2);
}

#[tokio::test]
async fn upgrade_and_restore_legacy_previews_without_trusting_snapshot_links() {
    let Some(db) = migrated_test_db_or_skip("at_s06_legacy").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "legacy@example.test", "owner").await;
    let project = seed_project(&app.pool, "legacy", owner).await;
    let session = login(&app, "legacy@example.test").await;
    let brief = Uuid::now_v7();
    let ws = json!({"journey_images":["a.png"], "journey_previews":[WEBP]});
    let mut broken = ws.clone();
    broken["journey_original_ids"] = json!({"0":Uuid::now_v7().to_string()});
    sqlx::query("INSERT INTO brief_documents(id,project_id,title,revision,workspace) VALUES($1,$2,'Old',3,$3)")
        .bind(brief).bind(project).bind(&ws).execute(&app.pool).await.unwrap();
    for (revision, content) in [(1_i64, &ws), (2, &broken), (3, &ws)] {
        sqlx::query(
            "INSERT INTO brief_revisions(id,brief_id,project_id,revision,status,title,workspace)
                     VALUES($1,$2,$3,$4,'draft','Old',$5)",
        )
        .bind(Uuid::now_v7())
        .bind(brief)
        .bind(project)
        .bind(revision)
        .bind(content)
        .execute(&app.pool)
        .await
        .unwrap();
    }
    sqlx::raw_sql(include_str!("../migrations/0077_brief_images.sql"))
        .execute(&app.pool)
        .await
        .unwrap();
    let head: String =
        sqlx::query_scalar("SELECT workspace::text FROM brief_documents WHERE id=$1")
            .bind(brief)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert!(!head.contains(WEBP));
    let url = format!("/api/v1/projects/{project}/briefs/{brief}/revisions");
    let history = send(&app, Method::GET, &url, session.read_headers(), None).await;
    assert_eq!(history.body["items"][2]["content"]["workspace"], ws);
    let restore = |revision| format!("{url}/{revision}/restore");
    let invalid = send_json(
        &app,
        Method::POST,
        &restore(2),
        mutation_json(&session, &[]),
        Some(&json!({"expected_revision":3})),
    )
    .await;
    invalid.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let valid = send_json(
        &app,
        Method::POST,
        &restore(1),
        mutation_json(&session, &[]),
        Some(&json!({"expected_revision":3})),
    )
    .await;
    assert_eq!(valid.body["workspace"], ws);
    let revisions: Vec<String> = sqlx::query_scalar(
        "SELECT workspace::text FROM brief_revisions WHERE brief_id=$1 ORDER BY revision",
    )
    .bind(brief)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert!(revisions[0].contains(WEBP));
    assert!(!revisions[3].contains(WEBP));
}

#[tokio::test]
async fn original_references_reject_wrong_brief_project_or_index() {
    let Some(db) = migrated_test_db_or_skip("at_s06_refs").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "refs@example.test", "owner").await;
    let project = seed_project(&app.pool, "refs", owner).await;
    let other = seed_project(&app.pool, "other-refs", owner).await;
    let session = login(&app, "refs@example.test").await;
    let brief = create_brief(&app, project, &session, "Destination").await;
    let base = format!("/api/v1/projects/{project}/briefs");
    for p in [project, other] {
        let source = create_brief(&app, p, &session, "Source").await;
        let png = synthetic_png(10, 10, b"ref");
        let parts = [file_part(
            "file",
            Some("original.png"),
            Some("image/png"),
            &png,
        )];
        let upload = upload_image(&app, p, &source, &session, &parts).await;
        let image = upload.body["image"]["id"].as_str().unwrap();
        let own = upload_image(&app, project, &brief, &session, &parts).await;
        let own_id = own.body["image"]["id"].as_str().unwrap();
        for ids in [
            json!({"0":image}),
            json!({"1":own_id}),
            json!({"00":own_id}),
            json!({"0":Uuid::now_v7().to_string()}),
            json!([]),
        ] {
            let ws = json!({"journey_images":["a.png"],"journey_previews":[WEBP],"journey_original_ids":ids});
            let response = send_json(
                &app,
                Method::PATCH,
                &format!("{base}/{brief}"),
                mutation_json(&session, &[]),
                Some(&json!({"workspace":ws,"expected_revision":1})),
            )
            .await;
            response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
            let create = send_json(
                &app,
                Method::POST,
                &base,
                mutation_json(&session, &[]),
                Some(&json!({"title":"Bad","workspace":ws})),
            )
            .await;
            create.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        }
    }
}

#[tokio::test]
async fn identical_small_png_preview_survives_original_loss_on_another_client() {
    let Some(db) = migrated_test_db_or_skip("s06_identical_preview").await else {
        return;
    };
    let app = TestApp::new(&db, 16 * 1024 * 1024);
    let owner = seed_account(&app.pool, "preview-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "identical-preview", owner).await;
    let reader = seed_account(&app.pool, "preview-reader@example.test", "member").await;
    add_membership(&app.pool, project, reader, "viewer", owner).await;
    let first = login(&app, "preview-owner@example.test").await;
    let second = login(&app, "preview-reader@example.test").await;
    let brief = create_brief(&app, project, &first, "Small screenshots").await;
    let base = format!("/api/v1/projects/{project}/briefs/{brief}/images");
    for (width, height) in [(120, 80), (1, 1), (512, 512)] {
        let png = if width == 1 {
            // Same encoder and settings as the server, including transparency.
            let mut canonical = Vec::new();
            let mut encoder = png::Encoder::new(&mut canonical, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_compression(png::Compression::Fast);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[3, 5, 7, 127]).unwrap();
            writer.finish().unwrap();
            canonical
        } else {
            synthetic_png(width, height, b"canvas")
        };
        let parts = [
            text_part("regions", &regions_json()),
            file_part("file", Some("shot.png"), Some("image/png"), &png),
            file_part("preview", Some("preview.png"), Some("image/png"), &png),
        ];
        let imported = upload_image(&app, project, &brief, &first, &parts).await;
        assert_eq!(imported.status, StatusCode::CREATED, "{}", imported.text);
        let image = &imported.body["image"];
        assert_eq!(image["preview_available"], true);
        let id = Uuid::parse_str(image["id"].as_str().unwrap()).unwrap();
        let again = upload_image(&app, project, &brief, &first, &parts).await;
        assert_eq!(again.status, StatusCode::OK);
        assert_eq!(again.body["deduplicated"], true);
        assert_eq!(again.body["image"], *image);
        let (original, preview): (String, String) = sqlx::query_as(
            "SELECT o.storage_key, p.storage_key FROM brief_images b
             JOIN artifacts o ON o.id=b.artifact_id JOIN artifacts p ON p.id=b.preview_artifact_id
             WHERE b.id=$1 AND b.project_id=$2",
        )
        .bind(id)
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert_ne!(original, preview);
        let path = app
            .state
            .artifact_store()
            .open_blob_path(&original)
            .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), png);
        std::fs::remove_file(path).expect("simulate loss inside the isolated test store");
        let detail = send(
            &app,
            Method::GET,
            &format!("{base}/{id}"),
            second.read_headers(),
            None,
        )
        .await;
        assert_eq!(detail.status, StatusCode::OK);
        assert_eq!(detail.body["available"], false);
        assert_eq!(detail.body["preview_available"], true);
        assert_eq!(detail.body["regions"], image["regions"]);
        let fallback = send(
            &app,
            Method::GET,
            &format!("{base}/{id}/preview"),
            second.read_headers(),
            None,
        )
        .await;
        assert_eq!(fallback.status, StatusCode::OK);
        assert_eq!(fallback.header("content-type"), Some("image/png"));
        assert_ne!(fallback.bytes, png);
        let decode = |bytes: &[u8]| {
            let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
                .read_info()
                .unwrap();
            let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
            let frame = reader.next_frame(&mut pixels).unwrap();
            assert_eq!((frame.width, frame.height), (width, height));
            reader.finish().unwrap();
            (frame.color_type, pixels)
        };
        assert_eq!(decode(&fallback.bytes), decode(&png));
    }
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM brief_images WHERE project_id=$1),
                (SELECT count(*) FROM artifacts WHERE project_id=$1),
                (SELECT count(*) FROM brief_image_regions WHERE project_id=$1)",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(counts, (3, 6, 6));
}

#[tokio::test]
async fn reimport_can_repair_a_missing_png_preview_without_replacing_annotations() {
    let Some(db) = migrated_test_db_or_skip("s06_preview_repair").await else {
        return;
    };
    let app = TestApp::new(&db, 16 * 1024 * 1024);
    let owner = seed_account(&app.pool, "repair@example.test", "owner").await;
    let project = seed_project(&app.pool, "preview-repair", owner).await;
    let session = login(&app, "repair@example.test").await;
    let brief = create_brief(&app, project, &session, "Recovery").await;
    let png = synthetic_png(24, 16, b"repair");
    let upload = || file_part("file", Some("shot.png"), Some("image/png"), &png);
    let imported = upload_image(
        &app,
        project,
        &brief,
        &session,
        &[
            upload(),
            text_part("regions", &regions_json()),
            text_part("title", "Keep"),
        ],
    )
    .await;
    assert_eq!(imported.status, StatusCode::CREATED);
    let image = &imported.body["image"];
    assert_eq!(image["preview_available"], false);
    let parts = [
        upload(),
        file_part("preview", Some("shot.png"), Some("image/png"), &png),
        text_part("title", "Overwrite"),
        text_part("regions", "[]"),
    ];
    let (a, b) = tokio::join!(
        upload_image(&app, project, &brief, &session, &parts),
        upload_image(&app, project, &brief, &session, &parts),
    );
    for result in [a, b] {
        assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        assert_eq!(result.body["deduplicated"], true);
        let updated = &result.body["image"];
        assert_eq!(updated["preview_available"], true);
        assert_eq!(updated["id"], image["id"]);
        assert_eq!(updated["title"], "Keep");
        assert_eq!(updated["regions"], image["regions"]);
        assert_eq!(updated["revision"], 2);
    }
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM artifacts WHERE project_id=$1),
                (SELECT count(*) FROM events WHERE project_id=$1 AND type='brief.image_updated'),
                (SELECT count(*) FROM audit_events WHERE action='brief.image_updated')",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(counts, (2, 1, 1));
    assert_eq!(app.state.artifact_store().count_temp_files().unwrap(), 0);
}

#[tokio::test]
async fn identical_broken_or_oversized_png_preview_cannot_create_an_attachment() {
    let Some(db) = migrated_test_db_or_skip("s06_preview_invalid").await else {
        return;
    };
    let app = TestApp::new(&db, 16 * 1024 * 1024);
    let owner = seed_account(&app.pool, "invalid@example.test", "owner").await;
    let project = seed_project(&app.pool, "preview-invalid", owner).await;
    let session = login(&app, "invalid@example.test").await;
    let brief = create_brief(&app, project, &session, "Validation").await;
    let mut broken = synthetic_png(12, 8, b"broken");
    broken.truncate(51);
    let mut oversize = broken[..8].to_vec();
    let mut ihdr = broken[16..29].to_vec();
    ihdr[..4].copy_from_slice(&4096u32.to_be_bytes());
    ihdr[4..8].copy_from_slice(&4096u32.to_be_bytes());
    push_png_chunk(&mut oversize, *b"IHDR", &ihdr);
    for input in [broken, oversize] {
        let response = upload_image(
            &app,
            project,
            &brief,
            &session,
            &[
                file_part("file", Some("shot.png"), Some("image/png"), &input),
                file_part("preview", Some("preview.png"), Some("image/png"), &input),
            ],
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            response.text
        );
    }
    assert_eq!(
        app.state
            .artifact_store()
            .scan_stored_blobs()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(app.state.artifact_store().count_temp_files().unwrap(), 0);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM brief_images WHERE project_id=$1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn full_resolution_journey_upload_exceeds_axum_default_and_needs_no_preview_part() {
    let Some(db) = migrated_test_db_or_skip("at_s06_large_original").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "ats06-large@example.test", "owner").await;
    let project = seed_project(&app.pool, "at-s06-large", owner).await;
    let session = login(&app, "ats06-large@example.test").await;
    let brief = create_brief(&app, project, &session, "Large original").await;
    let png = synthetic_png(1200, 800, b"synthetic");
    assert!(png.len() > 2 * 1024 * 1024);
    let parts = [file_part(
        "file",
        Some("original.png"),
        Some("image/png"),
        &png,
    )];
    let result = upload_image(&app, project, &brief, &session, &parts).await;
    assert_eq!(result.status, StatusCode::CREATED, "{}", result.text);
    assert_eq!(result.body["image"]["width"], 1200);
    assert_eq!(result.body["image"]["height"], 800);
    let url = result.body["image"]["content_url"].as_str().unwrap();
    let content = send(&app, Method::GET, url, session.read_headers(), None).await;
    assert_eq!(content.status, StatusCode::OK);
    assert!(content.bytes == png);
}

#[tokio::test]
async fn second_client_sees_original_dimensions_and_regions_without_duplication_or_isolation_leaks()
{
    let Some(db) = migrated_test_db_or_skip("at_s06_brief_images_flow").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "ats06-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "at-s06", owner).await;
    let member_a = seed_account(&app.pool, "ats06-a@example.test", "member").await;
    let member_b = seed_account(&app.pool, "ats06-b@example.test", "member").await;
    let viewer = seed_account(&app.pool, "ats06-viewer@example.test", "member").await;
    add_membership(&app.pool, project, member_a, "member", owner).await;
    add_membership(&app.pool, project, member_b, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;

    let other_project = seed_project(&app.pool, "at-s06-other", owner).await;
    let other_member = seed_account(&app.pool, "ats06-other@example.test", "member").await;
    add_membership(&app.pool, other_project, other_member, "member", owner).await;

    let session_a = login(&app, "ats06-a@example.test").await;
    let session_b = login(&app, "ats06-b@example.test").await;
    let viewer_session = login(&app, "ats06-viewer@example.test").await;
    let owner_session = login(&app, "ats06-owner@example.test").await;
    let other_session = login(&app, "ats06-other@example.test").await;

    let brief_id = create_brief(&app, project, &session_a, "Reference brief").await;
    let other_brief_id = create_brief(&app, other_project, &owner_session, "Other brief").await;

    // Synthetic 120x80 original plus a 32x24 preview generated in code.
    let original = synthetic_png(120, 80, b"ats06-synthetic-original-payload");
    let preview = synthetic_png(32, 24, b"ats06-synthetic-preview-payload");
    // Exercise both optional metadata and a separate preview in addition to the original.
    let parts = [
        text_part("title", "Checkout reference"),
        text_part("regions", &regions_json()),
        file_part("file", Some("reference.png"), Some("image/png"), &original),
        file_part(
            "preview",
            Some("reference-preview.png"),
            Some("image/png"),
            &preview,
        ),
    ];
    let imported = upload_image(&app, project, &brief_id, &session_a, &parts).await;
    assert_eq!(imported.status, StatusCode::CREATED, "{}", imported.text);
    assert_eq!(imported.body["deduplicated"], false);
    let image = &imported.body["image"];
    let image_id = image["id"].as_str().expect("image id").to_owned();
    let artifact_id = image["artifact_id"]
        .as_str()
        .expect("artifact id")
        .to_owned();
    assert_eq!(image["width"], 120);
    assert_eq!(image["height"], 80);
    assert_eq!(image["mime"], "image/png");
    assert_eq!(image["title"], "Checkout reference");
    assert_eq!(image["available"], true);
    assert_eq!(image["preview_available"], true);
    assert!(image["content_url"].as_str().unwrap().ends_with("/content"));
    assert!(image["preview_url"].as_str().unwrap().ends_with("/preview"));
    assert!(!imported.text.contains("storage_key"));
    assert!(!imported.text.contains("data:image"));
    assert!(!imported.text.contains("base64"));
    let regions = image["regions"].as_array().expect("regions");
    assert_eq!(regions.len(), 2);
    assert_eq!(regions[0]["label"], "Primary card");
    assert_eq!(regions[0]["active"], true);
    assert_eq!(regions[0]["html_selector"], "main > .card");
    assert_eq!(regions[0]["pixel_x"], 12);
    assert_eq!(regions[0]["pixel_y"], 16);
    assert_eq!(regions[0]["pixel_width"], 36);
    assert_eq!(regions[0]["pixel_height"], 32);
    assert_eq!(regions[1]["active"], false);
    assert_eq!(regions[1]["pixel_x"], 60);
    assert_eq!(regions[1]["pixel_y"], 40);

    let artifact_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artifacts WHERE project_id = $1 AND kind = 'brief_image'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("artifact count");
    assert_eq!(artifact_count, 1);
    let preview_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artifacts WHERE project_id = $1 AND kind = 'brief_image_preview'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("preview artifact count");
    assert_eq!(preview_count, 1);

    // A second authorized client lists metadata only and fetches only the selected image.
    let list = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/images"),
        session_b.read_headers(),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    let items = list.body["items"].as_array().expect("items");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], image_id);
    assert_eq!(items[0]["width"], 120);
    assert_eq!(items[0]["height"], 80);
    assert_eq!(items[0]["regions"].as_array().unwrap().len(), 2);
    assert!(!list.text.contains("data:image"));
    assert!(!list.text.contains("storage_key"));

    let detail = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/images/{image_id}"),
        session_b.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["width"], 120);
    assert_eq!(detail.body["height"], 80);
    assert_eq!(detail.body["regions"][0]["pixel_x"], 12);
    assert_eq!(detail.body["regions"][0]["pixel_width"], 36);
    assert_eq!(detail.body["regions"][1]["pixel_x"], 60);

    let content = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/images/{image_id}/content"),
        session_b.read_headers(),
        None,
    )
    .await;
    assert_eq!(content.status, StatusCode::OK, "{}", content.text);
    assert_eq!(content.bytes, original);
    assert_eq!(content.header("content-type"), Some("image/png"));
    assert_eq!(content.header("x-content-type-options"), Some("nosniff"));
    assert!(
        content
            .header("content-disposition")
            .is_some_and(|value| value.starts_with("inline;"))
    );
    assert!(
        content
            .header("cache-control")
            .is_some_and(|value| value.contains("no-store"))
    );
    assert_eq!(
        content.header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    assert_eq!(
        content.header("content-security-policy"),
        Some("default-src 'none'; sandbox")
    );
    let expected_etag = format!("\"{}\"", image["sha256"].as_str().unwrap());
    assert_eq!(content.header("etag"), Some(expected_etag.as_str()));

    // Repeated import of the same bytes is deduplicated (attachment, artifact and regions).
    let duplicate = upload_image(&app, project, &brief_id, &session_b, &parts).await;
    assert_eq!(duplicate.status, StatusCode::OK, "{}", duplicate.text);
    assert_eq!(duplicate.body["deduplicated"], true);
    assert_eq!(duplicate.body["image"]["id"], image_id);
    assert_eq!(duplicate.body["image"]["artifact_id"], artifact_id);
    let image_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM brief_images WHERE brief_id = $1")
            .bind(Uuid::parse_str(&brief_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(image_rows, 1);
    let artifact_count_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artifacts WHERE project_id = $1 AND kind = 'brief_image'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(artifact_count_after, 1);
    let region_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM brief_image_regions WHERE image_id = $1")
            .bind(Uuid::parse_str(&image_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(region_rows, 2);

    // Saving a brief note opens a metadata-only revision and never copies image bytes.
    let saved_note = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}"),
        mutation_json(&session_a, &[("if-match", "W/\"1\"")]),
        Some(&json!({
            "title": "Reference brief v2", "description": "Note without image copy",
            "workspace": {
                "journey_images":["checkout.png"], "journey_previews":[WEBP],
                "schema_version": 2, "journey_original_ids": {"0": image_id},
                "spec_edges": [{"id":"a", "spot":[10,20,30,40]}]
            }
        })),
    )
    .await;
    assert_eq!(saved_note.status, StatusCode::OK, "{}", saved_note.text);
    assert_eq!(saved_note.body["revision"], 2);
    let reopened = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}"),
        session_b.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        reopened.body["workspace"]["journey_original_ids"]["0"],
        image_id
    );
    assert_eq!(
        reopened.body["workspace"]["spec_edges"][0]["spot"],
        json!([10, 20, 30, 40])
    );
    let artifact_total_after_note: i64 =
        sqlx::query_scalar("SELECT count(*) FROM artifacts WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(artifact_total_after_note, 2);
    let revision_text: Vec<String> = sqlx::query_scalar(
        "SELECT title || ' ' || description || ' ' || graph::text || ' ' || sketches::text || workspace::text \
         FROM brief_revisions WHERE brief_id = $1 ORDER BY revision",
    )
    .bind(Uuid::parse_str(&brief_id).unwrap())
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(revision_text.len(), 2);
    assert!(revision_text[1].contains(&image_id));
    for snapshot in &revision_text {
        assert!(!snapshot.contains(WEBP));
        assert!(!snapshot.contains("data:image"));
        assert!(!snapshot.contains("base64"));
        assert!(!snapshot.contains("ats06-synthetic-original-payload"));
    }
    let content_after_note = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/images/{image_id}/content"),
        session_b.read_headers(),
        None,
    )
    .await;
    assert_eq!(content_after_note.bytes, original);

    // Saving region notes/title updates metadata only (same artifact rows and bytes).
    let note_patch = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/images/{image_id}"),
        mutation_json(&session_b, &[("if-match", "W/\"1\"")]),
        Some(&json!({
            "title": "Checkout reference (annotated)",
            "regions": [{
                "label": "Primary card",
                "note": "Saved note does not copy binary data",
                "active": true,
                "html_selector": "main > .card",
                "x": 0.1,
                "y": 0.2,
                "width": 0.3,
                "height": 0.4
            }]
        })),
    )
    .await;
    assert_eq!(note_patch.status, StatusCode::OK, "{}", note_patch.text);
    assert_eq!(note_patch.body["revision"], 2);
    assert_eq!(note_patch.body["title"], "Checkout reference (annotated)");
    assert_eq!(note_patch.body["regions"].as_array().unwrap().len(), 1);
    assert_eq!(
        note_patch.body["regions"][0]["note"],
        "Saved note does not copy binary data"
    );
    assert_eq!(note_patch.body["regions"][0]["pixel_width"], 36);
    let artifact_total_after_patch: i64 =
        sqlx::query_scalar("SELECT count(*) FROM artifacts WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(artifact_total_after_patch, 2);
    let images_path = format!("/api/v1/projects/{project}/briefs/{brief_id}/images/{image_id}");
    let content_after_patch = send(
        &app,
        Method::GET,
        &format!("{images_path}/content"),
        session_b.read_headers(),
        None,
    )
    .await;
    assert_eq!(content_after_patch.bytes, original);

    // Metadata listing only probes file metadata (deferring full blob reads until an image is
    // selected); corrupt content of the same size is detected by the detail/content paths.
    let storage_key: String = sqlx::query_scalar("SELECT storage_key FROM artifacts WHERE id = $1")
        .bind(Uuid::parse_str(&artifact_id).unwrap())
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let blob_path = app
        .state
        .artifact_store()
        .open_blob_path(&storage_key)
        .expect("original blob path");
    let mut corrupted = original.clone();
    let last_index = corrupted.len() - 1;
    corrupted[last_index] ^= 0xff;
    std::fs::write(&blob_path, &corrupted).expect("corrupt blob with same size");
    let cheap_list = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/images"),
        session_b.read_headers(),
        None,
    )
    .await;
    assert_eq!(cheap_list.status, StatusCode::OK, "{}", cheap_list.text);
    assert_eq!(cheap_list.body["items"][0]["width"], 120);
    assert_eq!(
        cheap_list.body["items"][0]["regions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let corrupt_detail = send(
        &app,
        Method::GET,
        &images_path,
        session_b.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        corrupt_detail.status,
        StatusCode::OK,
        "{}",
        corrupt_detail.text
    );
    assert_eq!(corrupt_detail.body["available"], false);
    assert_eq!(
        corrupt_detail.body["unavailable_reason"],
        "artifact_corrupt"
    );
    assert_eq!(corrupt_detail.body["preview_available"], true);
    let corrupt_content = send(
        &app,
        Method::GET,
        &format!("{images_path}/content"),
        session_b.read_headers(),
        None,
    )
    .await;
    corrupt_content.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(
        corrupt_content.body["error"]["details"]["reason"],
        "artifact_corrupt"
    );
    std::fs::write(&blob_path, &original).expect("restore original blob");

    // Optimistic conflict returns 409 with current image revision.
    let stale_patch = send_json(
        &app,
        Method::PATCH,
        &images_path,
        mutation_json(&session_b, &[("if-match", "W/\"1\"")]),
        Some(&json!({"title": "Stale"})),
    )
    .await;
    stale_patch.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale_patch.body["error"]["details"]["revision"], 2);

    // Viewer can read but cannot mutate images.
    let viewer_read = send(
        &app,
        Method::GET,
        &images_path,
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(viewer_read.status, StatusCode::OK);
    let viewer_upload = upload_image(&app, project, &brief_id, &viewer_session, &parts).await;
    viewer_upload.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let viewer_patch = send_json(
        &app,
        Method::PATCH,
        &images_path,
        mutation_json(&viewer_session, &[]),
        Some(&json!({"title": "Nope"})),
    )
    .await;
    viewer_patch.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Project isolation: foreign project credentials cannot list/read/import these images.
    let foreign_list = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/images"),
        other_session.read_headers(),
        None,
    )
    .await;
    foreign_list.assert_error(StatusCode::NOT_FOUND, "not_found");
    let foreign_content = send(
        &app,
        Method::GET,
        &format!("{images_path}/content"),
        other_session.read_headers(),
        None,
    )
    .await;
    foreign_content.assert_error(StatusCode::NOT_FOUND, "not_found");
    let foreign_upload = upload_image(&app, project, &brief_id, &other_session, &parts).await;
    foreign_upload.assert_error(StatusCode::NOT_FOUND, "not_found");
    let mismatched_brief = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs/{other_brief_id}/images/{image_id}"),
        session_b.read_headers(),
        None,
    )
    .await;
    mismatched_brief.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Unavailable original: metadata keeps dimensions/regions, preview remains available.
    let deleted = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/artifacts/{artifact_id}"),
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    let degraded = send(
        &app,
        Method::GET,
        &images_path,
        session_b.read_headers(),
        None,
    )
    .await;
    assert_eq!(degraded.status, StatusCode::OK, "{}", degraded.text);
    assert_eq!(degraded.body["available"], false);
    assert_eq!(degraded.body["unavailable_reason"], "artifact_deleted");
    assert_eq!(degraded.body["width"], 120);
    assert_eq!(degraded.body["height"], 80);
    assert_eq!(degraded.body["preview_available"], true);
    assert!(degraded.body["preview_url"].is_string());
    assert_eq!(degraded.body["regions"].as_array().unwrap().len(), 1);
    assert_eq!(degraded.body["regions"][0]["pixel_width"], 36);
    let unavailable_content = send(
        &app,
        Method::GET,
        &format!("{images_path}/content"),
        session_b.read_headers(),
        None,
    )
    .await;
    unavailable_content.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(
        unavailable_content.body["error"]["details"]["reason"],
        "artifact_deleted"
    );
    let preserved_preview = send(
        &app,
        Method::GET,
        &format!("{images_path}/preview"),
        session_b.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        preserved_preview.status,
        StatusCode::OK,
        "{}",
        preserved_preview.text
    );
    assert_eq!(preserved_preview.bytes, preview);
    assert_eq!(preserved_preview.header("content-type"), Some("image/png"));
}

async fn overlap_session_touch(
    i: &Import,
    parts: &[p2_07_support::MultipartPart],
) -> (p2_07_support::TestResponse, p2_07_support::TestResponse) {
    let app = &i.app;
    let mut first = start_in_flight_upload(app, i.project, &i.brief, &i.session, parts).await;
    first.wait_started().await;
    // Hold the second request's actual last_seen_at update across the first
    // publication's final credential check, without changing any grants.
    sqlx::raw_sql(
        "CREATE FUNCTION pause_touch() RETURNS trigger LANGUAGE plpgsql SET lock_timeout='15s' AS $$
         BEGIN PERFORM pg_advisory_xact_lock(6017); RETURN NEW; END $$;
         CREATE TRIGGER pause_touch AFTER UPDATE OF last_seen_at ON sessions
         FOR EACH ROW EXECUTE FUNCTION pause_touch()",
    )
    .execute(&app.pool)
    .await
    .unwrap();
    let mut barrier = app.pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(6017)")
        .execute(barrier.as_mut())
        .await
        .unwrap();
    let second = i.submit();
    tokio::pin!(second);
    tokio::select! {
        reply = &mut second => panic!("missing session touch: {}", reply.status),
        () = support::db::wait_for_lock_wait(&app.pool, "UPDATE sessions", Some(true), "session touch") => {}
    }
    let finish = first.finish();
    tokio::pin!(finish);
    // Observe the blocking chain rather than relying on a delay or a particular
    // SQL statement for the coordination between publication and session activity.
    let wait = async {
        loop {
            let blocked: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT FROM pg_locks touch, pg_locks publication
                 WHERE NOT touch.granted AND NOT publication.granted
                   AND pg_backend_pid() = ANY(pg_blocking_pids(touch.pid))
                   AND touch.pid = ANY(pg_blocking_pids(publication.pid)))",
            )
            .fetch_one(barrier.as_mut())
            .await
            .unwrap();
            if blocked {
                break;
            }
            tokio::task::yield_now().await;
        }
    };
    tokio::select! {
        reply = &mut finish => panic!("early publication: {} {}", reply.status, reply.text),
        result = tokio::time::timeout(std::time::Duration::from_secs(10), wait) => result.expect("publication waiting for session activity"),
    }
    barrier.commit().await.unwrap();
    tokio::join!(finish, second)
}

#[tokio::test]
async fn import_during_pending_session_revocation_fails_closed() {
    let Some(db) = migrated_test_db_or_skip("brief_pending_revoke").await else {
        return;
    };
    let i = Import::new(&db).await;
    let parts = [file_part("file", Some("full.png"), None, &i.original)];
    let mut upload = start_in_flight_upload(&i.app, i.project, &i.brief, &i.session, &parts).await;
    upload.wait_started().await;
    let mut tx = i.app.pool.begin().await.unwrap();
    sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
        .bind(i.owner)
        .fetch_one(tx.as_mut())
        .await
        .unwrap();
    let reply = tokio::time::timeout(std::time::Duration::from_secs(5), upload.finish())
        .await
        .expect("publication must not wait on a pending session revocation");
    reply.assert_error(StatusCode::CONFLICT, "conflict");
    tx.commit().await.unwrap();
    i.empty().await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn reimport_during_same_session_activity_preserves_the_attachment() {
    let Some(db) = migrated_test_db_or_skip("brief_touch").await else {
        return;
    };
    let i = Import::new(&db).await;
    let app = &i.app;
    let parts = [
        file_part("file", Some("full.png"), None, &i.original),
        file_part("preview", Some("small.png"), None, &i.preview),
        text_part("regions", &regions_json()),
        text_part("title", "Keep"),
    ];
    let (first, second) = overlap_session_touch(&i, &parts).await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.text);
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(second.body["deduplicated"], true);
    assert_eq!(second.body["image"], first.body["image"]);
    assert_eq!(second.body["image"]["title"], "Keep");
    assert_eq!(second.body["image"]["revision"], 1);
    assert_eq!(std::fs::read(i.path(&i.original)).unwrap(), i.original);
    assert_eq!(std::fs::read(i.path(&i.preview)).unwrap(), i.preview);
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM brief_images), (SELECT count(*) FROM artifacts),
                (SELECT count(*) FROM brief_image_regions)",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(counts, (1, 2, 2));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn preview_repair_during_same_session_activity_preserves_annotations() {
    let Some(db) = migrated_test_db_or_skip("brief_repair_touch").await else {
        return;
    };
    let mut i = Import::new(&db).await;
    i.preview.clone_from(&i.original);
    let file = || file_part("file", Some("full.png"), None, &i.original);
    let original = upload_image(
        &i.app,
        i.project,
        &i.brief,
        &i.session,
        &[
            file(),
            text_part("title", "Keep"),
            text_part("regions", &regions_json()),
        ],
    )
    .await;
    assert_eq!(original.status, StatusCode::CREATED, "{}", original.text);
    let parts = [
        file(),
        file_part("preview", Some("small.png"), None, &i.preview),
        text_part("regions", "[]"),
        text_part("title", "Overwrite"),
    ];
    let (first, second) = overlap_session_touch(&i, &parts).await;
    for reply in [first, second] {
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
        assert_eq!(reply.body["deduplicated"], true);
        let image = &reply.body["image"];
        assert_eq!(image["id"], original.body["image"]["id"]);
        assert_eq!(image["regions"], original.body["image"]["regions"]);
        assert_eq!(image["title"], "Keep");
        assert_eq!(image["revision"], 2);
        assert_eq!(image["preview_available"], true);
    }
    assert_eq!(std::fs::read(i.path(&i.original)).unwrap(), i.original);
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM artifacts),
                (SELECT count(*) FROM events WHERE type='brief.image_updated'),
                (SELECT count(*) FROM audit_events WHERE action='brief.image_updated')",
    )
    .fetch_one(&i.app.pool)
    .await
    .unwrap();
    assert_eq!(counts, (2, 1, 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn concurrent_reimports_are_idempotent_at_attachment_and_artifact_levels() {
    let Some(db) = migrated_test_db_or_skip("at_s06_brief_images_concurrent").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "ats06-concurrent-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "at-s06-concurrent", owner).await;
    let member = seed_account(&app.pool, "ats06-concurrent-member@example.test", "member").await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let session = login(&app, "ats06-concurrent-member@example.test").await;

    let brief_id = create_brief(&app, project, &session, "Concurrent brief").await;
    let other_brief_id = create_brief(&app, project, &session, "Second brief").await;
    let original = synthetic_png(96, 64, b"ats06-concurrent-original");
    let preview = synthetic_png(24, 16, b"ats06-concurrent-preview");
    let parts = [
        text_part("title", "Concurrent reference"),
        text_part("regions", &regions_json()),
        file_part("file", Some("concurrent.png"), Some("image/png"), &original),
        file_part(
            "preview",
            Some("concurrent-preview.png"),
            Some("image/png"),
            &preview,
        ),
    ];

    // Two concurrent reimports of identical bytes into the same brief must yield exactly one
    // attachment and one original/preview artifact, with one created response and one dedup hit.
    let (first, second) = tokio::join!(
        upload_image(&app, project, &brief_id, &session, &parts),
        upload_image(&app, project, &brief_id, &session, &parts)
    );
    let mut statuses = [first.status, second.status];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::OK, StatusCode::CREATED],
        "{} / {}",
        first.text,
        second.text
    );
    let dedup_flags = [&first, &second]
        .iter()
        .map(|response| response.body["deduplicated"].as_bool().expect("dedup flag"))
        .collect::<Vec<_>>();
    assert!(dedup_flags.contains(&true));
    assert!(dedup_flags.contains(&false));
    let first_image_id = first.body["image"]["id"]
        .as_str()
        .expect("first image id")
        .to_owned();
    let second_image_id = second.body["image"]["id"]
        .as_str()
        .expect("second image id")
        .to_owned();
    assert_eq!(first_image_id, second_image_id);
    let artifact_id = first.body["image"]["artifact_id"]
        .as_str()
        .expect("artifact id")
        .to_owned();
    assert_eq!(
        first.body["image"]["artifact_id"],
        second.body["image"]["artifact_id"]
    );
    assert!(
        first.body["image"]["preview_url"].is_string(),
        "preview artifact must survive concurrent import"
    );
    assert!(second.body["image"]["preview_url"].is_string());

    let brief_uuid = Uuid::parse_str(&brief_id).expect("brief uuid");
    let image_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM brief_images WHERE brief_id = $1")
            .bind(brief_uuid)
            .fetch_one(&app.pool)
            .await
            .expect("image rows");
    assert_eq!(image_rows, 1);
    let region_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM brief_image_regions WHERE image_id = $1")
            .bind(Uuid::parse_str(&first_image_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .expect("region rows");
    assert_eq!(region_rows, 2);
    let original_artifacts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artifacts WHERE project_id = $1 AND kind = 'brief_image'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("original artifacts");
    assert_eq!(original_artifacts, 1);
    let preview_artifacts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artifacts WHERE project_id = $1 AND kind = 'brief_image_preview'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("preview artifacts");
    assert_eq!(preview_artifacts, 1);
    let imported_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'brief.image_imported'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("import events");
    assert_eq!(imported_events, 1);

    // Concurrent imports of the same bytes into two different briefs create two attachments but
    // still reuse one shared project artifact pair (no duplicate artifact rows or blobs).
    let (third, fourth) = tokio::join!(
        upload_image(&app, project, &brief_id, &session, &parts),
        upload_image(&app, project, &other_brief_id, &session, &parts)
    );
    assert_eq!(third.status, StatusCode::OK, "{}", third.text);
    assert_eq!(third.body["deduplicated"], true);
    assert_eq!(fourth.status, StatusCode::CREATED, "{}", fourth.text);
    assert_eq!(fourth.body["deduplicated"], false);
    assert_eq!(fourth.body["image"]["artifact_id"], artifact_id.as_str());
    let total_image_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM brief_images WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("total images");
    assert_eq!(total_image_rows, 2);
    let shared_artifact_attachments: i64 =
        sqlx::query_scalar("SELECT count(*) FROM brief_images WHERE artifact_id = $1")
            .bind(Uuid::parse_str(&artifact_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .expect("shared attachments");
    assert_eq!(shared_artifact_attachments, 2);
    let original_artifacts_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artifacts WHERE project_id = $1 AND kind = 'brief_image'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("original artifacts after");
    assert_eq!(original_artifacts_after, 1);
    let preview_artifacts_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artifacts WHERE project_id = $1 AND kind = 'brief_image_preview'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("preview artifacts after");
    assert_eq!(preview_artifacts_after, 1);
}

#[tokio::test]
async fn in_flight_brief_state_and_authorization_changes_reject_import_without_side_effects() {
    let Some(db) = migrated_test_db_or_skip("at_s06_brief_images_in_flight").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "ats06-inflight-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "at-s06-inflight", owner).await;
    let member = seed_account(&app.pool, "ats06-inflight-member@example.test", "member").await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let member_session = login(&app, "ats06-inflight-member@example.test").await;
    let owner_session = login(&app, "ats06-inflight-owner@example.test").await;

    let original = synthetic_png(88, 56, b"ats06-in-flight-original");
    let preview = synthetic_png(22, 14, b"ats06-in-flight-preview");
    let parts = [
        text_part("title", "In-flight reference"),
        text_part("regions", &regions_json()),
        file_part("file", Some("inflight.png"), Some("image/png"), &original),
        file_part(
            "preview",
            Some("inflight-preview.png"),
            Some("image/png"),
            &preview,
        ),
    ];

    // Brief-state change: the brief is submitted for review while the import multipart body is
    // still streaming; the transaction must re-check the brief and roll back the import.
    let brief_id = create_brief(&app, project, &member_session, "In-flight review brief").await;
    let mut upload =
        start_in_flight_upload(&app, project, &brief_id, &member_session, &parts).await;
    upload.wait_started().await;
    let submitted = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/review/submit"),
        mutation_json(&member_session, &[("if-match", "W/\"1\"")]),
        Some(&json!({"note": "Freeze during in-flight import"})),
    )
    .await;
    assert_eq!(submitted.status, StatusCode::OK, "{}", submitted.text);
    assert_eq!(submitted.body["status"], "in_review");
    let rejected_review = upload.finish().await;
    rejected_review.assert_error(StatusCode::CONFLICT, "conflict");
    assert_no_brief_image_side_effects(&app, project, &brief_id).await;

    // Authorization change: the uploading member loses project membership while the import body
    // is still streaming; the transaction must re-authorize and reject without creating rows.
    let revoked_brief_id =
        create_brief(&app, project, &member_session, "In-flight revoked brief").await;
    let mut upload =
        start_in_flight_upload(&app, project, &revoked_brief_id, &member_session, &parts).await;
    upload.wait_started().await;
    let removed = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}/memberships/{member}"),
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{}", removed.text);
    let rejected_auth = upload.finish().await;
    rejected_auth.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_no_brief_image_side_effects(&app, project, &revoked_brief_id).await;
    let total_artifacts: i64 =
        sqlx::query_scalar("SELECT count(*) FROM artifacts WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("total artifacts");
    assert_eq!(total_artifacts, 0);
}

fn sqlstate(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => {
            database_error.code().map(std::borrow::Cow::into_owned)
        }
        _ => None,
    }
}

async fn seed_migration_base(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid, Uuid, Uuid, Uuid) {
    let account = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) \
         VALUES ($1, 'ats06-migration@example.test', 'AT S06 User')",
    )
    .bind(account)
    .execute(pool)
    .await
    .expect("account");
    let project = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'Brief images', 'ats06-img', $2)",
    )
    .bind(project)
    .bind(account)
    .execute(pool)
    .await
    .expect("project");
    let other_project = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'Other', 'ats06-img-other', $2)",
    )
    .bind(other_project)
    .bind(account)
    .execute(pool)
    .await
    .expect("other project");
    let brief = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO brief_documents (id, project_id, title, description, graph, sketches, created_by, updated_by) \
         VALUES ($1, $2, 'Draft', 'Plain', $3, '[]'::jsonb, $4, $4)",
    )
    .bind(brief)
    .bind(project)
    .bind(json!({"nodes": [], "edges": []}))
    .bind(account)
    .execute(pool)
    .await
    .expect("brief");
    let artifact = Uuid::now_v7();
    let preview = Uuid::now_v7();
    let foreign_artifact = Uuid::now_v7();
    for (id, project_id, kind, hash_byte) in [
        (artifact, project, "brief_image", 1_u128),
        (preview, project, "brief_image_preview", 2_u128),
        (foreign_artifact, other_project, "brief_image", 3_u128),
    ] {
        let hex = format!("{:064x}", id.as_u128() ^ hash_byte);
        sqlx::query(
            "INSERT INTO artifacts (id, project_id, uploaded_by, filename, mime, size_bytes, sha256, \
             storage_key, kind, created_at) VALUES ($1, $2, $3, 'synthetic.png', 'image/png', 64, $4, $5, $6, now())",
        )
        .bind(id)
        .bind(project_id)
        .bind(account)
        .bind(format!("sha256:{hex}"))
        .bind(format!("sha256/{}/{}/{}", &hex[0..2], &hex[2..4], hex))
        .bind(kind)
        .execute(pool)
        .await
        .expect("artifact");
    }
    (
        account,
        project,
        brief,
        artifact,
        preview,
        foreign_artifact,
        other_project,
    )
}

#[tokio::test]
async fn brief_image_migration_is_reapplyable_and_enforces_project_and_bounds_constraints() {
    let Some(db) = migrated_test_db_or_skip("at_s06_brief_images_migration").await else {
        return;
    };
    let pool = db.pool();
    let version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(pool)
        .await
        .expect("PostgreSQL version");
    eprintln!("AT-S06 migration verified against PostgreSQL {version}");
    let applied: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("migrations");
    assert_eq!(applied.len(), migrations::embedded_versions().len());
    assert!(
        applied
            .iter()
            .any(|(version, ok, desc)| *version == 77 && *ok && desc == "brief images")
    );
    let tables: BTreeSet<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables WHERE table_schema = 'public'",
    )
    .fetch_all(pool)
    .await
    .expect("tables")
    .into_iter()
    .collect();
    for table in ["brief_images", "brief_image_regions"] {
        assert!(tables.contains(table), "missing table {table}");
    }
    let indexes: BTreeSet<String> =
        sqlx::query_scalar("SELECT indexname::text FROM pg_indexes WHERE schemaname = 'public'")
            .fetch_all(pool)
            .await
            .expect("indexes")
            .into_iter()
            .collect();
    for index in [
        "brief_images_brief_sha256_key",
        "brief_images_brief_created_idx",
        "brief_image_regions_image_order_idx",
    ] {
        assert!(indexes.contains(index), "missing index {index}");
    }

    // Re-applying the migration SQL is guarded/idempotent.
    sqlx::raw_sql(include_str!("../migrations/0077_brief_images.sql"))
        .execute(pool)
        .await
        .expect("re-applied migration");

    let (account, project, brief, artifact, preview, foreign_artifact, other_project) =
        seed_migration_base(pool).await;
    let image_id = Uuid::now_v7();
    let sha = format!("sha256:{:064x}", 0xabu128);
    sqlx::query(
        "INSERT INTO brief_images \
         (id, brief_id, project_id, artifact_id, preview_artifact_id, sha256, filename, mime, \
          size_bytes, width, height, title, created_by) \
         VALUES ($1,$2,$3,$4,$5,$6,'synthetic.png','image/png',64,120,80,'Ref',$7)",
    )
    .bind(image_id)
    .bind(brief)
    .bind(project)
    .bind(artifact)
    .bind(preview)
    .bind(&sha)
    .bind(account)
    .execute(pool)
    .await
    .expect("image insert");

    // Unique brief+sha256 prevents duplicate attachment rows.
    let error = sqlx::query(
        "INSERT INTO brief_images \
         (id, brief_id, project_id, artifact_id, sha256, filename, mime, size_bytes, width, height, created_by) \
         VALUES ($1,$2,$3,$4,$5,'dup.png','image/png',64,120,80,$6)",
    )
    .bind(Uuid::now_v7())
    .bind(brief)
    .bind(project)
    .bind(preview)
    .bind(&sha)
    .bind(account)
    .execute(pool)
    .await
    .expect_err("duplicate brief image rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("23505"));

    // Cross-project artifact references are rejected by trigger.
    let error = sqlx::query(
        "INSERT INTO brief_images \
         (id, brief_id, project_id, artifact_id, sha256, filename, mime, size_bytes, width, height, created_by) \
         VALUES ($1,$2,$3,$4,$5,'foreign.png','image/png',64,120,80,$6)",
    )
    .bind(Uuid::now_v7())
    .bind(brief)
    .bind(project)
    .bind(foreign_artifact)
    .bind(format!("sha256:{:064x}", 0xcd_u128))
    .bind(account)
    .execute(pool)
    .await
    .expect_err("foreign artifact rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));
    let error = sqlx::query(
        "INSERT INTO brief_images \
         (id, brief_id, project_id, artifact_id, sha256, filename, mime, size_bytes, width, height, created_by) \
         VALUES ($1,$2,$3,$4,$5,'wrong.png','image/png',64,120,80,$6)",
    )
    .bind(Uuid::now_v7())
    .bind(brief)
    .bind(other_project)
    .bind(foreign_artifact)
    .bind(format!("sha256:{:064x}", 0xef_u128))
    .bind(account)
    .execute(pool)
    .await
    .expect_err("cross-project brief rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));

    // Preview must be distinct from the original.
    let error =
        sqlx::query("UPDATE brief_images SET preview_artifact_id = artifact_id WHERE id = $1")
            .bind(image_id)
            .execute(pool)
            .await
            .expect_err("same preview rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));

    // Region bounds and same-image/project trigger.
    let error = sqlx::query(
        "INSERT INTO brief_image_regions \
         (id, image_id, brief_id, project_id, label, note, active, x, y, width, height, position) \
         VALUES ($1,$2,$3,$4,'Bad','',true,0.8,0.1,0.4,0.2,0)",
    )
    .bind(Uuid::now_v7())
    .bind(image_id)
    .bind(brief)
    .bind(project)
    .execute(pool)
    .await
    .expect_err("out-of-bounds region rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));
    let region = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO brief_image_regions \
         (id, image_id, brief_id, project_id, label, note, active, html_selector, x, y, width, height, position) \
         VALUES ($1,$2,$3,$4,'Card','note',true,'main > .card',0.1,0.2,0.3,0.4,0)",
    )
    .bind(region)
    .bind(image_id)
    .bind(brief)
    .bind(project)
    .execute(pool)
    .await
    .expect("valid region insert");
    let error = sqlx::query(
        "INSERT INTO brief_image_regions \
         (id, image_id, brief_id, project_id, label, note, active, x, y, width, height, position) \
         VALUES ($1,$2,$3,$4,'Wrong','',true,0.1,0.1,0.2,0.2,1)",
    )
    .bind(Uuid::now_v7())
    .bind(image_id)
    .bind(brief)
    .bind(other_project)
    .execute(pool)
    .await
    .expect_err("region project mismatch rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));
}
