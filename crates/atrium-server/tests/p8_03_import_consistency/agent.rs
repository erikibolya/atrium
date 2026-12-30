use super::*;

#[tokio::test]
async fn agent_history_preserves_status_and_replays_v1() {
    let _guard = IMPORT.lock().await;
    for old in [false, true] {
        let name = if old {
            "p803_agent_old"
        } else {
            "p803_agent_status"
        };
        let Some(db) = migrated_test_db_or_skip(name).await else {
            return;
        };
        let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
        seed_account(&app.pool, "owner@example.test", "owner").await;
        let session = login(&app, "owner@example.test").await;
        mapped_accounts(&app).await;
        let mut bundle = Bundle::new("agentatrium");
        if old {
            for t in bundle.payload["tasks"].as_array_mut().unwrap() {
                t.as_object_mut().unwrap().remove("legacy_status");
            }
        } else {
            for value in [json!("done"), json!("unknown"), json!("Ready"), Value::Null] {
                bundle
                    .post(&app, session.mutation_headers(), "dry_run", |_, p| {
                        let task = p["tasks"]
                            .as_array_mut()
                            .unwrap()
                            .iter_mut()
                            .find(|t| t["legacy_id"] == "task-child-2")
                            .unwrap();
                        task["legacy_status"] = value;
                    })
                    .await
                    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
            }
            bundle
                .post(&app, session.mutation_headers(), "dry_run", |plan, p| {
                    // Isolate duplicate identity validation from the new optional field.
                    for task in p["tasks"].as_array_mut().unwrap() {
                        task.as_object_mut().unwrap().remove("legacy_status");
                    }
                    plan["counts"]["source"]["accounts"] = json!(5);
                    plan["counts"]["import"]["accounts"]["mapped"] = json!(3);
                    let mut extra = p["accounts"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|a| a["status"] == "mapped")
                        .unwrap()
                        .clone();
                    extra["legacy_id"] = json!("another");
                    extra["legacy_dedupe_key"] = json!("agentatrium:account:another");
                    p["accounts"].as_array_mut().unwrap().push(extra);
                })
                .await
                .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        }
        for replay in [false, true] {
            let response = bundle
                .commit(&app, session.mutation_headers(), |_, _| {})
                .await;
            assert_eq!(response.status, StatusCode::OK, "{}", response.text);
            assert_eq!(response.body["replayed"], replay);
        }
        let rows: Vec<(String, Option<String>, String)> = sqlx::query_as(
            "SELECT h.record->>'legacy_id',h.record->>'legacy_status',t.status
             FROM legacy_import_history h JOIN tasks t ON t.id=h.atrium_id
             WHERE t.queue_epoch=0 ORDER BY 1",
        )
        .fetch_all(&app.pool)
        .await
        .unwrap();
        let expected = [
            ("task-archived", "cancelled", "cancelled"),
            ("task-audit", "backlog", "backlog"),
            ("task-child-1", "done", "done"),
            ("task-child-2", "ready", "backlog"),
            ("task-goal", "running", "backlog"),
        ];
        assert_eq!(rows.len(), expected.len());
        for ((id, history, status), (key, original, projected)) in rows.iter().zip(expected) {
            assert_eq!(id, key);
            assert_eq!(history.as_deref(), (!old).then_some(original));
            assert_eq!(status, projected);
        }
        let runs: i64 = sqlx::query_scalar("SELECT count(*) FROM runs")
            .fetch_one(&app.pool)
            .await
            .unwrap();
        assert_eq!(runs, 0);
        db.cleanup().await.unwrap();
    }
}
