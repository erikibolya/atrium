//! Portable snapshot, authorization and P4 integrity through the real HTTP router.
#![allow(clippy::too_many_lines)]
mod p2_07_support;
mod support;
#[path = "p5_02_support/mod.rs"]
mod visual;

use atrium_contracts::migration::export::ProjectExport;
use axum::http::{HeaderMap, Method, StatusCode};
use p2_07_support::{
    TestApp, TestResponse, bearer_headers, create_pat, login, seed_account, seed_project, send_json,
};
use sha2::{Digest, Sha256};
use support::db::migrated_test_db_or_skip;
use uuid::Uuid;

async fn get(app: &TestApp, path: &str, headers: HeaderMap) -> TestResponse {
    send_json(app, Method::GET, path, headers, None).await
}

#[tokio::test]
async fn only_unrestricted_global_ops_credentials_can_export() {
    let Some(db) = migrated_test_db_or_skip("export_auth").await else {
        return;
    };
    let app = visual::default_app(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    seed_account(&app.pool, "member@example.test", "member").await;
    seed_account(&app.pool, "admin@example.test", "admin").await;
    let project = seed_project(&app.pool, "alpha", owner).await;
    let path = format!("/api/v1/ops/exports/projects/{project}");
    let raw = format!("{path}/artifacts/{}", Uuid::now_v7());
    let member = login(&app, "member@example.test").await;
    let admin = login(&app, "admin@example.test").await;
    let agent = visual::create_agent_token(&app.pool, owner, &[project]).await;
    for uri in [&path, &raw] {
        assert_eq!(
            get(&app, uri, HeaderMap::new()).await.status,
            StatusCode::UNAUTHORIZED
        );
        for headers in [member.read_headers(), bearer_headers(&agent)] {
            assert_eq!(get(&app, uri, headers).await.status, StatusCode::FORBIDDEN);
        }
    }
    for (scope, readonly, projects, expected) in [
        ("ops:action", true, vec![], StatusCode::FORBIDDEN),
        ("ops:read", false, vec![], StatusCode::FORBIDDEN),
        ("ops:admin", false, vec![project], StatusCode::FORBIDDEN),
        ("ops:admin", false, vec![], StatusCode::OK),
        ("ops:action", false, vec![], StatusCode::OK),
    ] {
        let token = create_pat(&app.pool, owner, &projects, &[scope], readonly, "export").await;
        let response = get(&app, &path, bearer_headers(&token)).await;
        assert_eq!(response.status, expected, "{}", response.text);
        assert!(!response.text.contains(&token));
        if expected == StatusCode::OK {
            let mut mixed = admin.read_headers();
            mixed.extend(bearer_headers(&token));
            assert_eq!(get(&app, &path, mixed).await.status, StatusCode::FORBIDDEN);
        }
    }
    let mut duplicate = admin.read_headers();
    duplicate.append("cookie", admin.read_headers()["cookie"].clone());
    assert_eq!(
        get(&app, &path, duplicate).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        get(&app, &path, admin.read_headers()).await.status,
        StatusCode::OK
    );
    // The raw row fits exactly, but replacing '?' with the redaction marker expands it.
    sqlx::query("UPDATE projects SET name='?',description='' WHERE id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE projects SET description=repeat('.',262144-(
            SELECT octet_length(row_to_json(p)::text) FROM (
                SELECT id,name,description,status,created_by,created_at,updated_at,archived_at
                FROM projects WHERE id=$1) p)) WHERE id=$1",
    )
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        get(&app, &path, admin.read_headers()).await.status,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    sqlx::query("UPDATE projects SET description=repeat('x',262145) WHERE id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        get(&app, &path, admin.read_headers()).await.status,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    sqlx::query("UPDATE projects SET deleted_at=now() WHERE id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        get(&app, &path, admin.read_headers()).await.status,
        StatusCode::NOT_FOUND
    );
    let denied:i64=sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE action='migration.export_project' AND outcome='denied'").fetch_one(&app.pool).await.unwrap();
    assert!(denied >= 4);
    db.cleanup().await.unwrap();
}

fn png(comment: bool) -> Vec<u8> {
    let mut bytes = vec![];
    let mut encoder = png::Encoder::new(&mut bytes, 32, 32);
    encoder.set_color(png::ColorType::Rgb);
    if comment {
        encoder
            .add_text_chunk("Comment".into(), "hidden-fixture".into())
            .unwrap();
    }
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[13; 32 * 32 * 3]).unwrap();
    writer.finish().unwrap();
    bytes
}

#[tokio::test]
async fn redline_original_requires_matching_import_history() {
    redline_export(None).await;
}

#[tokio::test]
async fn redline_export_rejects_bad_idat_crc_with_matching_blob_hash() {
    redline_export(Some(Checksum::IdatCrc)).await;
}

