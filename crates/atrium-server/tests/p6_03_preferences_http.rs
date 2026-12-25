//! P6-03 account preferences/theme sync HTTP integration tests against real PostgreSQL:
//! defaults/ETag/revision/If-Match conflicts, strict validation and caps, CSRF, PAT read-only and
//! writable/agent-token denial, cross-account isolation and secret-free audit metadata.

#![allow(clippy::too_many_lines)]

mod p3_04_support;
mod support;

use axum::http::{HeaderMap, Method, StatusCode, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use p3_04_support::{
    TestApp, bearer_headers, create_agent_token, create_pat, login, seed_account, seed_project,
    send, send_json,
};
use support::db::migrated_test_db_or_skip;

fn custom_theme(id: &str) -> Value {
    json!({
        "schemaVersion": 1,
        "id": id,
        "name": "Ocean Breeze",
        "description": "UNIQUE_THEME_DESCRIPTION_MARKER_12345",
        "extends": "atrium-dark",
        "tokens": {
            "surfaces": { "bg-window": "#071a24", "bg-panel": "#0b2430" },
            "brand": { "brand": "#22d3ee" }
        }
    })
}

fn valid_update(theme_id: &str) -> Value {
    json!({
        "schema_version": 1,
        "theme_id": theme_id,
        "accent_override": "#14B8A6",
        "density": "comfortable",
        "locale": "cs",
        "layout": {
            "inspector_width": 320,
            "inspector_percent": 70,
            "inspector_collapsed": false,
            "window_width": 1440,
            "window_height": 900,
            "window_maximized": false
        },
        "custom_themes": [custom_theme(theme_id)]
    })
}

async fn pref_row(pool: &PgPool, account_id: Uuid) -> Option<(Value, i64)> {
    let row: Option<(sqlx::types::Json<Value>, i64)> = sqlx::query_as(
        "SELECT preferences, revision FROM account_preferences WHERE account_id = $1",
    )
    .bind(account_id)
    .fetch_optional(pool)
    .await
    .expect("query preferences row");
    row.map(|(json, revision)| (json.0, revision))
}

type AuditRow = (String, Option<Uuid>, Option<Uuid>, Value);
type RawAuditRow = (String, Option<Uuid>, Option<Uuid>, sqlx::types::Json<Value>);

#[allow(clippy::type_complexity)]
async fn audit_rows(pool: &PgPool, action: &str) -> Vec<AuditRow> {
    let rows: Vec<RawAuditRow> = sqlx::query_as(
        "SELECT action, target_id, actor_account_id, metadata FROM audit_events \
         WHERE action = $1 ORDER BY seq ASC",
    )
    .bind(action)
    .fetch_all(pool)
    .await
    .expect("query audit rows");
    rows.into_iter()
        .map(|(action, target, actor, metadata)| (action, target, actor, metadata.0))
        .collect()
}

#[tokio::test]
async fn session_preferences_defaults_revision_etag_validation_and_conflict() {
    let Some(db) = migrated_test_db_or_skip("p603_preferences_session_flow").await else {
        return;
    };
    let app = TestApp::new(&db);
    let account = seed_account(&app.pool, "p603-session@example.test", "owner").await;
    let session = login(&app, "p603-session@example.test").await;

    // Defaults before any save: revision 0, ETag W/"0", no persisted row.
    let response = send_json(
        &app,
        Method::GET,
        "/api/v1/me/preferences",
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.header("etag"), Some("W/\"0\""));
    assert_eq!(response.body["schema_version"], 1);
    assert_eq!(response.body["revision"], 0);
    assert_eq!(response.body["theme_id"], "atrium-dark");
    assert_eq!(response.body["locale"], "en");
    assert_eq!(response.body["density"], "compact");
    assert_eq!(response.body["custom_themes"], json!([]));
    assert!(response.body.get("updated_at").is_none());
    assert!(pref_row(&app.pool, account).await.is_none());

    // First save via If-Match W/"0".
    let mut put_headers = session.mutation_headers();
    put_headers.insert(header::IF_MATCH, "W/\"0\"".parse().expect("if-match"));
    let response = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        put_headers,
        Some(&valid_update("ocean-breeze")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.header("etag"), Some("W/\"1\""));
    assert_eq!(response.body["revision"], 1);
    assert_eq!(response.body["theme_id"], "ocean-breeze");
    assert_eq!(response.body["locale"], "cs");
    assert_eq!(response.body["density"], "comfortable");
    assert_eq!(response.body["accent_override"], "#14B8A6");
    assert_eq!(response.body["layout"]["inspector_width"], 320);
    assert_eq!(response.body["custom_themes"][0]["id"], "ocean-breeze");
    assert!(response.body["updated_at"].as_str().is_some());
    let (stored, revision) = pref_row(&app.pool, account).await.expect("row persisted");
    assert_eq!(revision, 1);
    assert_eq!(stored["theme_id"], "ocean-breeze");
    assert_eq!(stored["schema_version"], 1);

    // GET returns the same persisted document and revision.
    let get = send_json(
        &app,
        Method::GET,
        "/api/v1/me/preferences",
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(get.status, StatusCode::OK);
    assert_eq!(get.header("etag"), Some("W/\"1\""));
    assert_eq!(get.body["revision"], 1);
    assert_eq!(get.body["custom_themes"][0]["name"], "Ocean Breeze");

    // Condition update via expected_revision bumps revision.
    let mut update = valid_update("ocean-breeze");
    update["expected_revision"] = json!(1);
    update["locale"] = json!("en");
    let response = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        session.mutation_headers(),
        Some(&update),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.header("etag"), Some("W/\"2\""));
    assert_eq!(response.body["revision"], 2);
    assert_eq!(response.body["locale"], "en");

    // Stale If-Match returns 409 revision_conflict with current revision in details.
    let mut stale_headers = session.mutation_headers();
    stale_headers.insert(header::IF_MATCH, "W/\"1\"".parse().expect("if-match"));
    let stale = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        stale_headers,
        Some(&valid_update("ocean-breeze")),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale.body["error"]["details"]["revision"], 2);
    assert_eq!(pref_row(&app.pool, account).await.expect("row").1, 2);

    // Stale expected_revision also conflicts and leaves persisted state untouched.
    let mut stale_expected = valid_update("ocean-breeze");
    stale_expected["expected_revision"] = json!(1);
    stale_expected["locale"] = json!("cs");
    let stale = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        session.mutation_headers(),
        Some(&stale_expected),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale.body["error"]["details"]["revision"], 2);
    let (stored, revision) = pref_row(&app.pool, account).await.expect("row");
    assert_eq!(revision, 2);
    assert_eq!(stored["locale"], "en");

    // Unknown token key / invalid color / script-like CSS / secret detect -> 422 validation_failed.
    let mut bad_theme = valid_update("ocean-breeze");
    bad_theme["custom_themes"][0]["tokens"] = json!({
        "surfaces": { "bg-window": "url(javascript:alert(1))", "bg-window-typo": "#000000" },
        "mystery": {}
    });
    let invalid = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        session.mutation_headers(),
        Some(&bad_theme),
    )
    .await;
    invalid.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let issues = invalid.body["error"]["details"]["issues"]
        .as_array()
        .expect("issues");
    assert!(issues.iter().any(|issue| {
        issue["path"] == "/custom_themes/0/tokens/surfaces/bg-window-typo"
            && issue["code"] == "unknown_token"
    }));
    assert!(issues.iter().any(|issue| {
        issue["path"] == "/custom_themes/0/tokens/surfaces/bg-window"
            && issue["code"] == "invalid_color"
    }));
    assert!(issues.iter().any(|issue| {
        issue["path"] == "/custom_themes/0/tokens/mystery" && issue["code"] == "unknown_token_group"
    }));

    let mut secret_update = valid_update("ocean-breeze");
    secret_update["custom_themes"][0]["description"] =
        json!("credential atr_pat_TEST_p603_never_persist_this");
    let secret = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        session.mutation_headers(),
        Some(&secret_update),
    )
    .await;
    secret.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        secret.body["error"]["details"]["issues"]
            .as_array()
            .expect("issues")
            .iter()
            .any(|issue| issue["code"] == "secret_detected")
    );
    assert!(!secret.text.contains("atr_pat_TEST_p603_never_persist_this"));
    assert_eq!(pref_row(&app.pool, account).await.expect("row").1, 2);

    // Layout bounds, unknown theme id, too many themes and malformed shapes.
    let mut bad_layout = valid_update("ocean-breeze");
    bad_layout["layout"]["inspector_width"] = json!(20);
    bad_layout["theme_id"] = json!("missing-theme");
    bad_layout["custom_themes"] = json!(
        (0..13)
            .map(|index| custom_theme(&format!("custom-{index}")))
            .collect::<Vec<_>>()
    );
    let invalid = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        session.mutation_headers(),
        Some(&bad_layout),
    )
    .await;
    invalid.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let issues = invalid.body["error"]["details"]["issues"]
        .as_array()
        .expect("issues");
    assert!(
        issues
            .iter()
            .any(|issue| issue["path"] == "/layout/inspector_width"
                && issue["code"] == "out_of_range")
    );
    assert!(
        issues
            .iter()
            .any(|issue| issue["path"] == "/theme_id" && issue["code"] == "unknown_theme")
    );
    assert!(
        issues
            .iter()
            .any(|issue| issue["path"] == "/custom_themes" && issue["code"] == "too_many")
    );

    // Malformed body / unknown body field / wrong media type / unknown query / oversized body.
    let malformed = send(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        session.mutation_headers(),
        Some(b"{".to_vec()),
    )
    .await;
    malformed.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let unknown = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        session.mutation_headers(),
        Some(&json!({ "theme_id": "atrium-dark", "unexpected": true })),
    )
    .await;
    unknown.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let mut text_headers = session.mutation_headers();
    text_headers.insert(
        header::CONTENT_TYPE,
        "text/plain".parse().expect("content type"),
    );
    let unsupported = send(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        text_headers,
        Some(b"{}".to_vec()),
    )
    .await;
    unsupported.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");
    let query = send_json(
        &app,
        Method::GET,
        "/api/v1/me/preferences?account_id=x",
        session.read_headers(),
        None,
    )
    .await;
    query.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let oversized = send(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        session.mutation_headers(),
        Some(vec![b' '; 70 * 1024]),
    )
    .await;
    oversized.assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");
    assert_eq!(oversized.body["error"]["details"]["max_bytes"], 65536);

    // Successful writes were audited in the same transaction with safe summary metadata only.
    let audits = audit_rows(&app.pool, "preferences.updated").await;
    assert_eq!(audits.len(), 2);
    for (action, target, actor, metadata) in &audits {
        assert_eq!(action, "preferences.updated");
        assert_eq!(*target, Some(account));
        assert_eq!(*actor, Some(account));
        assert!(metadata.get("theme_id").is_some());
        assert!(metadata.get("locale").is_some());
        assert!(metadata.get("custom_theme_count").is_some());
        assert!(
            !metadata
                .to_string()
                .contains("UNIQUE_THEME_DESCRIPTION_MARKER_12345")
        );
        assert!(!metadata.to_string().contains("#22d3ee"));
    }
    assert_eq!(audits[0].3["revision"], 1);
    assert_eq!(audits[1].3["revision"], 2);
}

