//! Opt-in browser regression: lose the committed response, then check the receipt from Hub.
mod p7_03_support;
#[path = "support/studio_browser.rs"]
mod studio_browser;
mod support;

use p7_03_support::{TestApp, add_membership, dt, login, seed_account, seed_project};
use std::{path::Path, time::Duration};
use support::db::migrated_test_db_or_skip;
use tokio::process::Command;
use uuid::Uuid;

async fn run_browser(app: &TestApp, cookie: &str, project: Uuid, team: Uuid) -> bool {
    let desktop = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop");
    let build = Command::new("npm")
        .current_dir(&desktop)
        .args(["run", "build:studio-test"])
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
                "--config=tests/hub-live/playwright.config.ts",
            ])
            .env("HUB_TEST_URL", origin)
            .env("HUB_PROJECT", project.to_string())
            .env("HUB_TEAM", team.to_string())
            .kill_on_drop(true)
            .status(),
    )
    .await;
    server.abort();
    result.expect("Hub browser timeout").unwrap().success()
}

async fn assert_saved(app: &TestApp, project: Uuid, author: Uuid, team: Uuid) {
    let tasks: Vec<(Uuid, String, String, Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, title, status::text, team_id, created_by FROM tasks
         WHERE project_id=$1 ORDER BY title",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(tasks.len(), 2);
    for ((_, title, status, target, creator), expected) in tasks
        .iter()
        .zip([("Invoice export", "backlog"), ("Kontrola faktury", "ready")])
    {
        assert_eq!((title.as_str(), status.as_str()), expected);
        assert_eq!((*target, *creator), (team, author));
    }
    let files: Vec<(Uuid, String, String)> =
        sqlx::query_as("SELECT task_id, filename, storage_key FROM artifacts WHERE project_id=$1")
            .bind(project)
            .fetch_all(&app.pool)
            .await
            .unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].0, tasks[1].0);
    assert_eq!(files[0].1, "brief.txt");
    assert_eq!(
        std::fs::read(app.artifact_root.join(&files[0].2)).unwrap(),
        b"brief"
    );
    assert_eq!(
        app.state
            .artifact_store()
            .scan_stored_blobs()
            .unwrap()
            .len(),
        1
    );
    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM worker_commands WHERE project_id=$1),
                (SELECT count(*) FROM budget_reservations WHERE project_id=$1),
                (SELECT count(*) FROM events WHERE project_id=$1 AND type='task.created'),
                (SELECT count(*) FROM audit_events WHERE project_id=$1 AND action='task.created')",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(counts, (1, 1, 2, 2));
}

#[tokio::test]
#[ignore = "requires PostgreSQL 17, desktop dependencies and Playwright Chromium"]
async fn hub_checks_committed_backlog_and_intake_after_response_loss() {
    let db = migrated_test_db_or_skip("hub_submission_browser")
        .await
        .expect("requires test PostgreSQL");
    let app = TestApp::new(&db, dt("2026-12-16T12:00:00.000Z"));
    let email = "author@example.test";
    let author = seed_account(&app.pool, email, "member").await;
    let project = seed_project(&app.pool, "billing", "Billing", author).await;
    add_membership(&app.pool, project, author, "manager", author).await;
    let team = Uuid::now_v7();
    sqlx::query("INSERT INTO teams(id,project_id,name,slug) VALUES($1,$2,'Remote','remote')")
        .bind(team)
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let session = login(&app, email).await;
    let passed = run_browser(&app, &session.cookie, project, team).await;
    if passed {
        assert_saved(&app, project, author, team).await;
    }
    db.cleanup().await.unwrap();
    assert!(passed, "Hub Playwright scenario failed");
}
