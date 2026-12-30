//! Run via `node apps/ops/tests/e2e/server.mjs` after building Ops.

mod p7_02_support;
mod support;

use std::{env, fs, path::Path, time::Duration};

use p7_02_support::{PASSWORD, TestApp, seed_account};
use support::db::TestDatabase;
use time::OffsetDateTime;
use tokio::{net::TcpListener, process::Command, time::timeout};

#[tokio::test]
#[ignore = "requires built Ops, desktop Playwright, Chromium and PostgreSQL 17"]
async fn ops_browser() {
    assert!(env::var("TEST_DATABASE_URL").is_ok_and(|url| !url.trim().is_empty()));
    let db = TestDatabase::create_migrated().await.unwrap();
    let version: i32 = sqlx::query_scalar("SELECT current_setting('server_version_num')::int")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(version / 10_000, 17);
    let app = TestApp::new(&db, OffsetDateTime::now_utc(), None);
    seed_account(&app.pool, "owner@ops.test", "owner").await;

    let ops = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/ops");
    let dist = ops.join("dist");
    fs::copy(dist.join("index.html"), app.ui_dir.join("index.html")).unwrap();
    let assets = app.ui_dir.join("assets");
    fs::create_dir(&assets).unwrap();
    for file in fs::read_dir(dist.join("assets")).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), assets.join(file.file_name())).unwrap();
    }

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = app.router.clone();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let result = timeout(
        Duration::from_secs(120),
        Command::new("node")
            .arg(ops.join("tests/e2e/server-browser.mjs"))
            .arg(port.to_string())
            .arg(&assets)
            .env_remove("DATABASE_URL")
            .env_remove("TEST_DATABASE_URL")
            .env("OPS_FIXTURE_PASSWORD", PASSWORD)
            .kill_on_drop(true)
            .status(),
    )
    .await;
    server.abort();
    let _ = server.await;
    drop(app);
    db.cleanup().await.unwrap();
    assert!(result.expect("browser timeout").unwrap().success());
}
