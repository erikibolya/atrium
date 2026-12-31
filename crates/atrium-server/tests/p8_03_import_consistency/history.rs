use super::*;

async fn reject_corruption(name: &str, change: &'static str) {
    let _guard = IMPORT.lock().await;
    let Some(db) = migrated_test_db_or_skip(name).await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    mapped_accounts(&app).await;
    let bundle = Bundle::new("agentatrium");
    let first = bundle
        .commit(&app, session.mutation_headers(), |_, _| {})
        .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let id = bundle.payload["runs"][0]["id"].as_str().unwrap();
    let result = sqlx::query(change)
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(result.rows_affected(), 1);
    let snapshot = || {
        sqlx::query_scalar::<_, Value>(
            "SELECT jsonb_build_array(to_jsonb(b),to_jsonb(m),to_jsonb(h)) FROM legacy_id_map m
             JOIN legacy_import_batches b USING(plan_sha256)
             LEFT JOIN legacy_import_history h USING(atrium_id) WHERE m.atrium_id=$1::uuid",
        )
        .bind(id)
        .fetch_one(&app.pool)
    };
    let damaged = snapshot().await.unwrap();
    let mut responses = Vec::new();
    for mode in ["dry_run", "commit"] {
        responses.push(
            bundle
                .post(&app, session.mutation_headers(), mode, |_, _| {})
                .await,
        );
        assert_eq!(snapshot().await.unwrap(), damaged);
    }
    db.cleanup().await.unwrap();
    assert_eq!(
        [responses[0].status, responses[1].status],
        [StatusCode::CONFLICT; 2]
    );
    for response in responses {
        assert!(!response.text.contains("private-batch-marker"));
        response.assert_error(StatusCode::CONFLICT, "conflict");
    }
}

#[tokio::test]
async fn replay_rejects_changed_batch_counts() {
    reject_corruption(
        "p803_changed_counts",
        "UPDATE legacy_import_batches b SET counts=jsonb_set(counts,'{accounts,mapped}','999')
         FROM legacy_id_map m WHERE b.plan_sha256=m.plan_sha256 AND m.atrium_id=$1::uuid",
    )
    .await;
}

#[tokio::test]
async fn replay_rejects_extra_batch_counts() {
    reject_corruption(
        "p803_extra_counts",
        "UPDATE legacy_import_batches b SET counts=counts || '{\"private-batch-marker\":1}'::jsonb
         FROM legacy_id_map m WHERE b.plan_sha256=m.plan_sha256 AND m.atrium_id=$1::uuid",
    )
    .await;
}

#[tokio::test]
async fn replay_rejects_missing_run_history() {
    reject_corruption(
        "p803_missing_run",
        "DELETE FROM legacy_import_history WHERE atrium_id=$1::uuid",
    )
    .await;
}

#[tokio::test]
async fn replay_rejects_changed_run_history() {
    reject_corruption(
        "p803_changed_run",
        "UPDATE legacy_import_history SET record=record-'tokens' WHERE atrium_id=$1::uuid",
    )
    .await;
}

#[tokio::test]
async fn replay_rejects_misbound_project() {
    reject_corruption(
        "p803_wrong_project",
        "UPDATE legacy_import_history h SET project_id=(
            SELECT atrium_id FROM legacy_id_map
            WHERE entity_kind='project' AND atrium_id<>h.project_id LIMIT 1
        ) WHERE h.atrium_id=$1::uuid",
    )
    .await;
}

#[tokio::test]
async fn replay_rejects_misbound_identity() {
    reject_corruption(
        "p803_wrong_identity",
        "UPDATE legacy_id_map SET legacy_id='different-run' WHERE atrium_id=$1::uuid",
    )
    .await;
}