#[tokio::test]
async fn session_put_requires_csrf_and_agent_tokens_and_anonymous_are_denied() {
    let Some(db) = migrated_test_db_or_skip("p603_preferences_auth_gates").await else {
        return;
    };
    let app = TestApp::new(&db);
    let owner = seed_account(&app.pool, "p603-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p603-project", owner).await;
    let session = login(&app, "p603-owner@example.test").await;

    // Cookie PUT without X-CSRF-Token is rejected before touching state.
    let no_csrf = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        session.read_headers(),
        Some(&valid_update("ocean-breeze")),
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    assert!(pref_row(&app.pool, owner).await.is_none());
    // GET works without CSRF.
    let get = send_json(
        &app,
        Method::GET,
        "/api/v1/me/preferences",
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(get.status, StatusCode::OK);

    // Anonymous GET/PUT -> 401 auth_required.
    for method in [Method::GET, Method::PUT] {
        let response = send_json(
            &app,
            method.clone(),
            "/api/v1/me/preferences",
            HeaderMap::new(),
            (method == Method::PUT)
                .then(|| valid_update("ocean-breeze"))
                .as_ref(),
        )
        .await;
        response.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    }

    // Agent token is denied on the account route with insufficient_scope.
    let agent_token = create_agent_token(&app.pool, owner, &[project], &["worker:claim"]).await;
    let response = send_json(
        &app,
        Method::GET,
        "/api/v1/me/preferences",
        bearer_headers(&agent_token),
        None,
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let response = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        bearer_headers(&agent_token),
        Some(&valid_update("ocean-breeze")),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    assert!(pref_row(&app.pool, owner).await.is_none());
}

#[tokio::test]
async fn pat_read_only_is_denied_mutation_and_writable_pat_updates_own_account() {
    let Some(db) = migrated_test_db_or_skip("p603_preferences_pat_flow").await else {
        return;
    };
    let app = TestApp::new(&db);
    let owner = seed_account(&app.pool, "p603-pat@example.test", "member").await;
    let project = seed_project(&app.pool, "p603-pat-project", owner).await;
    let readonly_token = create_pat(
        &app.pool,
        owner,
        &[project],
        &["project:read"],
        true,
        "p603-readonly",
    )
    .await;
    let writable_token = create_pat(
        &app.pool,
        owner,
        &[project],
        &["project:read"],
        false,
        "p603-writable",
    )
    .await;

    // Read-only PAT may read defaults but not mutate.
    let get = send_json(
        &app,
        Method::GET,
        "/api/v1/me/preferences",
        bearer_headers(&readonly_token),
        None,
    )
    .await;
    assert_eq!(get.status, StatusCode::OK, "{}", get.text);
    assert_eq!(get.body["revision"], 0);
    let denied = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        bearer_headers(&readonly_token),
        Some(&valid_update("ocean-breeze")),
    )
    .await;
    denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    assert!(pref_row(&app.pool, owner).await.is_none());

    // Writable PAT (no CSRF needed for bearer) updates and is audited with token id.
    let put = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        bearer_headers(&writable_token),
        Some(&valid_update("ocean-breeze")),
    )
    .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text);
    assert_eq!(put.body["revision"], 1);
    assert_eq!(put.body["theme_id"], "ocean-breeze");
    let token_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM personal_access_tokens WHERE account_id = $1 AND name = 'p603-writable'",
    )
    .bind(owner)
    .fetch_one(&app.pool)
    .await
    .expect("token id");
    let actor_token: Option<Uuid> = sqlx::query_scalar(
        "SELECT actor_token_id FROM audit_events WHERE action = 'preferences.updated'",
    )
    .fetch_one(&app.pool)
    .await
    .expect("audit token");
    assert_eq!(actor_token, Some(token_id));
    let audits = audit_rows(&app.pool, "preferences.updated").await;
    assert_eq!(audits.len(), 1);
    assert!(!audits[0].3.to_string().contains(&writable_token));

    // Read-only denial was audited as a token authorization denial.
    let denied_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'token.authorization_denied' \
         AND outcome = 'denied' AND actor_account_id = $1",
    )
    .bind(owner)
    .fetch_one(&app.pool)
    .await
    .expect("denied audits");
    assert!(denied_count >= 1);
}

