//! Chromium → desktop Brief → Axum → PostgreSQL and the real capture store.
mod p2_07_support;
mod p5_02_support;
#[path = "support/studio_browser.rs"]
mod studio_browser;
mod support;

use axum::http::{Method, StatusCode};
use p2_07_support::{TestApp, add_membership, login, seed_account, seed_project, send_json};
use p5_02_support::{default_app, screenshot_metadata, upload_capture};
use serde_json::json;
use std::{path::Path, time::Duration};
use support::db::migrated_test_db_or_skip;
use tokio::process::Command;
use uuid::Uuid;

fn gradient() -> Vec<u8> {
    let pixels: Vec<u8> = (0..90)
        .flat_map(|y| (0..160).flat_map(move |x| [x, y, 32]))
        .collect();
    let mut bytes = vec![];
    let mut encoder = png::Encoder::new(&mut bytes, 160, 90);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    bytes
}

async fn run_browser(
    app: &TestApp,
    cookie: &str,
    project: Uuid,
    capture: Uuid,
    knowledge: Uuid,
) -> bool {
    let desktop = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop");
    let build = Command::new("node")
        .current_dir(&desktop)
        .args([
            "node_modules/vite/bin/vite.js",
            "build",
            "--config=tests/brief-live/vite.config.ts",
        ])
        .status()
        .await
        .unwrap();
    assert!(build.success());
    let (listener, router, _) = studio_browser::bind(app.router.clone(), cookie).await;
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let result = tokio::time::timeout(
        Duration::from_secs(120),
        Command::new("node")
            .current_dir(desktop)
            .args([
                "node_modules/@playwright/test/cli.js",
                "test",
                "--config=tests/brief-live/playwright.config.ts",
            ])
            .env("BRIEF_TEST_URL", origin)
            .env("BRIEF_PROJECT", project.to_string())
            .env("BRIEF_CAPTURE", capture.to_string())
            .env("BRIEF_KNOWLEDGE", knowledge.to_string())
            .kill_on_drop(true)
            .status(),
    )
    .await;
    server.abort();
    result.expect("Brief browser timeout").unwrap().success()
}

async fn assert_saved(app: &TestApp, project: Uuid, actor: Uuid, capture: Uuid, knowledge: Uuid) {
    let (brief, key): (Uuid, String) = sqlx::query_as(
        "SELECT b.id, a.storage_key FROM brief_documents b
         JOIN brief_revisions r ON r.brief_id=b.id AND r.revision=b.approved_revision
         JOIN brief_links c ON c.brief_id=b.id AND c.revision=r.revision AND c.kind='capture'
         JOIN visual_captures v ON v.id=c.target_id
         JOIN artifacts a ON a.id=v.media_artifact_id
         JOIN brief_links k ON k.brief_id=b.id AND k.revision=r.revision AND k.kind='knowledge_document'
         JOIN knowledge_documents d ON d.id=k.target_id
         WHERE b.project_id=$1 AND b.approved_by=$2 AND v.id=$3 AND d.id=$4
           AND b.status='approved' AND b.revision=6 AND r.revision=6
           AND r.status='approved' AND r.title='Checkout totals'
           AND d.status='proposed' AND d.approved_at IS NULL",
    )
    .bind(project)
    .bind(actor)
    .bind(capture)
    .bind(knowledge)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        std::fs::read(app.artifact_root.join(key)).unwrap(),
        gradient()
    );
    let history: Vec<String> =
        sqlx::query_scalar("SELECT action FROM knowledge_document_history WHERE document_id=$1")
            .bind(knowledge)
            .fetch_all(&app.pool)
            .await
            .unwrap();
    assert_eq!(history, ["proposed"]);
    let reviews: Vec<(i64, String, Option<String>, Uuid)> = sqlx::query_as(
        "SELECT revision, action, feedback, actor_account_id FROM brief_reviews
         WHERE brief_id=$1 ORDER BY revision",
    )
    .bind(brief)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    let expected = [
        (2, "submitted", None),
        (3, "changes_requested", Some("Specify totals")),
        (5, "submitted", None),
        (6, "approved", Some("Totals checked")),
    ];
    assert_eq!(reviews.len(), expected.len());
    for ((revision, action, feedback, reviewer), decision) in reviews.iter().zip(expected) {
        assert_eq!((*revision, action.as_str(), feedback.as_deref()), decision);
        assert_eq!(*reviewer, actor);
    }
}

#[tokio::test]
#[ignore = "requires PostgreSQL 17, desktop dependencies and Playwright Chromium"]
async fn brief_reviews_saved_capture_and_preserves_proposed_knowledge() {
    let db = migrated_test_db_or_skip("brief_browser")
        .await
        .expect("requires test PostgreSQL");
    let app = default_app(&db);
    let email = "reviewer@example.test";
    let actor = seed_account(&app.pool, email, "member").await;
    let project = seed_project(&app.pool, "checkout", actor).await;
    add_membership(&app.pool, project, actor, "manager", actor).await;
    let session = login(&app, email).await;
    let proposal = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/proposals"),
        session.mutation_headers(),
        Some(&json!({"scope":"project","title":"Totals rule","body":"Include tax"})),
    )
    .await;
    assert_eq!(proposal.status, StatusCode::OK, "{}", proposal.text);
    assert_eq!(proposal.body["status"], "proposed");
    let knowledge = Uuid::parse_str(proposal.body["id"].as_str().unwrap()).unwrap();
    let upload = upload_capture(
        &app,
        project,
        &session.mutation_headers(),
        &screenshot_metadata(160, 90, vec![]),
        Some(&gradient()),
        None,
        None,
        "checkout.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
    let capture = Uuid::parse_str(upload.body["capture"]["id"].as_str().unwrap()).unwrap();
    let passed = run_browser(&app, &session.cookie, project, capture, knowledge).await;
    if passed {
        assert_saved(&app, project, actor, capture, knowledge).await;
    }
    db.cleanup().await.unwrap();
    assert!(passed, "Brief Playwright scenario failed");
}
