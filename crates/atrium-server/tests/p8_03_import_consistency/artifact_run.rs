use super::*;

#[tokio::test]
async fn run_only_artifact_uses_the_visible_archived_task() {
    let _guard = IMPORT.lock().await;
    let Some(db) = migrated_test_db_or_skip("p803_run_only").await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    mapped_accounts(&app).await;
    let mut bundle = Bundle::new("agentatrium");
    let run = bundle.payload["runs"][0].clone();
    let log = bundle.payload["artifacts"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|a| a["run_id"] == run["id"])
        .unwrap();
    let artifact = log["id"].clone();
    assert_eq!(
        log.as_object_mut().unwrap().remove("task_id").as_ref(),
        Some(&run["task_id"])
    );
    bundle.manifest["artifacts"] = bundle.payload["artifacts"].clone();
    bundle.plan["outputs"]["artifact_manifest_sha256"] = json!(content_sha256(
        format!("{:#}\n", bundle.manifest).as_bytes()
    ));
    let first = bundle
        .commit(&app, session.mutation_headers(), |_, _| {})
        .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let path = format!(
        "/api/v1/ops/exports/projects/{}",
        run["project_id"].as_str().unwrap()
    );
    let reference = async || {
        let response = send(&app, Method::GET, &path, session.read_headers(), None).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["files"]["artifact_refs.jsonl"]
            .as_str()
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .find(|row| row["artifact_id"] == artifact)
    };
    let row = reference().await.unwrap();
    assert_eq!(row["task_id"], run["task_id"]);
    assert_eq!(row["legacy_run_id"], run["id"]);
    assert_eq!(row["run_id"], Value::Null);
    assert_eq!(
        count(&app, "SELECT count(*) FROM artifacts WHERE kind='verify_log' AND task_id IS NULL AND run_id IS NULL").await,
        1
    );
    sqlx::query("UPDATE tasks SET deleted_at=now() WHERE id::text=$1")
        .bind(run["task_id"].as_str().unwrap())
        .execute(&app.pool)
        .await
        .unwrap();
    assert!(reference().await.is_none());
    db.cleanup().await.unwrap();
}
