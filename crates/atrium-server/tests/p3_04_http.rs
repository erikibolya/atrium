//! P3-04 HTTP/API integration tests: auth matrix (roles/PAT scopes/read-only/CSRF/agent tokens),
//! archived projects, validation/error envelopes, audit/events, project isolation and redaction.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p3_04_support;
mod support;

use atrium_contracts::budgets::UpdateBudgetLimitsRequest;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use serde_json::json;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use p3_04_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, create_pat, login, seed_account,
    seed_project, seed_task, send_json, wire_timestamp_from_now,
};
use support::db::{TestDatabase, migrated_test_db_or_skip};

struct Fixture {
    app: TestApp,
    project: Uuid,
    other_project: Uuid,
    other_task: Uuid,
    owner: Uuid,
    manager: Uuid,
    member: Uuid,
    viewer: Uuid,
    tester: Uuid,
    outsider: Uuid,
}

async fn fixture(db: &TestDatabase) -> Fixture {
    let app = TestApp::new(db);
    let pool = db.pool();
    let owner = seed_account(pool, "owner@p304.test", "owner").await;
    let _admin = seed_account(pool, "admin@p304.test", "admin").await;
    let manager = seed_account(pool, "manager@p304.test", "member").await;
    let member = seed_account(pool, "member@p304.test", "member").await;
    let viewer = seed_account(pool, "viewer@p304.test", "member").await;
    let tester = seed_account(pool, "tester@p304.test", "member").await;
    let outsider = seed_account(pool, "outsider@p304.test", "member").await;
    let project = seed_project(pool, "p304-http", manager).await;
    for (account, role) in [
        (manager, "manager"),
        (member, "member"),
        (viewer, "viewer"),
        (tester, "tester"),
    ] {
        add_membership(pool, project, account, role, manager).await;
    }
    let other_project = seed_project(pool, "p304-http-other", owner).await;
    let other_task = seed_task(pool, other_project, "Other project task").await;
    Fixture {
        app,
        project,
        other_project,
        other_task,
        owner,
        manager,
        member,
        viewer,
        tester,
        outsider,
    }
}

fn budgets_uri(project: Uuid) -> String {
    format!("/api/v1/projects/{project}/budgets")
}

fn boosts_uri(project: Uuid) -> String {
    format!("/api/v1/projects/{project}/boosts")
}

async fn audit_count(pool: &PgPool, project: Uuid, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = $2")
        .bind(project)
        .bind(action)
        .fetch_one(pool)
        .await
        .expect("audit count")
}

async fn event_count(pool: &PgPool, project: Uuid, event_type: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1 AND type = $2")
        .bind(project)
        .bind(event_type)
        .fetch_one(pool)
        .await
        .expect("event count")
}