#[tokio::test]
#[allow(clippy::type_complexity)]
async fn preferences_are_isolated_per_account_and_audit_has_no_theme_content() {
    let Some(db) = migrated_test_db_or_skip("p603_preferences_isolation").await else {
        return;
    };
    let app = TestApp::new(&db);
    let alice = seed_account(&app.pool, "p603-alice@example.test", "member").await;
    let bob = seed_account(&app.pool, "p603-bob@example.test", "member").await;
    let alice_session = login(&app, "p603-alice@example.test").await;
    let bob_session = login(&app, "p603-bob@example.test").await;

    let put_a = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        alice_session.mutation_headers(),
        Some(&valid_update("ocean-breeze")),
    )
    .await;
    assert_eq!(put_a.status, StatusCode::OK, "{}", put_a.text);
    assert_eq!(put_a.body["revision"], 1);

    // Bob (no project memberships either) still sees only his defaults.
    let get_b = send_json(
        &app,
        Method::GET,
        "/api/v1/me/preferences",
        bob_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(get_b.status, StatusCode::OK);
    assert_eq!(get_b.body["revision"], 0);
    assert_eq!(get_b.body["theme_id"], "atrium-dark");
    assert_eq!(get_b.body["custom_themes"], json!([]));

    // Bob writes a different theme and locale to his own row.
    let mut bob_update = valid_update("bob-night");
    bob_update["custom_themes"][0]["id"] = json!("bob-night");
    bob_update["custom_themes"][0]["name"] = json!("Bob Night");
    bob_update["locale"] = json!("en");
    bob_update["density"] = json!("compact");
    let put_b = send_json(
        &app,
        Method::PUT,
        "/api/v1/me/preferences",
        bob_session.mutation_headers(),
        Some(&bob_update),
    )
    .await;
    assert_eq!(put_b.status, StatusCode::OK, "{}", put_b.text);
    assert_eq!(put_b.body["revision"], 1);

    // Alice's row is unchanged and Bob cannot affect it through any account selector.
    let get_a = send_json(
        &app,
        Method::GET,
        "/api/v1/me/preferences",
        alice_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(get_a.body["revision"], 1);
    assert_eq!(get_a.body["theme_id"], "ocean-breeze");
    assert_eq!(get_a.body["locale"], "cs");
    assert_eq!(get_a.body["custom_themes"][0]["name"], "Ocean Breeze");

    let rows: Vec<(Uuid, i64)> =
        sqlx::query_as("SELECT account_id, revision FROM account_preferences ORDER BY account_id")
            .fetch_all(&app.pool)
            .await
            .expect("rows");
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|(id, rev)| *id == alice && *rev == 1));
    assert!(rows.iter().any(|(id, rev)| *id == bob && *rev == 1));

    let audits = audit_rows(&app.pool, "preferences.updated").await;
    assert_eq!(audits.len(), 2);
    let alice_audit = audits
        .iter()
        .find(|(_, target, _, _)| *target == Some(alice))
        .expect("alice audit");
    let bob_audit = audits
        .iter()
        .find(|(_, target, _, _)| *target == Some(bob))
        .expect("bob audit");
    assert_eq!(alice_audit.2, Some(alice));
    assert_eq!(bob_audit.2, Some(bob));
    for (_, _, _, metadata) in &audits {
        let text = metadata.to_string();
        assert!(!text.contains("UNIQUE_THEME_DESCRIPTION_MARKER_12345"));
        assert!(!text.contains("#22d3ee"));
        assert!(!text.contains("Ocean Breeze"));
        assert!(!text.contains("Bob Night"));
    }
    // One additive account-stream event per write, with bounded summary payload only.
    let events: Vec<(String, Option<Uuid>, Option<String>, String, Value)> = sqlx::query_as(
        "SELECT type, project_id, stream_id, resource_kind, payload FROM events ORDER BY seq ASC",
    )
    .fetch_all(&app.pool)
    .await
    .expect("events");
    assert_eq!(events.len(), 2);
    for (event_type, project_id, stream_id, resource_kind, payload) in &events {
        assert_eq!(event_type, "preferences.updated");
        assert!(project_id.is_none());
        assert_eq!(resource_kind, "account_preferences");
        let text = payload.to_string();
        assert!(!text.contains("UNIQUE_THEME_DESCRIPTION_MARKER_12345"));
        assert!(!text.contains("#22d3ee"));
        assert!(!text.contains("Ocean Breeze"));
        let stream = stream_id.as_deref().expect("stream id");
        assert!(stream.starts_with("account:"));
    }
    assert!(
        events
            .iter()
            .any(|(_, _, stream, _, payload)| stream.as_deref()
                == Some(&format!("account:{alice}"))
                && payload["revision"] == 1)
    );
    assert!(
        events
            .iter()
            .any(|(_, _, stream, _, _)| stream.as_deref() == Some(&format!("account:{bob}")))
    );
}
