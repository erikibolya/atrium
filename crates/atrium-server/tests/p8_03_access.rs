//! Both directions of history transfer require a single, unrestricted operator.
mod p7_03_support;
mod support;

use axum::http::{Method, StatusCode, header};
use p7_03_support::{TestApp, bearer_headers, create_pat, login, seed_account, seed_project, send};
use support::db::{during_write, migrated_test_db_or_skip};

#[tokio::test]
async fn reject_ambiguous_credentials_before_consuming_any_input() {
    let Some(db) = migrated_test_db_or_skip("p803_ambiguous").await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let (pat, _) = create_pat(&app.pool, owner, &[], &["ops:admin"], false, "transfer").await;
    let mut both = session.mutation_headers();
    both.extend(bearer_headers(&pat));
    let mut two_tokens = bearer_headers(&pat);
    two_tokens.append(
        header::AUTHORIZATION,
        bearer_headers(&pat)["authorization"].clone(),
    );
    let mut two_sessions = session.mutation_headers();
    two_sessions.append(header::COOKIE, session.read_headers()["cookie"].clone());
    for headers in [both, two_tokens, two_sessions] {
        let response = send(&app, Method::POST, "/api/v1/ops/imports", headers, None).await;
        assert_eq!(response.status, StatusCode::FORBIDDEN);
        assert!(!response.text.contains(&pat));
    }
    let events: Vec<String> = sqlx::query_scalar(
        "SELECT metadata::text FROM audit_events WHERE action='ops.legacy_import' AND outcome='denied'",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(events.len(), 3);
    assert!(
        events
            .iter()
            .all(|text| !text.contains(&pat) && !text.contains(&session.cookie))
    );
    assert_eq!(app.state.artifact_store().count_temp_files().unwrap(), 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn token_policy_gates_bulk_reads_and_rechecks_after_snapshot() {
    let Some(db) = migrated_test_db_or_skip("p803_snapshot").await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "alpha", "Private history", owner).await;
    let path = format!("/api/v1/ops/exports/projects/{project}");
    for (scope, readonly, projects) in [
        ("ops:action", true, vec![]),
        ("ops:admin", false, vec![project]),
        ("ops:read", false, vec![]),
    ] {
        let (pat, _) = create_pat(&app.pool, owner, &projects, &[scope], readonly, "limited").await;
        for (method, uri) in [
            (Method::GET, path.as_str()),
            (Method::POST, "/api/v1/ops/imports"),
        ] {
            let response = send(&app, method, uri, bearer_headers(&pat), None).await;
            assert_eq!(response.status, StatusCode::FORBIDDEN);
            assert!(!response.text.contains("Private history"));
        }
    }
    let denied: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action='token.authorization_denied' AND outcome='denied'",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(denied, 6);
    let (pat, id) = create_pat(&app.pool, owner, &[], &["ops:action"], false, "export").await;
    let result = during_write(
        &app.pool,
        "audit_events",
        send(&app, Method::GET, &path, bearer_headers(&pat), None),
        async {
            sqlx::query("UPDATE personal_access_tokens SET revoked_at=now() WHERE id=$1")
                .bind(id)
                .execute(&app.pool)
                .await
                .unwrap();
        },
    )
    .await;
    assert_eq!(result.status, StatusCode::UNAUTHORIZED);
    assert!(!result.text.contains("Private history"));
    let outcomes: Vec<String> = sqlx::query_scalar(
        "SELECT outcome FROM audit_events WHERE action='migration.export_project'",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(outcomes, ["failure"]);
    db.cleanup().await.unwrap();
}