async fn audit_project_text(pool: &PgPool, project: Uuid) -> String {
    sqlx::query_scalar(
        "SELECT COALESCE(string_agg(metadata::text, ' '), '') FROM audit_events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("audit text")
}

async fn event_project_text(pool: &PgPool, project: Uuid) -> String {
    sqlx::query_scalar(
        "SELECT COALESCE(string_agg(payload::text, ' '), '') FROM events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("event text")
}

#[tokio::test]
async fn budgets_http_auth_matrix_csrf_revision_archived_and_audit() {
    let Some(db) =
        migrated_test_db_or_skip("budgets_http_auth_matrix_csrf_revision_archived_and_audit").await
    else {
        return;
    };
    let fx = fixture(&db).await;
    let pool = db.pool();
    let uri = budgets_uri(fx.project);

    // Manager cookie session: read initial, write with CSRF, revisions and ETags.
    let manager_session = login(&fx.app, "manager@p304.test").await;
    let initial = send_json(
        &fx.app,
        Method::GET,
        &uri,
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(initial.status, StatusCode::OK, "{}", initial.text);
    assert_eq!(initial.body["revision"], 1);
    assert_eq!(initial.body["project_id"], fx.project.to_string());
    assert_eq!(initial.header("etag"), Some("W/\"1\""));

    let update_body = json!({
        "project_limit_micros": 5_000_000,
        "project_limit_tokens": 50_000,
        "daily_limit_micros": 1_000_000,
        "task_limits": [{"task_id": seed_task(pool, fx.project, "Budget task").await.to_string(), "limit_micros": 250_000}]
    });
    let updated = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        manager_session.mutation_headers(),
        Some(&update_body),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.text);
    assert_eq!(updated.body["revision"], 2);
    assert_eq!(updated.header("etag"), Some("W/\"2\""));
    assert_eq!(updated.body["project"]["limit_micros"], 5_000_000);
    assert_eq!(updated.body["daily"]["limit_micros"], 1_000_000);
    assert_eq!(updated.body["tasks"][0]["limit_micros"], 250_000);
    assert_eq!(
        audit_count(pool, fx.project, "budget.limits_updated").await,
        1
    );
    assert_eq!(event_count(pool, fx.project, "budget.updated").await, 1);

    // Missing CSRF on cookie mutation is rejected (403 csrf_failed) and does not mutate.
    let no_csrf = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        manager_session.read_headers(),
        Some(&json!({ "project_limit_micros": 1 })),
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let after_csrf = send_json(
        &fx.app,
        Method::GET,
        &uri,
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(after_csrf.body["revision"], 2);

    // Stale revision (body and If-Match) returns 409 revision_conflict with current revision.
    let stale_body = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        manager_session.mutation_headers(),
        Some(&json!({ "project_limit_micros": 2, "expected_revision": 1 })),
    )
    .await;
    stale_body.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale_body.body["error"]["details"]["revision"], 2);
    let mut stale_headers = manager_session.mutation_headers();
    stale_headers.insert(header::IF_MATCH, HeaderValue::from_static("W/\"1\""));
    let stale_header = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        stale_headers,
        Some(&json!({ "project_limit_micros": 2 })),
    )
    .await;
    stale_header.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale_header.body["error"]["details"]["revision"], 2);

    // Conditional update with If-Match succeeds.
    let mut matching_headers = manager_session.mutation_headers();
    matching_headers.insert(header::IF_MATCH, HeaderValue::from_static("W/\"2\""));
    let matched = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        matching_headers,
        Some(&json!({ "project_limit_micros": 4_000_000 })),
    )
    .await;
    assert_eq!(matched.status, StatusCode::OK, "{}", matched.text);
    assert_eq!(matched.body["revision"], 3);
    assert_eq!(event_count(pool, fx.project, "budget.updated").await, 2);

    // Owner and global admin can write even without membership.
    let owner_session = login(&fx.app, "owner@p304.test").await;
    let owner_put = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        owner_session.mutation_headers(),
        Some(&json!({ "project_limit_micros": 3_000_000 })),
    )
    .await;
    assert_eq!(owner_put.status, StatusCode::OK, "{}", owner_put.text);
    assert_eq!(owner_put.body["revision"], 4);
    let admin_session = login(&fx.app, "admin@p304.test").await;
    let admin_put = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        admin_session.mutation_headers(),
        Some(&json!({ "project_limit_micros": 2_500_000 })),
    )
    .await;
    assert_eq!(admin_put.status, StatusCode::OK, "{}", admin_put.text);
    assert_eq!(admin_put.body["revision"], 5);

    // Member/viewer/tester can read but cannot write; outsider gets 404 for both.
    for email in ["member@p304.test", "viewer@p304.test", "tester@p304.test"] {
        let session = login(&fx.app, email).await;
        let read = send_json(&fx.app, Method::GET, &uri, session.read_headers(), None).await;
        assert_eq!(read.status, StatusCode::OK, "{email}: {}", read.text);
        assert_eq!(read.body["revision"], 5);
        let write = send_json(
            &fx.app,
            Method::PUT,
            &uri,
            session.mutation_headers(),
            Some(&json!({ "project_limit_micros": 1 })),
        )
        .await;
        assert_eq!(
            write.status,
            StatusCode::FORBIDDEN,
            "{email}: {}",
            write.text
        );
        assert_eq!(write.body["error"]["code"], "forbidden");
    }
    let outsider_session = login(&fx.app, "outsider@p304.test").await;
    let outsider_read = send_json(
        &fx.app,
        Method::GET,
        &uri,
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_read.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_write = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        outsider_session.mutation_headers(),
        Some(&json!({ "project_limit_micros": 1 })),
    )
    .await;
    outsider_write.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Global member without membership on the other project gets 404; budgets stay isolated.
    let other_uri = budgets_uri(fx.other_project);
    let member_on_other = send_json(
        &fx.app,
        Method::GET,
        &other_uri,
        login(&fx.app, "member@p304.test").await.read_headers(),
        None,
    )
    .await;
    member_on_other.assert_error(StatusCode::NOT_FOUND, "not_found");

    // PAT matrix: read/write scopes, read-only flag, allowlist and role enforcement.
    let pat_rw = create_pat(
        pool,
        fx.manager,
        &[fx.project],
        &["project:read", "project:write"],
        false,
        "p304 rw",
    )
    .await;
    let pat_read = send_json(&fx.app, Method::GET, &uri, bearer_headers(&pat_rw), None).await;
    assert_eq!(pat_read.status, StatusCode::OK, "{}", pat_read.text);
    let pat_write = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        bearer_headers(&pat_rw),
        Some(&json!({ "project_limit_micros": 1_000 })),
    )
    .await;
    assert_eq!(pat_write.status, StatusCode::OK, "{}", pat_write.text);
    assert_eq!(pat_write.body["revision"], 6);

    let pat_read_only = create_pat(
        pool,
        fx.manager,
        &[fx.project],
        &["project:read", "project:write"],
        true,
        "p304 ro",
    )
    .await;
    let ro_read = send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_read_only),
        None,
    )
    .await;
    assert_eq!(ro_read.status, StatusCode::OK, "{}", ro_read.text);
    let ro_write = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        bearer_headers(&pat_read_only),
        Some(&json!({ "project_limit_micros": 1 })),
    )
    .await;
    ro_write.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let pat_scope_read = create_pat(
        pool,
        fx.manager,
        &[fx.project],
        &["project:read"],
        false,
        "p304 scope read",
    )
    .await;
    let scope_read_write = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        bearer_headers(&pat_scope_read),
        Some(&json!({ "project_limit_micros": 1 })),
    )
    .await;
    scope_read_write.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let pat_scope_write = create_pat(
        pool,
        fx.manager,
        &[fx.project],
        &["project:write"],
        false,
        "p304 scope write",
    )
    .await;
    let scope_write_read = send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_scope_write),
        None,
    )
    .await;
    scope_write_read.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let pat_member_writer = create_pat(
        pool,
        fx.member,
        &[fx.project],
        &["project:read", "project:write"],
        false,
        "p304 member writer",
    )
    .await;
    let member_pat_write = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        bearer_headers(&pat_member_writer),
        Some(&json!({ "project_limit_micros": 1 })),
    )
    .await;
    member_pat_write.assert_error(StatusCode::FORBIDDEN, "forbidden");

    let pat_not_allowlisted = create_pat(
        pool,
        fx.manager,
        &[fx.other_project],
        &["project:read", "project:write"],
        false,
        "p304 other allowlist",
    )
    .await;
    let allowlist_read = send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_not_allowlisted),
        None,
    )
    .await;
    allowlist_read.assert_error(StatusCode::NOT_FOUND, "not_found");
    let allowlist_write = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        bearer_headers(&pat_not_allowlisted),
        Some(&json!({ "project_limit_micros": 1 })),
    )
    .await;
    allowlist_write.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Agent tokens are restricted to worker routes (403 insufficient_scope on budgets).
    let agent_token = create_agent_token(pool, fx.owner, &[fx.project], &["worker:claim"]).await;
    let agent_read = send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&agent_token),
        None,
    )
    .await;
    agent_read.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Unauthenticated request gets 401 auth_required.
    let unauth = send_json(&fx.app, Method::GET, &uri, HeaderMap::new(), None).await;
    unauth.assert_error(StatusCode::UNAUTHORIZED, "auth_required");

    // Audit rows carry actor and request correlation; no secrets in audit/event payloads.
    let row = sqlx::query(
        "SELECT actor_account_id, request_id, metadata::text AS metadata FROM audit_events \
         WHERE project_id = $1 AND action = 'budget.limits_updated' ORDER BY seq DESC LIMIT 1",
    )
    .bind(fx.project)
    .fetch_one(pool)
    .await
    .expect("latest audit");
    assert_eq!(
        row.get::<Option<Uuid>, _>("actor_account_id"),
        Some(fx.manager)
    );
    assert!(row.get::<Option<Uuid>, _>("request_id").is_some());
    assert!(row.get::<String, _>("metadata").contains("revision"));
    assert!(
        !audit_project_text(pool, fx.project)
            .await
            .contains("atr_pat_TEST")
    );
    assert!(
        !event_project_text(pool, fx.project)
            .await
            .contains("atr_pat_TEST")
    );

    // Archived project: reads stay available, mutations return 409 conflict.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(fx.project)
        .execute(pool)
        .await
        .expect("archive");
    let archived_read = send_json(
        &fx.app,
        Method::GET,
        &uri,
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        archived_read.status,
        StatusCode::OK,
        "{}",
        archived_read.text
    );
    let archived_write = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        manager_session.mutation_headers(),
        Some(&json!({ "project_limit_micros": 1 })),
    )
    .await;
    archived_write.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_boost = send_json(
        &fx.app,
        Method::POST,
        &boosts_uri(fx.project),
        manager_session.mutation_headers(),
        Some(&json!({
            "slots": 1,
            "starts_at": wire_timestamp_from_now(0),
            "expires_at": wire_timestamp_from_now(600)
        })),
    )
    .await;
    archived_boost.assert_error(StatusCode::CONFLICT, "conflict");
    let _ = fx.viewer;
    let _ = fx.tester;
    let _ = fx.outsider;
}

