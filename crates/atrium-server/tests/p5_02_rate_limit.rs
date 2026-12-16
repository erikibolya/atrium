//! P5-02 upload rate limiting test (dedicated process so the per-process visual config can set
//! a small upload limit).

#![allow(clippy::similar_names)]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
#[path = "support/mod.rs"]
mod support;

use atrium_core::visual::VisualCaps;
use axum::http::StatusCode;

use p2_07_support::{login, seed_account, seed_project};
use p5_support::*;
use support::db::migrated_test_db_or_skip;

#[tokio::test]
async fn upload_rate_limit_rejects_excess_uploads_with_retry_after() {
    let Some(db) =
        migrated_test_db_or_skip("upload_rate_limit_rejects_excess_uploads_with_retry_after").await
    else {
        return;
    };
    let app = app_for(&db, VisualCaps::default(), 2);
    let owner = seed_account(&app.pool, "rate-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p5-rate", owner).await;
    let session = login(&app, "rate-owner@example.test").await;
    let shot = png_bytes(320, 200, 0);
    let meta = screenshot_metadata(320, 200, vec![annotation_rect(0.1, 0.1, 0.2, 0.2, None)]);
    for index in 0..2 {
        let response = upload_capture(
            &app,
            project,
            &session.mutation_headers(),
            &meta,
            Some(&shot),
            None,
            None,
            &format!("rate-{index}.png"),
            Some("image/png"),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    let response = upload_capture(
        &app,
        project,
        &session.mutation_headers(),
        &meta,
        Some(&shot),
        None,
        None,
        "rate-3.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(
        response.body["error"]["details"]["retry_after_ms"]
            .as_u64()
            .is_some()
    );
    assert!(response.header("retry-after").is_some());
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 2);
    db.cleanup().await.expect("cleanup");
}
