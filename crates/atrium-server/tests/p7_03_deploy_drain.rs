//! Maintenance commands authorize the specific window an operator inspected.
mod p7_03_support;
mod support;

use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use p7_03_support::{
    TestApp, TestResponse, bearer_headers, create_pat, login, seed_account, send, send_json,
};
use serde_json::{Value, json};
use support::db::{during_write, migrated_test_db_or_skip};
use time::OffsetDateTime;

async fn action(app: &TestApp, mut headers: HeaderMap, kind: &str, revision: u64) -> TestResponse {
    headers.insert(
        header::IF_MATCH,
        HeaderValue::from_str(&format!("W/\"{revision}\"")).unwrap(),
    );
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/ops/drain/{kind}"),
        headers,
        Some(&json!({})),
    )
    .await
}

async fn status(app: &TestApp, headers: HeaderMap) -> Value {
    let response = send(app, Method::GET, "/api/v1/ops/drain", headers, None).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body
}

async fn transition_counts(app: &TestApp) -> (i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM events WHERE type LIKE 'supervisor.deploy_drain_%'),
                (SELECT count(*) FROM audit_events WHERE action LIKE 'supervisor.deploy_drain_%')",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_delayed_confirmation_cannot_change_another_maintenance_window() {
    let Some(db) = migrated_test_db_or_skip("p703_deploy_revision").await else {
        return;
    };
    let app = TestApp::new(&db, OffsetDateTime::now_utc());
    seed_account(&app.pool, "ops@example.test", "owner").await;
    let ops = login(&app, "ops@example.test").await;
    let post =
        async |kind: &str, revision| action(&app, ops.mutation_headers(), kind, revision).await;
    let first = post("start", 1).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["revision"], 2);
    assert_eq!(post("resume", 2).await.body["revision"], 3);
    post("start", 1)
        .await
        .assert_error(StatusCode::CONFLICT, "revision_conflict");
    let second = post("start", 3).await;
    assert_eq!(second.body["revision"], 4);
    let before = transition_counts(&app).await;
    for kind in ["wait", "abort", "resume"] {
        post(kind, 2)
            .await
            .assert_error(StatusCode::CONFLICT, "revision_conflict");
        let current = status(&app, ops.read_headers()).await;
        assert_eq!(current["revision"], 4);
        assert_eq!(current["active"], true);
        assert_eq!(transition_counts(&app).await, before);
    }
    let final_state = post("abort", 4).await;
    assert_eq!(final_state.body["active"], false);
    assert_eq!(final_state.body["revision"], 5);
    assert_eq!(transition_counts(&app).await, (before.0 + 1, before.1 + 1));
}

#[tokio::test]
async fn losing_ops_access_before_commit_rolls_back_drain_start_and_resume() {
    let Some(db) = migrated_test_db_or_skip("p703_deploy_auth").await else {
        return;
    };
    let app = TestApp::new(&db, OffsetDateTime::now_utc());
    let pool = &app.pool;
    let owner = seed_account(pool, "ops@example.test", "owner").await;
    let ops = login(&app, "ops@example.test").await;
    let (pat, token) = create_pat(pool, owner, &[], &["ops:action"], false, "maintenance").await;
    let start = during_write(
        pool,
        "audit_events",
        action(&app, bearer_headers(&pat), "start", 1),
        async {
            sqlx::query(
                "UPDATE personal_access_tokens SET revoked_at=now() WHERE id=$1 RETURNING id",
            )
            .bind(token)
            .fetch_one(pool)
            .await
            .unwrap();
        },
    )
    .await;
    start.assert_error(StatusCode::UNAUTHORIZED, "invalid_token");
    assert_eq!(transition_counts(&app).await, (0, 0));
    assert_eq!(status(&app, ops.read_headers()).await["active"], false);
    let begun = action(&app, ops.mutation_headers(), "start", 1).await;
    assert_eq!(begun.status, StatusCode::OK, "{}", begun.text);
    assert_eq!(begun.body["drained"], true);
    let counts = transition_counts(&app).await;
    let release = during_write(
        pool,
        "audit_events",
        action(&app, ops.mutation_headers(), "resume", 2),
        async {
            sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
                .bind(owner)
                .fetch_one(pool)
                .await
                .unwrap();
        },
    )
    .await;
    release.assert_error(StatusCode::UNAUTHORIZED, "session_expired");
    let fresh = login(&app, "ops@example.test").await;
    let current = status(&app, fresh.read_headers()).await;
    assert_eq!(current["active"], true);
    assert_eq!(current["revision"], 2);
    assert_eq!(transition_counts(&app).await, counts);
    assert_eq!(
        action(&app, fresh.mutation_headers(), "resume", 2)
            .await
            .body["active"],
        false
    );
}