#[tokio::test]
async fn boosts_http_auth_matrix_csrf_idempotent_revoke_and_redaction() {
    let Some(db) =
        migrated_test_db_or_skip("boosts_http_auth_matrix_csrf_idempotent_revoke_and_redaction")
            .await
    else {
        return;
    };
    let fx = fixture(&db).await;
    let pool = db.pool();
    let uri = boosts_uri(fx.project);
    let manager_session = login(&fx.app, "manager@p304.test").await;
    let secret = "atr_pat_TEST_p304_boost_reason_secret";

    let create_body = json!({
        "slots": 3,
        "starts_at": wire_timestamp_from_now(-60),
        "expires_at": wire_timestamp_from_now(3600),
        "reason": format!("Sprint push with token={secret}")
    });
    // Missing CSRF rejected.
    let no_csrf = send_json(
        &fx.app,
        Method::POST,
        &uri,
        manager_session.read_headers(),
        Some(&create_body),
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    let created = send_json(
        &fx.app,
        Method::POST,
        &uri,
        manager_session.mutation_headers(),
        Some(&create_body),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let boost_id = created.body["id"].as_str().expect("boost id").to_owned();
    assert_eq!(created.body["project_id"], fx.project.to_string());
    assert_eq!(created.body["slots"], 3);
    assert_eq!(created.body["kind"], "capacity_slots");
    assert_eq!(created.body["status"], "active");
    assert_eq!(created.body["effective_slots"], 3);
    let reason = created.body["reason"].as_str().expect("reason");
    assert!(!reason.contains(secret), "API leaked secret: {reason}");
    assert!(reason.contains("[REDACTED]"));
    assert_eq!(
        audit_count(pool, fx.project, "budget.boost_granted").await,
        1
    );
    assert_eq!(
        event_count(pool, fx.project, "budget.boost_granted").await,
        1
    );
    assert!(!audit_project_text(pool, fx.project).await.contains(secret));
    assert!(!event_project_text(pool, fx.project).await.contains(secret));

    // List is readable by member/viewer/tester and read-only PAT; write endpoints are not.
    for email in ["member@p304.test", "viewer@p304.test", "tester@p304.test"] {
        let session = login(&fx.app, email).await;
        let read = send_json(&fx.app, Method::GET, &uri, session.read_headers(), None).await;
        assert_eq!(read.status, StatusCode::OK, "{email}: {}", read.text);
        assert_eq!(read.body["items"].as_array().map(Vec::len), Some(1));
        let write = send_json(
            &fx.app,
            Method::POST,
            &uri,
            session.mutation_headers(),
            Some(&create_body),
        )
        .await;
        assert_eq!(
            write.status,
            StatusCode::FORBIDDEN,
            "{email}: {}",
            write.text
        );
        assert_eq!(write.body["error"]["code"], "forbidden");
        let revoke_uri = format!("{uri}/{boost_id}/revoke");
        let revoke = send_json(
            &fx.app,
            Method::POST,
            &revoke_uri,
            session.mutation_headers(),
            Some(&json!({ "reason": "not allowed" })),
        )
        .await;
        assert_eq!(
            revoke.status,
            StatusCode::FORBIDDEN,
            "{email}: {}",
            revoke.text
        );
    }

    // Outsider 404; owner/admin can write.
    let outsider_session = login(&fx.app, "outsider@p304.test").await;
    let outsider_list = send_json(
        &fx.app,
        Method::GET,
        &uri,
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_list.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_create = send_json(
        &fx.app,
        Method::POST,
        &uri,
        outsider_session.mutation_headers(),
        Some(&create_body),
    )
    .await;
    outsider_create.assert_error(StatusCode::NOT_FOUND, "not_found");

    for email in ["owner@p304.test", "admin@p304.test"] {
        let session = login(&fx.app, email).await;
        let created = send_json(
            &fx.app,
            Method::POST,
            &uri,
            session.mutation_headers(),
            Some(&json!({
                "slots": 1,
                "starts_at": wire_timestamp_from_now(0),
                "expires_at": wire_timestamp_from_now(600)
            })),
        )
        .await;
        assert_eq!(created.status, StatusCode::OK, "{email}: {}", created.text);
    }

    // PAT matrix for boosts.
    let pat_rw = create_pat(
        pool,
        fx.manager,
        &[fx.project],
        &["project:read", "project:write"],
        false,
        "p304 boost rw",
    )
    .await;
    let pat_list = send_json(&fx.app, Method::GET, &uri, bearer_headers(&pat_rw), None).await;
    assert_eq!(pat_list.status, StatusCode::OK, "{}", pat_list.text);
    let pat_create = send_json(
        &fx.app,
        Method::POST,
        &uri,
        bearer_headers(&pat_rw),
        Some(&json!({
            "slots": 1,
            "starts_at": wire_timestamp_from_now(0),
            "expires_at": wire_timestamp_from_now(600)
        })),
    )
    .await;
    assert_eq!(pat_create.status, StatusCode::OK, "{}", pat_create.text);
    let pat_ro = create_pat(
        pool,
        fx.manager,
        &[fx.project],
        &["project:read", "project:write"],
        true,
        "p304 boost ro",
    )
    .await;
    let ro_list = send_json(&fx.app, Method::GET, &uri, bearer_headers(&pat_ro), None).await;
    assert_eq!(ro_list.status, StatusCode::OK, "{}", ro_list.text);
    let ro_create = send_json(
        &fx.app,
        Method::POST,
        &uri,
        bearer_headers(&pat_ro),
        Some(&json!({
            "slots": 1,
            "starts_at": wire_timestamp_from_now(0),
            "expires_at": wire_timestamp_from_now(600)
        })),
    )
    .await;
    ro_create.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_read_scope = create_pat(
        pool,
        fx.manager,
        &[fx.project],
        &["project:read"],
        false,
        "p304 boost read scope",
    )
    .await;
    let scope_create = send_json(
        &fx.app,
        Method::POST,
        &uri,
        bearer_headers(&pat_read_scope),
        Some(&json!({
            "slots": 1,
            "starts_at": wire_timestamp_from_now(0),
            "expires_at": wire_timestamp_from_now(600)
        })),
    )
    .await;
    scope_create.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let agent_token = create_agent_token(pool, fx.owner, &[fx.project], &["worker:claim"]).await;
    let agent_list = send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&agent_token),
        None,
    )
    .await;
    agent_list.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Single-boost GET and revoke with required reason; repeat revoke is idempotent.
    let single_uri = format!("{uri}/{boost_id}");
    let single = send_json(
        &fx.app,
        Method::GET,
        &single_uri,
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(single.status, StatusCode::OK, "{}", single.text);
    assert_eq!(single.body["id"], boost_id);
    let revoke_uri = format!("{uri}/{boost_id}/revoke");
    let revoke_missing_reason = send_json(
        &fx.app,
        Method::POST,
        &revoke_uri,
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    revoke_missing_reason.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let blank_reason = send_json(
        &fx.app,
        Method::POST,
        &revoke_uri,
        manager_session.mutation_headers(),
        Some(&json!({ "reason": "   " })),
    )
    .await;
    blank_reason.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let revoke_reason = format!("revoked with {secret}");
    let revoked = send_json(
        &fx.app,
        Method::POST,
        &revoke_uri,
        manager_session.mutation_headers(),
        Some(&json!({ "reason": revoke_reason })),
    )
    .await;
    assert_eq!(revoked.status, StatusCode::OK, "{}", revoked.text);
    assert_eq!(revoked.body["status"], "revoked");
    assert_eq!(revoked.body["released_reason"], "revoked");
    let revoke_reason = revoked.body["revoke_reason"]
        .as_str()
        .expect("revoke reason");
    assert!(!revoke_reason.contains(secret));
    assert!(revoke_reason.contains("[REDACTED]"));
    assert_eq!(
        audit_count(pool, fx.project, "budget.boost_revoked").await,
        1
    );
    assert_eq!(
        event_count(pool, fx.project, "budget.boost_revoked").await,
        1
    );
    let revoked_again = send_json(
        &fx.app,
        Method::POST,
        &revoke_uri,
        manager_session.mutation_headers(),
        Some(&json!({ "reason": "retry with different text" })),
    )
    .await;
    assert_eq!(
        revoked_again.status,
        StatusCode::OK,
        "{}",
        revoked_again.text
    );
    assert_eq!(revoked_again.body["id"], boost_id);
    assert_eq!(
        audit_count(pool, fx.project, "budget.boost_revoked").await,
        1
    );
    assert_eq!(
        event_count(pool, fx.project, "budget.boost_revoked").await,
        1
    );
    assert!(!audit_project_text(pool, fx.project).await.contains(secret));
    assert!(!event_project_text(pool, fx.project).await.contains(secret));

    // Cross-project boost is isolated (404) and malformed ids are 404.
    let other_single = format!("/api/v1/projects/{}/boosts/{}", fx.other_project, boost_id);
    let cross = send_json(
        &fx.app,
        Method::GET,
        &other_single,
        login(&fx.app, "owner@p304.test").await.read_headers(),
        None,
    )
    .await;
    cross.assert_error(StatusCode::NOT_FOUND, "not_found");
    let malformed = send_json(
        &fx.app,
        Method::GET,
        &format!("/api/v1/projects/{}/boosts/not-a-uuid", fx.project),
        manager_session.read_headers(),
        None,
    )
    .await;
    malformed.assert_error(StatusCode::NOT_FOUND, "not_found");
}

#[tokio::test]
async fn budgets_and_boosts_validation_error_envelopes() {
    let Some(db) = migrated_test_db_or_skip("budgets_and_boosts_validation_error_envelopes").await
    else {
        return;
    };
    let fx = fixture(&db).await;
    let pool = db.pool();
    let uri = budgets_uri(fx.project);
    let manager_session = login(&fx.app, "manager@p304.test").await;

    // Unknown field -> 400 malformed_request.
    let unknown_field = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        manager_session.mutation_headers(),
        Some(&json!({ "project_limit_micros": 1, "extra": true })),
    )
    .await;
    unknown_field.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Bounds and task validation -> 422 validation_failed with deterministic issues.
    let task = seed_task(pool, fx.project, "Validation task").await;
    let over = UpdateBudgetLimitsRequest {
        project_limit_micros: Some(atrium_contracts::budgets::MAX_BUDGET_LIMIT_VALUE + 1),
        daily_limit_tokens: Some(100),
        task_limits: vec![
            atrium_contracts::budgets::TaskBudgetLimitInput {
                task_id: atrium_contracts::ids::TaskId::from_uuid(task),
                limit_micros: Some(10),
                limit_tokens: None,
            },
            atrium_contracts::budgets::TaskBudgetLimitInput {
                task_id: atrium_contracts::ids::TaskId::from_uuid(task),
                limit_micros: Some(20),
                limit_tokens: None,
            },
        ],
        ..UpdateBudgetLimitsRequest::default()
    };
    let invalid = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        manager_session.mutation_headers(),
        Some(&serde_json::to_value(&over).expect("json")),
    )
    .await;
    invalid.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let issues = invalid.body["error"]["details"]["issues"]
        .as_array()
        .expect("issues");
    assert!(
        issues.iter().any(
            |issue| issue["path"] == "/project_limit_micros" && issue["code"] == "out_of_range"
        )
    );
    assert!(
        issues
            .iter()
            .any(|issue| issue["path"] == "/task_limits/1/task_id" && issue["code"] == "duplicate")
    );

    // Cross-project task reference -> 422 invalid_reference issue.
    let cross_task = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        manager_session.mutation_headers(),
        Some(&json!({
            "task_limits": [{
                "task_id": fx.other_task.to_string(),
                "limit_micros": 100
            }]
        })),
    )
    .await;
    cross_task.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        cross_task.body["error"]["details"]["issues"]
            .as_array()
            .expect("issues")
            .iter()
            .any(|issue| issue["path"] == "/task_limits/0/task_id"
                && issue["code"] == "invalid_reference")
    );

    // Invalid If-Match header -> 422 validation_failed header issue.
    let mut bad_if_match = manager_session.mutation_headers();
    bad_if_match.insert(header::IF_MATCH, HeaderValue::from_static("not-an-etag"));
    let bad_header = send_json(
        &fx.app,
        Method::PUT,
        &uri,
        bad_if_match,
        Some(&json!({ "project_limit_micros": 10 })),
    )
    .await;
    bad_header.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        bad_header.body["error"]["details"]["issues"][0]["location"],
        "header"
    );

    // Wrong content type and oversized body.
    let mut wrong_type = manager_session.mutation_headers();
    wrong_type.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain"));
    let wrong_type_response = p3_04_support::send(
        &fx.app,
        Method::PUT,
        &uri,
        wrong_type,
        Some(b"plain body".to_vec()),
    )
    .await;
    wrong_type_response.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");
    let huge = vec![b' '; 70 * 1024];
    let oversized = p3_04_support::send(
        &fx.app,
        Method::PUT,
        &uri,
        manager_session.mutation_headers(),
        Some(huge),
    )
    .await;
    oversized.assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");

    // Unknown query parameters rejected; archived project reads allowed.
    let unknown_query = send_json(
        &fx.app,
        Method::GET,
        &format!("{uri}?extra=1"),
        manager_session.read_headers(),
        None,
    )
    .await;
    unknown_query.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Boost validation errors.
    let boosts = boosts_uri(fx.project);
    let bad_slots = send_json(
        &fx.app,
        Method::POST,
        &boosts,
        manager_session.mutation_headers(),
        Some(&json!({
            "slots": 0,
            "starts_at": wire_timestamp_from_now(0),
            "expires_at": wire_timestamp_from_now(600)
        })),
    )
    .await;
    bad_slots.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        bad_slots.body["error"]["details"]["issues"]
            .as_array()
            .expect("issues")
            .iter()
            .any(|issue| issue["path"] == "/slots")
    );
    let bad_window = send_json(
        &fx.app,
        Method::POST,
        &boosts,
        manager_session.mutation_headers(),
        Some(&json!({
            "slots": 2,
            "starts_at": wire_timestamp_from_now(600),
            "expires_at": wire_timestamp_from_now(0)
        })),
    )
    .await;
    bad_window.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let too_long = send_json(
        &fx.app,
        Method::POST,
        &boosts,
        manager_session.mutation_headers(),
        Some(&json!({
            "slots": 2,
            "starts_at": wire_timestamp_from_now(0),
            "expires_at": wire_timestamp_from_now(10 * 24 * 3600)
        })),
    )
    .await;
    too_long.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let blank_reason = send_json(
        &fx.app,
        Method::POST,
        &boosts,
        manager_session.mutation_headers(),
        Some(&json!({
            "slots": 2,
            "starts_at": wire_timestamp_from_now(0),
            "expires_at": wire_timestamp_from_now(600),
            "reason": "   "
        })),
    )
    .await;
    blank_reason.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let unknown_boost_field = send_json(
        &fx.app,
        Method::POST,
        &boosts,
        manager_session.mutation_headers(),
        Some(&json!({
            "slots": 2,
            "starts_at": wire_timestamp_from_now(0),
            "expires_at": wire_timestamp_from_now(600),
            "extra": true
        })),
    )
    .await;
    unknown_boost_field.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let bad_limit = send_json(
        &fx.app,
        Method::GET,
        &format!("{boosts}?limit=0"),
        manager_session.read_headers(),
        None,
    )
    .await;
    bad_limit.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        bad_limit.body["error"]["details"]["issues"][0]["location"],
        "query"
    );
    let bad_param = send_json(
        &fx.app,
        Method::GET,
        &format!("{boosts}?unknown=1"),
        manager_session.read_headers(),
        None,
    )
    .await;
    bad_param.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let bad_cursor = send_json(
        &fx.app,
        Method::GET,
        &format!("{boosts}?cursor=not-base64"),
        manager_session.read_headers(),
        None,
    )
    .await;
    bad_cursor.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");

    // Valid boost then revoke missing/unknown boost.
    let created = send_json(
        &fx.app,
        Method::POST,
        &boosts,
        manager_session.mutation_headers(),
        Some(&json!({
            "slots": 1,
            "starts_at": wire_timestamp_from_now(0),
            "expires_at": wire_timestamp_from_now(600)
        })),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let boost_id = created.body["id"].as_str().expect("id");
    let missing_boost_revoke = send_json(
        &fx.app,
        Method::POST,
        &format!("{boosts}/{}/revoke", Uuid::now_v7()),
        manager_session.mutation_headers(),
        Some(&json!({ "reason": "missing" })),
    )
    .await;
    missing_boost_revoke.assert_error(StatusCode::NOT_FOUND, "not_found");
    let unknown_revoke_field = send_json(
        &fx.app,
        Method::POST,
        &format!("{boosts}/{boost_id}/revoke"),
        manager_session.mutation_headers(),
        Some(&json!({ "reason": "ok", "extra": 1 })),
    )
    .await;
    unknown_revoke_field.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
}
