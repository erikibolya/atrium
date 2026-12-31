//! Portable snapshot bounds through the real router and migrated Postgres.
mod p2_07_support;
mod support;

use axum::{
    body::{Body, to_bytes},
    http::{HeaderMap, Request, StatusCode},
};
use p2_07_support::{TestApp, login, seed_account, seed_project};
use serde_json::Value;
use sha2::{Digest, Sha256};
use support::db::migrated_test_db_or_skip;
use tower::ServiceExt;
use uuid::Uuid;

async fn captures(app: &TestApp, project: Uuid, owner: Uuid, count: i32, bytes: &[u8]) {
    let digest = format!("{:x}", Sha256::digest(bytes));
    let key = app
        .state
        .artifact_store()
        .store_blob(&digest, bytes)
        .unwrap();
    sqlx::query("WITH blobs AS (
        INSERT INTO artifacts(id,project_id,uploaded_by,filename,mime,size_bytes,sha256,storage_key,kind)
        SELECT gen_random_uuid(),$1,$2,'test.png','image/png',$3,$4,$5,'capture_media' FROM generate_series(1,$6)
        RETURNING id
    ), captures AS (
        INSERT INTO visual_captures(id,project_id,round_id,kind,source,viewport_width,viewport_height,
            device_scale_factor,scroll_x,scroll_y,media_artifact_id,media_width,media_height,
            created_by_kind,created_by_id,created_by_account_id)
        SELECT gen_random_uuid(),$1,gen_random_uuid(),'screenshot','desktop',1,1,1,0,0,id,1,1,'user','fixture',$2 FROM blobs
        RETURNING id,round_id,media_artifact_id
    ), rounds AS (
        INSERT INTO visual_rounds(id,project_id,capture_id,kind,round_number,created_by_kind,created_by_id,created_by_account_id)
        SELECT round_id,$1,id,'intake',1,'user','fixture',$2 FROM captures RETURNING id
    )
    INSERT INTO visual_round_artifacts(round_id,ordinal,kind,artifact_id)
    SELECT r.id,0,'screenshot',c.media_artifact_id FROM rounds r JOIN captures c ON r.id=c.round_id")
        .bind(project).bind(owner).bind(i64::try_from(bytes.len()).unwrap())
        .bind(format!("sha256:{digest}")).bind(key).bind(count).execute(&app.pool).await.unwrap();
    // Let PostgreSQL plan the capture joins with the actual bulk-loaded cardinality.
    sqlx::query("ANALYZE artifacts, visual_captures, visual_rounds, visual_round_artifacts")
        .execute(&app.pool)
        .await
        .unwrap();
}

fn png(comment: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
    if comment != 0 {
        encoder
            .add_text_chunk("Comment".into(), ".".repeat(comment))
            .unwrap();
    }
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[0]).unwrap();
    writer.finish().unwrap();
    bytes
}

#[tokio::test]
async fn files_and_bytes_count_each_reference_even_for_shared_storage() {
    let Some(db) = migrated_test_db_or_skip("p803_files").await else {
        return;
    };
    let app = TestApp::new(&db, 512 << 20);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let project = seed_project(&app.pool, "files", owner).await;
    let get = |status| export(&app, project, session.read_headers(), status);
    captures(&app, project, owner, 1024, &png(0)).await;
    assert_eq!(
        get(StatusCode::OK).await["manifest"]["counts"]["artifacts"],
        1024
    );
    captures(&app, project, owner, 1, &png(0)).await;
    get(StatusCode::PAYLOAD_TOO_LARGE).await;

    // Each PNG is decoded and inspected before being omitted for metadata.
    // Only two physical blobs are needed to exercise a full 512 MiB inspection.
    let project = seed_project(&app.pool, "media", owner).await;
    let get = |status| export(&app, project, session.read_headers(), status);
    let padding = (12 << 20) + 1 - png(1).len();
    let bytes = png(padding);
    assert_eq!(bytes.len(), 12 << 20);
    captures(&app, project, owner, 20, &png(padding + (13 << 20))).await;
    captures(&app, project, owner, 1, &bytes).await;
    let body = get(StatusCode::OK).await;
    assert_eq!(body["manifest"]["counts"]["artifact_refs"], 21);
    assert_eq!(body["manifest"]["counts"]["artifacts"], 0);
    let larger = png(padding + 1);
    let digest = format!("{:x}", Sha256::digest(&larger));
    let key = app
        .state
        .artifact_store()
        .store_blob(&digest, &larger)
        .unwrap();
    sqlx::query(
        "UPDATE artifacts SET size_bytes=size_bytes+1,sha256=$2,storage_key=$3
        WHERE project_id=$1 AND size_bytes=12582912",
    )
    .bind(project)
    .bind(format!("sha256:{digest}"))
    .bind(key)
    .execute(&app.pool)
    .await
    .unwrap();
    get(StatusCode::PAYLOAD_TOO_LARGE).await;
    db.cleanup().await.unwrap();
}

