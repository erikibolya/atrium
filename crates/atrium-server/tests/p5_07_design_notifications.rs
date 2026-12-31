//! Design render completion and the creator's account stream share one commit.
#[path = "p2_07_support/mod.rs"]
mod p207;
#[path = "p4_06_support/mod.rs"]
mod p406;
#[path = "p4_07_support/mod.rs"]
mod p407;
mod support;

use axum::http::{Method, StatusCode};
use p207::TestApp;
use serde_json::{Value, json};
use uuid::Uuid;

async fn pending_render(
    app: &TestApp,
    creator: &p207::Session,
    manager: Uuid,
    project: Uuid,
) -> (Uuid, String, Uuid, Value, Value) {
    let study = p406::create_study(
        app,
        creator,
        project,
        "Private study title",
        Some("Private design brief"),
    )
    .await;
    assert_eq!(study.status, StatusCode::OK, "{}", study.text);
    let id = Uuid::parse_str(study.body["id"].as_str().unwrap()).unwrap();
    let request = p406::render_request(
        vec![p406::sample_variant("desktop", "Desktop 1440", 1440, 900)],
        "dev",
    );
    let render = p406::request_render(
        app,
        creator.mutation_headers(),
        project,
        id,
        &request,
        Some("manual-render"),
    )
    .await;
    assert_eq!(render.status, StatusCode::OK, "{}", render.text);
    let token = p407::worker_token(app, manager, project).await;
    let worker = p406::register_design_worker(app, &token).await;
    let command = p406::claim_design_render(app, &token, worker).await;
    assert_eq!(command["kind"], "design.render");
    let result = p407::upload_rebuild(
        app,
        &token,
        &command,
        b"<!doctype html><html><body>Private preview</body></html>",
        &p207::png_bytes(),
        &[],
    )
    .await;
    (id, token, worker, command, result)
}

async fn counts(app: &TestApp) -> (i64, i64, i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM notifications),
                (SELECT count(*) FROM events WHERE type='notification.created'),
                (SELECT count(*) FROM design_studies WHERE status='awaiting_decision'),
                (SELECT count(*) FROM design_variants)",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn render_notifies_only_creator_and_replays_once_after_rollback() {
    let Some(db) = support::db::migrated_test_db_or_skip("design_notification_rollback").await
    else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, creator, _, _, _, project, _, _, _, session, _, _) =
        p406::seed_design_project(&app).await;
    let (study, token, worker, command, result) =
        pending_render(&app, &session, manager, project).await;
    let finish = || {
        p406::send_command_result(
            &app,
            &token,
            worker,
            &command,
            "succeeded",
            Some(result.clone()),
            None,
        )
    };
    assert_eq!(counts(&app).await, (0, 0, 0, 0));
    sqlx::query("ALTER TABLE events ADD CONSTRAINT reject_notification CHECK (type <> 'notification.created')")
        .execute(&app.pool).await.unwrap();
    let failed = finish().await;
    assert!(failed.status.is_server_error(), "{}", failed.text);
    assert_eq!(counts(&app).await, (0, 0, 0, 0));
    sqlx::query("ALTER TABLE events DROP CONSTRAINT reject_notification")
        .execute(&app.pool)
        .await
        .unwrap();
    for _ in 0..2 {
        let response = finish().await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(counts(&app).await, (1, 1, 1, 1));
    }
    let list = p207::send_json(
        &app,
        Method::GET,
        "/api/v1/me/notifications",
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK);
    let item = &list.body["items"][0];
    assert_eq!(item["kind"], "design_decision_pending");
    assert_eq!(item["project_id"], json!(project));
    assert_eq!(item["title"], "Design decision pending");
    assert_eq!(item["summary"], "Review the new variants in Design Studio.");
    let (id, payload, key, round): (Uuid, Value, String, Uuid) = sqlx::query_as(
        "SELECT n.id,n.payload,n.dedupe_key,r.id FROM notifications n CROSS JOIN design_rounds r
         WHERE n.account_id=$1 AND n.project_id=$2 AND r.study_id=$3 AND n.read_at IS NULL
         AND n.round_id IS NULL AND n.task_id IS NULL AND n.run_id IS NULL AND n.capture_id IS NULL",
    ).bind(creator).bind(project).bind(study).fetch_one(&app.pool).await.unwrap();
    assert_eq!(key, format!("design_decision_pending:{study}:{round}"));
    assert_eq!(
        payload,
        json!({"kind":"design_decision_pending","project_id":project})
    );
    let event: Value = sqlx::query_scalar("SELECT payload FROM events WHERE type='notification.created' AND stream_id=$1 AND project_id IS NULL")
        .bind(format!("account:{creator}")).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        event,
        json!({"notification_id":id,"account_id":creator,"kind":"design_decision_pending","project_id":project})
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn render_rechecks_creator_rights_after_claim() {
    for (name, change) in [
        (
            "downgraded",
            "UPDATE project_memberships SET role='viewer' WHERE account_id=$1",
        ),
        (
            "removed",
            "DELETE FROM project_memberships WHERE account_id=$1",
        ),
        (
            "disabled",
            "UPDATE accounts SET status='disabled' WHERE id=$1",
        ),
    ] {
        let Some(db) = support::db::migrated_test_db_or_skip(name).await else {
            return;
        };
        let app = TestApp::new(&db, 1024 * 1024);
        let (_, manager, creator, _, _, _, project, _, _, _, session, _, _) =
            p406::seed_design_project(&app).await;
        let (_, token, worker, command, result) =
            pending_render(&app, &session, manager, project).await;
        assert_eq!(
            sqlx::query(change)
                .bind(creator)
                .execute(&app.pool)
                .await
                .unwrap()
                .rows_affected(),
            1
        );
        let response = p406::send_command_result(
            &app,
            &token,
            worker,
            &command,
            "succeeded",
            Some(result),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(counts(&app).await, (0, 0, 1, 1), "{name}");
        db.cleanup().await.unwrap();
    }
}
