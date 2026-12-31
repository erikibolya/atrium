use super::*;

async fn reject_invalid(source: &str, edit: fn(&mut Value)) {
    let _guard = IMPORT.lock().await;
    let Some(db) = migrated_test_db_or_skip(&format!("p803_invalid_{source}")).await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    mapped_accounts(&app).await;
    let mut bundle = Bundle::new(source);
    edit(&mut bundle.payload);
    let mut statuses = Vec::new();
    for mode in ["dry_run", "commit"] {
        let response = bundle
            .post(&app, session.mutation_headers(), mode, |_, _| {})
            .await;
        statuses.push(response.status);
    }
    let batches = count(&app, "SELECT count(*) FROM legacy_import_batches").await;
    db.cleanup().await.unwrap();
    assert_eq!(statuses, [StatusCode::UNPROCESSABLE_ENTITY; 2]);
    assert_eq!(batches, 0);
}

#[tokio::test]
async fn mapped_owner_cannot_be_a_viewer() {
    reject_invalid("agentatrium", |p| {
        let owner = p["memberships"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|m| {
                m["legacy_project_id"] == "proj-main" && m["legacy_account_id"] == "acct-erik"
            })
            .unwrap();
        assert_eq!(owner["role"], "manager");
        owner["role"] = json!("viewer");
    })
    .await;
}

#[tokio::test]
async fn submission_cannot_precede_capture() {
    reject_invalid("redline", |p| {
        let task = p["rounds"][0]["task_id"].clone();
        let early = json!("2026-01-01T00:00:00.000Z");
        p["rounds"][0]["created_at"] = early.clone();
        let row = p["tasks"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|t| t["id"] == task)
            .unwrap();
        row["legacy_updated_at"] = early;
    })
    .await;
}

async fn reject_drift(name: &str, source: &str, change: &'static str, snapshot: &'static str) {
    let _guard = IMPORT.lock().await;
    let Some(db) = migrated_test_db_or_skip(name).await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    mapped_accounts(&app).await;
    let bundle = Bundle::new(source);
    let first = bundle
        .commit(&app, session.mutation_headers(), |_, _| {})
        .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let read = || sqlx::query_scalar::<_, Value>(snapshot).fetch_one(&app.pool);
    let before = read().await.unwrap();
    // Simulate historical bad rows in this disposable database only.
    sqlx::raw_sql(change).execute(&app.pool).await.unwrap();
    let damaged = read().await.unwrap();
    assert_ne!(before, damaged);
    let mut responses = Vec::new();
    for mode in ["dry_run", "commit"] {
        responses.push(
            bundle
                .post(&app, session.mutation_headers(), mode, |_, _| {})
                .await,
        );
        assert_eq!(read().await.unwrap(), damaged);
    }
    let audits = count(
        &app,
        "SELECT count(*) FROM audit_events WHERE action='ops.legacy_import'",
    )
    .await;
    db.cleanup().await.unwrap();
    for response in responses {
        response.assert_error(StatusCode::CONFLICT, "conflict");
    }
    assert_eq!(audits, 1);
}

#[tokio::test]
async fn replay_rejects_changed_owner_role() {
    reject_drift(
        "p803_role",
        "agentatrium",
        "UPDATE project_memberships SET role='viewer'
         WHERE account_id=(SELECT id FROM accounts WHERE email='erik@example.test')",
        "SELECT jsonb_agg(to_jsonb(m) ORDER BY project_id,account_id) FROM project_memberships m",
    )
    .await;
}

#[tokio::test]
async fn replay_rejects_changed_capture_submission() {
    reject_drift(
        "p803_capture_time",
        "redline",
        "ALTER TABLE visual_captures DISABLE TRIGGER visual_captures_forbid_update;
         UPDATE visual_captures SET submitted_at=created_at+interval '1 second';
         ALTER TABLE visual_captures ENABLE TRIGGER visual_captures_forbid_update",
        "SELECT jsonb_agg(to_jsonb(c) ORDER BY id) FROM visual_captures c",
    )
    .await;
}

#[tokio::test]
async fn replay_rejects_changed_round_submission() {
    reject_drift(
        "p803_round_time",
        "redline",
        "ALTER TABLE visual_rounds DISABLE TRIGGER visual_rounds_forbid_update;
         UPDATE visual_rounds SET submitted_at=created_at+interval '1 second';
         ALTER TABLE visual_rounds ENABLE TRIGGER visual_rounds_forbid_update",
        "SELECT jsonb_agg(to_jsonb(r) ORDER BY id) FROM visual_rounds r",
    )
    .await;
}