async fn export(app: &TestApp, project: Uuid, headers: HeaderMap, expected: StatusCode) -> Value {
    let mut request = Request::get(format!("/api/v1/ops/exports/projects/{project}"))
        .body(Body::empty())
        .unwrap();
    *request.headers_mut() = headers;
    let response = app.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 << 20).await.unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(status, expected, "{}", body["error"]);
    if expected == StatusCode::PAYLOAD_TOO_LARGE {
        assert_eq!(body["error"]["code"], "payload_too_large");
        assert!(body.get("files").is_none());
    }
    body
}

fn size(body: &Value) -> usize {
    body["files"]
        .as_object()
        .unwrap()
        .values()
        .map(|s| s.as_str().unwrap().len())
        .sum()
}

#[tokio::test]
async fn bytes_include_line_feeds_and_span_tables() {
    let Some(db) = migrated_test_db_or_skip("p803_bytes").await else {
        return;
    };
    let app = TestApp::new(&db, 512 << 20);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let project = seed_project(&app.pool, "sizes", owner).await;
    let get = |status| export(&app, project, session.read_headers(), status);
    let initial = get(StatusCode::OK).await;
    let line = initial["files"]["projects.jsonl"].as_str().unwrap().len() - 1;
    let room = i32::try_from(262_144 - line).unwrap();
    for (extra, status) in [(1, StatusCode::PAYLOAD_TOO_LARGE), (0, StatusCode::OK)] {
        sqlx::query("UPDATE projects SET description=repeat(' ', $2) WHERE id=$1")
            .bind(project)
            .bind(room + extra)
            .execute(&app.pool)
            .await
            .unwrap();
        let body = get(status).await;
        if extra == 0 {
            assert_eq!(
                body["files"]["projects.jsonl"].as_str().unwrap().len(),
                262_145
            );
        }
    }
    sqlx::query("INSERT INTO roles(id,project_id,key,name) SELECT gen_random_uuid(),$1,i::text,'a' FROM generate_series(1,64) i")
        .bind(project).execute(&app.pool).await.unwrap();
    let padding = i32::try_from((16 << 20) - size(&get(StatusCode::OK).await)).unwrap();
    sqlx::query("UPDATE roles SET name='a'||repeat(' ', $2::int/64 + CASE WHEN key='1' THEN $2%64 ELSE 0 END) WHERE project_id=$1 AND key ~ '^[0-9]+$'")
        .bind(project).bind(padding).execute(&app.pool).await.unwrap();
    assert_eq!(size(&get(StatusCode::OK).await), 16 << 20);
    sqlx::query("UPDATE roles SET name=name||' ' WHERE project_id=$1 AND key='1'")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    get(StatusCode::PAYLOAD_TOO_LARGE).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn record_count_includes_project() {
    let Some(db) = migrated_test_db_or_skip("p803_records").await else {
        return;
    };
    let app = TestApp::new(&db, 512 << 20);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let project = seed_project(&app.pool, "records", owner).await;
    let get = |status| export(&app, project, session.read_headers(), status);
    // Project creation seeds a default roster via a trigger.
    let initial = get(StatusCode::OK).await;
    let existing: u64 = initial["manifest"]["counts"]
        .as_object()
        .unwrap()
        .values()
        .map(|n| n.as_u64().unwrap())
        .sum();
    let added = 100_000 - existing;
    sqlx::query("INSERT INTO roles(id,project_id,key,name) SELECT gen_random_uuid(),$1,i::text,'a' FROM generate_series(1,$2) i")
        .bind(project).bind(i32::try_from(added).unwrap()).execute(&app.pool).await.unwrap();
    let body = get(StatusCode::OK).await;
    assert_eq!(
        body["manifest"]["counts"]["roles"],
        initial["manifest"]["counts"]["roles"].as_u64().unwrap() + added
    );
    assert!(size(&body) + 200 < 16 << 20);
    drop(body);
    sqlx::query(
        "INSERT INTO roles(id,project_id,key,name) VALUES(gen_random_uuid(),$1,'last','b')",
    )
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    get(StatusCode::PAYLOAD_TOO_LARGE).await;
    db.cleanup().await.unwrap();
}