#[tokio::test]
async fn redline_export_rejects_bad_adler32_with_valid_crc_and_matching_blob_hash() {
    redline_export(Some(Checksum::Adler32)).await;
}

enum Checksum {
    IdatCrc,
    Adler32,
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
        }
    }
    !crc
}

fn corrupt_checksum(bytes: &mut [u8], checksum: &Checksum) {
    // The small RGB fixture contains just IHDR, one IDAT and IEND.
    assert_eq!(&bytes[37..41], b"IDAT");
    let end = 41 + u32::from_be_bytes(bytes[33..37].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(), end + 16);
    assert_eq!(&bytes[end + 8..end + 12], b"IEND");
    assert_eq!(bytes[end..end + 4], crc32(&bytes[37..end]).to_be_bytes());
    match checksum {
        Checksum::IdatCrc => bytes[end] ^= 1,
        Checksum::Adler32 => {
            // Only the last byte of the zlib trailer changes inside IDAT.
            bytes[end - 1] ^= 1;
            let crc = crc32(&bytes[37..end]);
            bytes[end..end + 4].copy_from_slice(&crc.to_be_bytes());
        }
    }
}

async fn redline_export(corrupt: Option<Checksum>) {
    // Export has three process-wide slots. Leave two for the other HTTP tests.
    static REDLINE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = REDLINE.lock().await;
    let Some(db) = migrated_test_db_or_skip("export_redline").await else {
        return;
    };
    let app = visual::default_app(&db);
    let owner = seed_account(&app.pool, "archive@example.test", "owner").await;
    let session = login(&app, "archive@example.test").await;
    let project = seed_project(&app.pool, "redline", owner).await;
    let task = visual::create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Original",
    )
    .await;
    let artifact = Uuid::now_v7();
    let capture = Uuid::now_v7();
    let round = Uuid::now_v7();
    let mut bytes = png(false);
    if let Some(checksum) = &corrupt {
        corrupt_checksum(&mut bytes, checksum);
    }
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let key = app
        .state
        .artifact_store()
        .store_blob(&digest, &bytes)
        .unwrap();
    // Pass the same storage check as Source::verified before testing the PNG decoder.
    assert_eq!(
        app.state
            .artifact_store()
            .read_blob_verified(&key, &format!("sha256:{digest}"), Some(bytes.len() as u64))
            .unwrap(),
        bytes
    );
    let mut tx = app.pool.begin().await.unwrap();
    sqlx::query("INSERT INTO artifacts(id,project_id,task_id,uploaded_by,filename,mime,size_bytes,sha256,storage_key,
        kind,source,security_flags,metadata)
        VALUES($1,$2,$3,$4,'original.png','image/png',$5,$6,$7,'screenshot','legacy_import',
        '{\"active_content\":false,\"secret_scanned\":false}','{\"media\":{\"width\":32,\"height\":32}}')")
        .bind(artifact).bind(project).bind(task).bind(owner).bind(i64::try_from(bytes.len()).unwrap())
        .bind(format!("sha256:{digest}")).bind(key).execute(&mut *tx).await.unwrap();
    let other_capture = Uuid::now_v7();
    let other_round = Uuid::now_v7();
    for (capture, round, round_task) in [
        (capture, round, Some(task)),
        (other_capture, other_round, None),
    ] {
        sqlx::query("INSERT INTO visual_captures(id,project_id,task_id,round_id,kind,source,viewport_width,viewport_height,
        device_scale_factor,scroll_x,scroll_y,media_artifact_id,media_width,media_height,source_client,created_by_kind,created_by_id)
        VALUES($1,$2,$3,$4,'screenshot','extension',32,32,1,0,0,$5,32,32,'legacy-import','system','legacy-import:redline')")
        .bind(capture).bind(project).bind(task).bind(round).bind(artifact).execute(&mut *tx).await.unwrap();
        sqlx::query("INSERT INTO visual_rounds(id,project_id,task_id,capture_id,kind,round_number,source_client,created_by_kind,created_by_id)
        VALUES($1,$2,$3,$4,'intake',1,'legacy-import','system','legacy-import:redline')")
        .bind(round).bind(project).bind(round_task).bind(capture).execute(&mut *tx).await.unwrap();
    }
    tx.commit().await.unwrap();
    let path = format!("/api/v1/ops/exports/projects/{project}");
    let raw = format!("{path}/artifacts/{artifact}");
    assert_eq!(
        get(&app, &raw, session.read_headers()).await.status,
        StatusCode::NOT_FOUND
    );
    sqlx::query(
        "INSERT INTO legacy_import_batches(plan_sha256,source_system,imported_by,counts)
        VALUES('sha256:'||repeat('1',64),'redline',$1,'{}')",
    )
    .bind(owner)
    .execute(&app.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO legacy_id_map(source_system,entity_kind,legacy_id,atrium_id,plan_sha256)
        VALUES('redline','project','alpha',$1,'sha256:'||repeat('1',64)),
        ('redline','artifact','alpha:file:0',$2,'sha256:'||repeat('1',64))",
    )
    .bind(project)
    .bind(artifact)
    .execute(&app.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO legacy_import_history(atrium_id,project_id,record)
        SELECT id,project_id,jsonb_build_object('capture_id',$2::uuid,'round_id',$3::uuid,'kind',kind,'sha256',sha256,
        'size_bytes',size_bytes,'mime',mime) FROM artifacts WHERE id=$1")
        .bind(artifact).bind(capture).bind(round).execute(&app.pool).await.unwrap();
    if corrupt.is_some() {
        for uri in [&path, &raw] {
            let response = get(&app, uri, session.read_headers()).await;
            assert_eq!(response.status, StatusCode::CONFLICT, "{uri}");
            assert!(
                response
                    .text
                    .contains("Project artifact verification failed.")
            );
        }
        db.cleanup().await.unwrap();
        return;
    }
    let response = get(&app, &path, session.read_headers()).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let export: ProjectExport = serde_json::from_value(response.body).unwrap();
    assert_eq!(export.manifest.artifacts[0].kind, "screenshot");
    assert_eq!(get(&app, &raw, session.read_headers()).await.bytes, bytes);
    assert_eq!(export.manifest.counts["visual_captures"], 1);
    sqlx::query(
        "UPDATE legacy_import_history SET record=record ||
         jsonb_build_object('capture_id',$2::uuid,'round_id',$3::uuid) WHERE atrium_id=$1",
    )
    .bind(artifact)
    .bind(other_capture)
    .bind(other_round)
    .execute(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        get(&app, &raw, session.read_headers()).await.status,
        StatusCode::NOT_FOUND
    );
    sqlx::query(
        "UPDATE legacy_import_history SET record=(record-'sha256') ||
         jsonb_build_object('capture_id',$2::uuid,'round_id',$3::uuid) WHERE atrium_id=$1",
    )
    .bind(artifact)
    .bind(capture)
    .bind(round)
    .execute(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        get(&app, &raw, session.read_headers()).await.status,
        StatusCode::NOT_FOUND
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn deterministic_project_files_and_verified_downloads() {
    let Some(db) = migrated_test_db_or_skip("export_data").await else {
        return;
    };
    let app = visual::default_app(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let project = seed_project(&app.pool, "alpha", owner).await;
    let other = seed_project(&app.pool, "unrelated", owner).await;
    let path = format!("/api/v1/ops/exports/projects/{project}");
    let task = visual::create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::Implementation,
        "Build widget",
    )
    .await;
    let before = visual::create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::Implementation,
        "Prerequisite",
    )
    .await;
    sqlx::query(
        "INSERT INTO task_dependencies(task_id,depends_on_task_id,project_id) VALUES ($1,$2,$3)",
    )
    .bind(task)
    .bind(before)
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    let run = Uuid::now_v7();
    sqlx::query("INSERT INTO runs(id,task_id,attempt_number,status,verify_output) VALUES ($1,$2,1,'succeeded','fake-fixture')")
        .bind(run).bind(before).execute(&app.pool).await.unwrap();
    sqlx::query(
        "INSERT INTO events(event_id,type,project_id,task_id,run_id,actor_type,actor_id,payload)
        VALUES ($1,'run.event',$2,$3,$4,'system','system','{\"secret\":\"fake-fixture\"}')",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(before)
    .bind(run)
    .execute(&app.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE tasks SET description='Authorization: Bearer fake-fixture',acceptance_criteria='https://invalid/?key=fake-fixture' WHERE id=$1")
        .bind(task).execute(&app.pool).await.unwrap();
    sqlx::query("INSERT INTO knowledge_documents(id,project_id,scope,title,body,content_bytes,content_hash)
        VALUES ($1,$2,'project','Unapproved','SMTP_PASSWORD=fake-fixture',26,'sha256:'||repeat('0',64))")
        .bind(Uuid::now_v7()).bind(project).execute(&app.pool).await.unwrap();
    let mut ids = vec![];
    for comment in [false, true] {
        let response = visual::upload_capture(
            &app,
            project,
            &session.mutation_headers(),
            &visual::screenshot_metadata(
                32,
                32,
                vec![visual::annotation_pin(0.2, 0.3, 1, Some("Shift button"))],
            ),
            Some(&png(comment)),
            None,
            None,
            "capture.png",
            Some("image/png"),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let id: Uuid =
            sqlx::query_scalar("SELECT media_artifact_id FROM visual_captures WHERE id=$1")
                .bind(Uuid::parse_str(response.body["capture"]["id"].as_str().unwrap()).unwrap())
                .fetch_one(&app.pool)
                .await
                .unwrap();
        ids.push(id);
    }
    let result = get(&app, &path, session.read_headers()).await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    for secret in [
        "fake-fixture",
        "hidden-fixture",
        "unrelated",
        "owner@example.test",
        "storage_key",
        "token_hash",
    ] {
        assert!(!result.text.contains(secret));
    }
    let export: ProjectExport = serde_json::from_value(result.body).unwrap();
    assert_eq!(export.manifest.schema_version, 1);
    assert_eq!(export.manifest.project_id, project);
    assert_eq!(export.manifest.project_name, "Project alpha");
    assert_eq!(export.manifest.files.len(), export.files.len());
    for file in &export.manifest.files {
        let content = &export.files[&file.path];
        assert_eq!(format!("sha256:{:x}", Sha256::digest(content)), file.sha256);
        assert_eq!(content.len() as u64, file.size_bytes);
        assert_eq!(
            export.manifest.counts[file.path.strip_suffix(".jsonl").unwrap()],
            content.lines().count() as u64
        );
    }
    assert!(export.files["tasks.jsonl"].contains("Build widget"));
    assert!(export.files["task_dependencies.jsonl"].contains(&before.to_string()));
    assert!(export.files["runs.jsonl"].contains("succeeded"));
    assert!(export.files["events.jsonl"].contains(&run.to_string()));
    assert!(export.files["knowledge_documents.jsonl"].contains("proposed"));
    assert!(export.files["visual_annotations.jsonl"].contains("Shift button"));
    assert_eq!(export.manifest.counts["visual_rounds"], 2);
    let mut connections = Vec::new();
    for _ in 0..app.pool.options().get_max_connections() {
        let mut conn = app.pool.acquire().await.unwrap();
        sqlx::query("SET TIME ZONE 'Asia/Tokyo'")
            .execute(&mut *conn)
            .await
            .unwrap();
        connections.push(conn);
    }
    drop(connections);
    let again: ProjectExport =
        serde_json::from_value(get(&app, &path, session.read_headers()).await.body).unwrap();
    assert_eq!(again.manifest.files, export.manifest.files);
    assert_eq!(again.files, export.files);
    assert_eq!(export.manifest.artifacts.len(), 1);
    let id = ids[0];
    let entry = &export.manifest.artifacts[0];
    assert_eq!(entry.artifact_id, id);
    let raw = format!("{path}/artifacts/{id}");
    let response = get(&app, &raw, session.read_headers()).await;
    assert_eq!(response.bytes, png(false));
    assert_eq!(entry.size_bytes, response.bytes.len() as u64);
    assert_eq!(
        entry.sha256,
        format!("sha256:{:x}", Sha256::digest(&response.bytes))
    );
    assert_eq!(response.header("cache-control"), Some("no-store"));
    for uri in [
        format!("{path}/artifacts/{}", ids[1]),
        format!("/api/v1/ops/exports/projects/{other}/artifacts/{id}"),
    ] {
        assert_eq!(
            get(&app, &uri, session.read_headers()).await.status,
            StatusCode::NOT_FOUND
        );
    }
    let restore = app.lose_blob(id).await;
    for uri in [&path, &raw] {
        assert_eq!(
            get(&app, uri, session.read_headers()).await.status,
            StatusCode::CONFLICT
        );
    }
    restore();
    let file = app
        .state
        .artifact_store()
        .open_blob_path(&atrium_server::artifacts::storage::storage_key_for(
            entry.sha256.strip_prefix("sha256:").unwrap(),
        ))
        .unwrap();
    let mut modified = png(false);
    modified[12] ^= 1;
    std::fs::write(&file, modified).unwrap();
    assert_eq!(
        get(&app, &path, session.read_headers()).await.status,
        StatusCode::CONFLICT
    );
    std::fs::write(&file, png(false)).unwrap();
    sqlx::query("UPDATE artifacts SET size_bytes=size_bytes+1 WHERE id=$1")
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        get(&app, &raw, session.read_headers()).await.status,
        StatusCode::CONFLICT
    );
    sqlx::query("UPDATE artifacts SET retention_until=now()-interval '1 minute' WHERE id=$1")
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        get(&app, &raw, session.read_headers()).await.status,
        StatusCode::NOT_FOUND
    );
    let actions = visual::audit_actions(&app.pool, project).await;
    assert!(actions.iter().any(|a| a == "migration.export_artifact"));
    db.cleanup().await.unwrap();
}
