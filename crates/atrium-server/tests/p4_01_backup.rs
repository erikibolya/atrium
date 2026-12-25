//! P4-01 backup verification counts/hash tests and backup notes doc review (temp dirs only; no
//! backup files are committed).

#![allow(clippy::too_many_lines)]

mod p4_01_support;
mod support;

use atrium_server::artifacts::{
    ArtifactActor, ArtifactConfig, ArtifactService, ArtifactStore, CleanupPolicy,
    backup_metadata_digest, backup_scratch_name, sha256_hex, verify_backup,
};
use axum::http::{Method, StatusCode};
use time::OffsetDateTime;
use uuid::Uuid;

use p4_01_support::{
    TestApp, file_part, login, png_bytes, seed_account, seed_project, send_json,
    upload_project_artifact,
};
use support::db::migrated_test_db_or_skip;

#[tokio::test]
async fn artifact_backup_verify_counts_hashes_corruption_orphans_and_restore_drill() {
    let Some(db) = migrated_test_db_or_skip(
        "artifact_backup_verify_counts_hashes_corruption_orphans_and_restore_drill",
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
    let owner = seed_account(&app.pool, "backup-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "backup-project", owner).await;
    let session = login(&app, "backup-owner@example.test").await;
    let png = png_bytes();
    let png_upload = upload_project_artifact(
        &app,
        &project.to_string(),
        &session.mutation_headers(),
        &[file_part("file", Some("backup.png"), None, &png)],
    )
    .await;
    assert_eq!(
        png_upload.status,
        StatusCode::CREATED,
        "{}",
        png_upload.text
    );
    let png_id = png_upload.body["id"].as_str().unwrap().to_owned();
    let text = b"backup text artifact";
    let text_upload = upload_project_artifact(
        &app,
        &project.to_string(),
        &session.mutation_headers(),
        &[file_part("file", Some("backup.txt"), None, text)],
    )
    .await;
    assert_eq!(
        text_upload.status,
        StatusCode::CREATED,
        "{}",
        text_upload.text
    );
    let text_id = text_upload.body["id"].as_str().unwrap().to_owned();
    let text_uuid = Uuid::parse_str(&text_id).unwrap();
    let deleted = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/artifacts/{text_id}"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    let (png_key, png_size): (String, i64) =
        sqlx::query_as("SELECT storage_key, size_bytes FROM artifacts WHERE id = $1")
            .bind(Uuid::parse_str(&png_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let (text_key, text_size): (String, i64) =
        sqlx::query_as("SELECT storage_key, size_bytes FROM artifacts WHERE id = $1")
            .bind(text_uuid)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let store = app.state.artifact_store();
    let baseline = verify_backup(&app.pool, store)
        .await
        .expect("verify baseline");
    assert_eq!(baseline.total_artifacts, 2);
    assert_eq!(baseline.active_artifacts, 1);
    assert_eq!(baseline.soft_deleted_artifacts, 1);
    assert_eq!(baseline.purged_artifacts, 0);
    assert_eq!(
        baseline.total_metadata_bytes,
        u64::try_from(png_size + text_size).unwrap()
    );
    assert_eq!(baseline.referenced_blobs, 2);
    assert_eq!(baseline.verified_blobs, 2);
    assert_eq!(baseline.missing_blobs, 0);
    assert_eq!(baseline.hash_mismatches, 0);
    assert_eq!(baseline.size_mismatches, 0);
    assert_eq!(baseline.unsafe_blobs, 0);
    assert_eq!(baseline.stored_blobs, 2);
    assert_eq!(baseline.stored_bytes, baseline.total_metadata_bytes);
    assert_eq!(baseline.orphan_blobs, 0);
    assert_eq!(baseline.temp_files, 0);
    assert!(baseline.is_healthy());
    let digest_one = backup_metadata_digest(&app.pool).await.expect("digest");
    assert_ne!(digest_one, "");
    assert!(backup_scratch_name().starts_with("atrium-artifact-backup-"));

    // Orphan blob and stale temp file are reported separately and do not break containment.
    let orphan_bytes = b"backup orphan blob";
    let orphan_hex = sha256_hex(orphan_bytes);
    let orphan_dir = app
        .artifact_root
        .join("sha256")
        .join(&orphan_hex[0..2])
        .join(&orphan_hex[2..4]);
    std::fs::create_dir_all(&orphan_dir).unwrap();
    std::fs::write(orphan_dir.join(&orphan_hex), orphan_bytes).unwrap();
    let temp_dir = app.artifact_root.join(".tmp");
    std::fs::create_dir_all(&temp_dir).unwrap();
    std::fs::write(temp_dir.join("upload-wip"), b"partial").unwrap();
    let with_orphan = verify_backup(&app.pool, store)
        .await
        .expect("verify orphan");
    assert_eq!(with_orphan.orphan_blobs, 1);
    assert_eq!(
        with_orphan.orphan_bytes,
        u64::try_from(orphan_bytes.len()).unwrap()
    );
    assert_eq!(with_orphan.temp_files, 1);
    assert_eq!(with_orphan.stored_blobs, 3);
    assert!(with_orphan.is_healthy());

    // Missing referenced blob is reported and unhealthy.
    let png_path = app.artifact_root.join(&png_key);
    let original_png_bytes = std::fs::read(&png_path).unwrap();
    std::fs::remove_file(&png_path).unwrap();
    let missing = verify_backup(&app.pool, store)
        .await
        .expect("verify missing");
    assert_eq!(missing.missing_blobs, 1);
    assert_eq!(missing.verified_blobs, 1);
    assert!(!missing.is_healthy());
    std::fs::write(&png_path, &original_png_bytes).unwrap();

    // Corrupted blob content (same size) is a hash mismatch.
    let text_path = app.artifact_root.join(&text_key);
    let original_text_bytes = std::fs::read(&text_path).unwrap();
    let mut corrupted = original_text_bytes.clone();
    corrupted[0] ^= 0x55;
    std::fs::write(&text_path, &corrupted).unwrap();
    let corrupt = verify_backup(&app.pool, store)
        .await
        .expect("verify corrupt");
    assert_eq!(corrupt.hash_mismatches, 1);
    assert_eq!(corrupt.verified_blobs, 1);
    assert!(!corrupt.is_healthy());
    std::fs::write(&text_path, &original_text_bytes).unwrap();

    // Metadata size mismatch is reported separately.
    sqlx::query("UPDATE artifacts SET size_bytes = size_bytes + 1 WHERE id = $1")
        .bind(Uuid::parse_str(&png_id).unwrap())
        .execute(&app.pool)
        .await
        .unwrap();
    let size_bad = verify_backup(&app.pool, store).await.expect("verify size");
    assert_eq!(size_bad.size_mismatches, 1);
    assert!(!size_bad.is_healthy());
    sqlx::query("UPDATE artifacts SET size_bytes = $2 WHERE id = $1")
        .bind(Uuid::parse_str(&png_id).unwrap())
        .bind(png_size)
        .execute(&app.pool)
        .await
        .unwrap();

    // Cleanup removes the orphan blob and temp file; verification is healthy again.
    let service = ArtifactService::new(app.pool.clone(), app.state.artifact_store().clone());
    let report = service
        .cleanup(
            OffsetDateTime::now_utc(),
            CleanupPolicy::from_config(&app.config),
            ArtifactActor::System,
            None,
        )
        .await
        .expect("cleanup");
    assert_eq!(report.orphan_blobs_removed, 1);
    assert_eq!(report.temp_files_removed, 1);
    assert!(!orphan_dir.join(&orphan_hex).exists());
    let cleaned = verify_backup(&app.pool, store)
        .await
        .expect("verify cleaned");
    assert!(cleaned.is_healthy());
    assert_eq!(cleaned.orphan_blobs, 0);
    assert_eq!(cleaned.temp_files, 0);

    // Restore drill: copy the blob tree to a clean restored root and verify against the same DB.
    let restored_root =
        std::env::temp_dir().join(format!("atrium-p401-restore-{}", Uuid::now_v7()));
    copy_dir_recursive(
        &app.artifact_root.join("sha256"),
        &restored_root.join("sha256"),
    )
    .expect("copy blob tree");
    let restored_store = ArtifactStore::new(ArtifactConfig::new(restored_root.clone(), 4096));
    let restored = verify_backup(&app.pool, &restored_store)
        .await
        .expect("verify restored root");
    assert!(restored.is_healthy());
    assert_eq!(restored.verified_blobs, cleaned.verified_blobs);
    assert_eq!(restored.stored_bytes, cleaned.stored_bytes);
    assert_eq!(restored.hash_mismatches, 0);
    assert_eq!(restored.missing_blobs, 0);
    let _ = std::fs::remove_dir_all(&restored_root);
    let digest_two = backup_metadata_digest(&app.pool).await.expect("digest two");
    assert_eq!(digest_one, digest_two);
    let _ = (session, png, text);

    drop(app);
    db.cleanup().await.expect("cleanup");
}

fn copy_dir_recursive(
    source: &std::path::Path,
    destination: &std::path::Path,
) -> std::io::Result<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let path = entry.path();
        let target = destination.join(entry.file_name());
        let metadata = std::fs::symlink_metadata(&path)?;
        if metadata.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else if metadata.is_file() {
            std::fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

#[test]
fn artifact_backup_doc_documents_snapshot_verify_restore_security_and_config() {
    let doc = include_str!("../src/artifacts/BACKUP.md");
    for needle in [
        "pg_dump",
        "ATRIUM_ARTIFACT_ROOT",
        "verify_backup",
        "sha256",
        "Content-Disposition",
        "X-Content-Type-Options",
        "Cross-Origin-Resource-Policy",
        "encrypted",
        "never commit",
        "cleanup audit",
        "ATRIUM_ARTIFACT_PROJECT_QUOTA_BYTES",
    ] {
        assert!(doc.contains(needle), "BACKUP.md missing {needle}");
    }
    assert!(
        doc.to_ascii_lowercase().contains("restore drill"),
        "BACKUP.md missing restore drill guidance"
    );
    assert!(!doc.contains("atr_pat_"));
    assert!(!doc.contains("atr_agt_"));
    assert!(!doc.to_ascii_lowercase().contains("password="));
    assert!(!doc.contains("BEGIN PRIVATE KEY"));
}
