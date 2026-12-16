//! P4-01 real-Postgres/filesystem soft-delete, restore, retention, purge, dedupe refcount,
//! cleanup containment, temp/orphan GC and concurrent cleanup tests.

#![allow(clippy::too_many_lines)]

mod p4_01_support;
mod support;

use atrium_contracts::time::Timestamp;
use atrium_server::artifacts::{ArtifactActor, ArtifactService, CleanupPolicy, sha256_hex};
use axum::http::{Method, StatusCode};
use serde_json::json;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use p4_01_support::{
    TestApp, add_membership, file_part, login, png_bytes, seed_account, seed_project, send,
    send_json, text_part, upload_project_artifact,
};
use support::db::migrated_test_db_or_skip;

fn rfc3339(value: OffsetDateTime) -> String {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000).unwrap();
    Timestamp::from_unix_millis(millis).unwrap().to_string()
}

async fn upload_png(
    app: &TestApp,
    project: Uuid,
    session: &p4_01_support::Session,
    name: &str,
) -> String {
    let response = upload_project_artifact(
        app,
        &project.to_string(),
        &session.mutation_headers(),
        &[file_part("file", Some(name), None, &png_bytes())],
    )
    .await;
    assert_eq!(response.status, StatusCode::CREATED, "{}", response.text);
    response.body["id"].as_str().expect("id").to_owned()
}

#[tokio::test]
async fn artifact_soft_delete_restore_retention_purge_tombstone_and_audit() {
    let Some(db) = migrated_test_db_or_skip(
        "artifact_soft_delete_restore_retention_purge_tombstone_and_audit",
    )
    .await
    else {
        return;
    };
    let app = TestApp::with_config(&db, |config| {
        config.max_bytes = 4096;
        config.soft_delete_grace_seconds = 0;
        config.tombstone_retention_seconds = 3600;
        config.orphan_temp_max_age_seconds = 0;
    });
    let owner = seed_account(&app.pool, "cleanup-owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "cleanup-member@example.test", "member").await;
    let project = seed_project(&app.pool, "cleanup-project", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let session = login(&app, "cleanup-member@example.test").await;
    let artifact_id = upload_png(&app, project, &session, "cleanup.png").await;
    let artifact_uuid = Uuid::parse_str(&artifact_id).unwrap();
    let png = png_bytes();
    let (storage_key, size_bytes): (String, i64) =
        sqlx::query_as("SELECT storage_key, size_bytes FROM artifacts WHERE id = $1")
            .bind(artifact_uuid)
            .fetch_one(&app.pool)
            .await
            .expect("row");
    let blob_path = app.artifact_root.join(&storage_key);
    assert!(blob_path.is_file());

    // Soft delete: hidden from download/default list, metadata remains for restore.
    let deleted = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/artifacts/{artifact_id}"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    assert!(deleted.body["deleted_at"].is_string());
    assert_eq!(deleted.body["deleted_by"], member.to_string());
    assert_eq!(deleted.body["revision"], 2);
    let download_deleted = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        session.read_headers(),
        None,
    )
    .await;
    download_deleted.assert_error(StatusCode::NOT_FOUND, "not_found");
    let metadata_deleted = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}/metadata"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        metadata_deleted.status,
        StatusCode::OK,
        "{}",
        metadata_deleted.text
    );
    assert!(metadata_deleted.body["deleted_at"].is_string());
    let default_list = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/artifacts"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(default_list.status, StatusCode::OK, "{}", default_list.text);
    assert_eq!(default_list.body["items"], json!([]));
    let deleted_list = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/artifacts?include_deleted=true"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(deleted_list.status, StatusCode::OK, "{}", deleted_list.text);
    assert_eq!(deleted_list.body["items"].as_array().unwrap().len(), 1);
    assert!(deleted_list.body["items"][0]["deleted_at"].is_string());
    let deleted_again = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/artifacts/{artifact_id}"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(
        deleted_again.status,
        StatusCode::OK,
        "{}",
        deleted_again.text
    );
    assert_eq!(deleted_again.body["revision"], 2);
    let deleted_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'artifact.deleted' AND resource_id = $1",
    )
    .bind(&artifact_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(deleted_events, 1);
    let deleted_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'artifact.deleted' AND target_id = $1",
    )
    .bind(artifact_uuid)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(deleted_audits, 1);

    // Restore is idempotent and makes content downloadable again.
    let restored = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/artifacts/{artifact_id}/restore"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);
    assert!(restored.body.get("deleted_at").is_none());
    assert_eq!(restored.body["revision"], 3);
    let download_restored = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(download_restored.status, StatusCode::OK);
    assert_eq!(download_restored.bytes, png);
    let restored_again = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/artifacts/{artifact_id}/restore"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(restored_again.status, StatusCode::OK);
    assert_eq!(restored_again.body["revision"], 3);
    let restored_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'artifact.restored' AND resource_id = $1",
    )
    .bind(&artifact_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(restored_events, 1);

    // Retention set/clear/expire.
    let future = rfc3339(OffsetDateTime::now_utc() + Duration::hours(1));
    let retention = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/artifacts/{artifact_id}/retention"),
        session.mutation_headers(),
        Some(&json!({"retention_until": future})),
    )
    .await;
    assert_eq!(retention.status, StatusCode::OK, "{}", retention.text);
    assert_eq!(retention.body["retention_until"], future);
    assert_eq!(retention.body["revision"], 4);
    let cleared = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/artifacts/{artifact_id}/retention"),
        session.mutation_headers(),
        Some(&json!({"retention_until": null})),
    )
    .await;
    assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.text);
    assert!(cleared.body.get("retention_until").is_none());
    let retention_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'artifact.retention_updated' AND resource_id = $1",
    )
    .bind(&artifact_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(retention_events, 2);

    let past = rfc3339(OffsetDateTime::now_utc() - Duration::minutes(5));
    let expired_set = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/artifacts/{artifact_id}/retention"),
        session.mutation_headers(),
        Some(&json!({"retention_until": past})),
    )
    .await;
    assert_eq!(expired_set.status, StatusCode::OK, "{}", expired_set.text);
    let hidden_expired = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        session.read_headers(),
        None,
    )
    .await;
    hidden_expired.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Cleanup soft-deletes expired retention rows, purges unreferenced blobs and keeps a tombstone.
    let service = ArtifactService::new(app.pool.clone(), app.state.artifact_store().clone());
    let policy = CleanupPolicy::from_config(&app.config);
    let now = OffsetDateTime::now_utc() + Duration::seconds(2);
    let report = service
        .cleanup(now, policy, ArtifactActor::System, None)
        .await
        .expect("cleanup");
    assert_eq!(report.soft_deleted, 1);
    assert_eq!(report.purged_artifacts, 1);
    assert_eq!(report.blobs_removed, 1);
    assert_eq!(report.bytes_reclaimed, u64::try_from(size_bytes).unwrap());
    assert_eq!(report.tombstones_deleted, 0);
    assert!(!blob_path.exists());
    let row: (Option<OffsetDateTime>, Option<OffsetDateTime>, i32) =
        sqlx::query_as("SELECT deleted_at, purged_at, gc_attempts FROM artifacts WHERE id = $1")
            .bind(artifact_uuid)
            .fetch_one(&app.pool)
            .await
            .expect("tombstone row");
    assert!(row.0.is_some());
    assert!(row.1.is_some());
    assert_eq!(row.2, 1);
    let download_purged = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        session.read_headers(),
        None,
    )
    .await;
    download_purged.assert_error(StatusCode::NOT_FOUND, "not_found");
    let metadata_purged = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}/metadata"),
        session.read_headers(),
        None,
    )
    .await;
    metadata_purged.assert_error(StatusCode::NOT_FOUND, "not_found");
    let restore_purged = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/artifacts/{artifact_id}/restore"),
        session.mutation_headers(),
        None,
    )
    .await;
    restore_purged.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        restore_purged.body["error"]["message"],
        "Artifact has been purged."
    );
    let delete_purged = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/artifacts/{artifact_id}"),
        session.mutation_headers(),
        None,
    )
    .await;
    delete_purged.assert_error(StatusCode::NOT_FOUND, "not_found");
    let list_after_purge = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/artifacts?include_deleted=true"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list_after_purge.status, StatusCode::OK);
    assert_eq!(list_after_purge.body["items"], json!([]));

    // Audit row contains counts only, never paths/keys/secrets.
    let (cleanup_audit, cleanup_blobs): (String, i64) = sqlx::query_as(
        "SELECT metadata::text, (metadata->>'blobs_removed')::bigint \
         FROM audit_events WHERE action = 'artifact.cleanup' ORDER BY seq DESC LIMIT 1",
    )
    .fetch_one(&app.pool)
    .await
    .expect("cleanup audit");
    assert_eq!(cleanup_blobs, 1);
    assert!(cleanup_audit.contains("\"blobs_removed\""));
    assert!(!cleanup_audit.contains(&app.artifact_root.to_string_lossy().to_string()));
    assert!(!cleanup_audit.contains(&storage_key));
    assert!(!cleanup_audit.contains(&artifact_id));

    // Cleanup is idempotent and second run has zero counts.
    let again = service
        .cleanup(
            now + Duration::seconds(1),
            policy,
            ArtifactActor::System,
            None,
        )
        .await
        .expect("cleanup again");
    assert_eq!(again.soft_deleted, 0);
    assert_eq!(again.purged_artifacts, 0);
    assert_eq!(again.blobs_removed, 0);
    assert_eq!(again.tombstones_deleted, 0);

    // Tombstone metadata is deleted after tombstone retention.
    let tombstone_cleanup = service
        .cleanup(
            now + Duration::seconds(3700),
            policy,
            ArtifactActor::System,
            None,
        )
        .await
        .expect("tombstone cleanup");
    assert_eq!(tombstone_cleanup.tombstones_deleted, 1);
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts WHERE id = $1")
        .bind(artifact_uuid)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(remaining, 0);

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn artifact_cleanup_respects_dedup_refcounts_grace_and_is_concurrent_safe() {
    let Some(db) = migrated_test_db_or_skip(
        "artifact_cleanup_respects_dedup_refcounts_grace_and_is_concurrent_safe",
    )
    .await
    else {
        return;
    };
    let app = TestApp::with_config(&db, |config| {
        config.max_bytes = 4096;
        config.soft_delete_grace_seconds = 3600;
        config.tombstone_retention_seconds = 3600;
        config.orphan_temp_max_age_seconds = 0;
    });
    let owner = seed_account(&app.pool, "dedupe-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "dedupe-project", owner).await;
    let session = login(&app, "dedupe-owner@example.test").await;
    let service = ArtifactService::new(app.pool.clone(), app.state.artifact_store().clone());
    let policy = CleanupPolicy::from_config(&app.config);
    let png = png_bytes();

    // Two metadata rows share one blob; purging both releases the blob only once.
    let first = upload_png(&app, project, &session, "one.png").await;
    let second = upload_png(&app, project, &session, "two.png").await;
    let first_uuid = Uuid::parse_str(&first).unwrap();
    let second_uuid = Uuid::parse_str(&second).unwrap();
    let (storage_key,): (String,) =
        sqlx::query_as("SELECT storage_key FROM artifacts WHERE id = $1")
            .bind(first_uuid)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let blob_path = app.artifact_root.join(&storage_key);
    let now = OffsetDateTime::now_utc();
    // Soft delete directly through the service at deterministic times.
    service
        .soft_delete(
            first_uuid,
            ArtifactActor::System,
            now - Duration::hours(3),
            None,
        )
        .await
        .expect("delete first");
    service
        .soft_delete(
            second_uuid,
            ArtifactActor::System,
            now - Duration::minutes(30),
            None,
        )
        .await
        .expect("delete second");
    // Grace is 1 hour: only the first (deleted 3h ago) is old enough to purge; its blob is
    // still referenced by the second soft-deleted row (deleted 30m ago).
    let report1 = service
        .cleanup(now, policy, ArtifactActor::System, None)
        .await
        .expect("cleanup grace");
    assert_eq!(report1.purged_artifacts, 1);
    assert_eq!(report1.blobs_removed, 0);
    assert!(blob_path.is_file());
    let second_still: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artifacts WHERE id = $1 AND deleted_at IS NOT NULL AND purged_at IS NULL",
    )
    .bind(second_uuid)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(second_still, 1);
    // Later cleanup purges the last reference and removes the blob.
    let report2 = service
        .cleanup(
            now + Duration::hours(2),
            policy,
            ArtifactActor::System,
            None,
        )
        .await
        .expect("cleanup purge last");
    assert_eq!(report2.purged_artifacts, 1);
    assert_eq!(report2.blobs_removed, 1);
    assert_eq!(report2.bytes_reclaimed, u64::try_from(png.len()).unwrap());
    assert!(!blob_path.exists());

    // Concurrent cleanup on multiple soft-deleted artifacts is safe and idempotent.
    let mut ids = Vec::new();
    for index in 0..3 {
        let response = upload_project_artifact(
            &app,
            &project.to_string(),
            &session.mutation_headers(),
            &[
                text_part("kind", "concurrent"),
                file_part(
                    "file",
                    Some(&format!("c{index}.txt")),
                    None,
                    format!("concurrent-{index}").as_bytes(),
                ),
            ],
        )
        .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.text);
        ids.push(Uuid::parse_str(response.body["id"].as_str().unwrap()).unwrap());
    }
    let delete_time = OffsetDateTime::now_utc() - Duration::hours(5);
    for id in &ids {
        service
            .soft_delete(*id, ArtifactActor::System, delete_time, None)
            .await
            .expect("soft delete concurrent");
    }
    let cleanup_time = OffsetDateTime::now_utc() + Duration::seconds(5);
    let (left, right) = tokio::join!(
        service.cleanup(cleanup_time, policy, ArtifactActor::System, None),
        service.cleanup(cleanup_time, policy, ArtifactActor::System, None)
    );
    let left = left.expect("left cleanup");
    let right = right.expect("right cleanup");
    assert_eq!(
        left.purged_artifacts + right.purged_artifacts,
        3,
        "each soft-deleted artifact purged exactly once across concurrent sweeps"
    );
    let purged_remaining: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artifacts WHERE id = ANY($1) AND purged_at IS NULL",
    )
    .bind(&ids)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(purged_remaining, 0);
    let stored_blobs = app
        .state
        .artifact_store()
        .scan_stored_blobs()
        .expect("scan");
    assert!(stored_blobs.is_empty(), "all unreferenced blobs removed");
    let cleanup_audits: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE action = 'artifact.cleanup'")
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert!(cleanup_audits >= 4);

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn artifact_cleanup_containment_temp_orphan_and_canary_safety() {
    let Some(db) =
        migrated_test_db_or_skip("artifact_cleanup_containment_temp_orphan_and_canary_safety")
            .await
    else {
        return;
    };
    let app = TestApp::with_config(&db, |config| {
        config.max_bytes = 4096;
        config.soft_delete_grace_seconds = 0;
        config.tombstone_retention_seconds = 0;
        config.orphan_temp_max_age_seconds = 0;
    });
    let owner = seed_account(&app.pool, "contain-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "contain-project", owner).await;
    let session = login(&app, "contain-owner@example.test").await;
    let service = ArtifactService::new(app.pool.clone(), app.state.artifact_store().clone());
    let policy = CleanupPolicy::from_config(&app.config);
    let active_id = upload_png(&app, project, &session, "active.png").await;
    let active_uuid = Uuid::parse_str(&active_id).unwrap();
    let (active_key,): (String,) =
        sqlx::query_as("SELECT storage_key FROM artifacts WHERE id = $1")
            .bind(active_uuid)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let active_path = app.artifact_root.join(&active_key);
    assert!(active_path.is_file());

    // Canary outside the canonical root must never be deleted or modified.
    let canary_dir = std::env::temp_dir().join(format!("atrium-p401-canary-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&canary_dir).expect("canary dir");
    let canary = canary_dir.join("canary.txt");
    std::fs::write(&canary, b"do-not-delete").expect("canary file");

    // Orphan blob under the canonical root (valid layout, no metadata row) and stale temp files.
    let orphan_bytes = b"orphaned-blob-content";
    let orphan_hex = sha256_hex(orphan_bytes);
    let orphan_dir = app
        .artifact_root
        .join("sha256")
        .join(&orphan_hex[0..2])
        .join(&orphan_hex[2..4]);
    std::fs::create_dir_all(&orphan_dir).expect("orphan dir");
    let orphan_path = orphan_dir.join(&orphan_hex);
    std::fs::write(&orphan_path, orphan_bytes).expect("orphan blob");
    let temp_dir = app.artifact_root.join(".tmp");
    std::fs::create_dir_all(&temp_dir).expect("temp dir");
    let stale_temp = temp_dir.join("upload-stale");
    std::fs::write(&stale_temp, b"stale").expect("stale temp");
    let legacy_temp = app.artifact_root.join("sha256").join("aa").join("bb");
    std::fs::create_dir_all(&legacy_temp).expect("legacy temp dir");
    let legacy_temp_file = legacy_temp.join(".upload-stale");
    std::fs::write(&legacy_temp_file, b"stale").expect("legacy temp");

    let report = service
        .cleanup(
            OffsetDateTime::now_utc() + Duration::seconds(1),
            policy,
            ArtifactActor::System,
            None,
        )
        .await
        .expect("cleanup");
    assert_eq!(report.orphan_blobs_removed, 1);
    assert_eq!(report.temp_files_removed, 2);
    assert!(!orphan_path.exists());
    assert!(!stale_temp.exists());
    assert!(!legacy_temp_file.exists());
    assert_eq!(std::fs::read(&canary).expect("canary"), b"do-not-delete");
    assert!(active_path.is_file(), "active referenced blob is kept");

    // Malicious symlink replacing a referenced blob: cleanup skips it and leaves the target.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let mut victim_png = png_bytes();
        victim_png.extend_from_slice(b"victim-unique-payload");
        let victim = upload_project_artifact(
            &app,
            &project.to_string(),
            &session.mutation_headers(),
            &[file_part("file", Some("victim.png"), None, &victim_png)],
        )
        .await;
        assert_eq!(victim.status, StatusCode::CREATED, "{}", victim.text);
        let victim = victim.body["id"].as_str().unwrap().to_owned();
        let victim_uuid = Uuid::parse_str(&victim).unwrap();
        let (victim_key,): (String,) =
            sqlx::query_as("SELECT storage_key FROM artifacts WHERE id = $1")
                .bind(victim_uuid)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        let victim_path = app.artifact_root.join(&victim_key);
        std::fs::remove_file(&victim_path).expect("remove original blob");
        symlink(&canary, &victim_path).expect("symlink blob to canary");
        service
            .soft_delete(
                victim_uuid,
                ArtifactActor::System,
                OffsetDateTime::now_utc() - Duration::hours(1),
                None,
            )
            .await
            .expect("soft delete victim");
        let symlink_report = service
            .cleanup(
                OffsetDateTime::now_utc() + Duration::seconds(2),
                policy,
                ArtifactActor::System,
                None,
            )
            .await
            .expect("cleanup symlink");
        assert_eq!(symlink_report.unsafe_paths_skipped, 1);
        assert_eq!(
            std::fs::read(&canary).expect("canary"),
            b"do-not-delete",
            "symlink target outside root must survive cleanup"
        );
        assert!(victim_path.symlink_metadata().is_ok());
    }

    let audit_metadata: Vec<String> = sqlx::query_scalar(
        "SELECT metadata::text FROM audit_events WHERE action = 'artifact.cleanup'",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    for metadata in audit_metadata {
        assert!(!metadata.contains(&app.artifact_root.to_string_lossy().to_string()));
        assert!(!metadata.contains(&orphan_hex));
        assert!(!metadata.contains("canary"));
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&canary_dir);
    db.cleanup().await.expect("cleanup");
}
