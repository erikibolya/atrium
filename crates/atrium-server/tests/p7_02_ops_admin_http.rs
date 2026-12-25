//! P7-02 real-Postgres HTTP tests for the read-only Ops admin metadata API:
//! `/api/v1/ops/admin/{accounts,pats,agent-tokens,sessions,audit-events}`.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_02_support;
mod support;

use axum::http::{HeaderMap, Method, StatusCode};
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use p7_02_support::{
    CreatedToken, Session, TestApp, add_membership, bearer_headers, create_agent_token_record,
    create_pat_record, dt, insert_audit_event, insert_session, login, seed_account, seed_project,
    seed_worker, send, send_json,
};
use support::db::migrated_test_db_or_skip;

const NOW: &str = "2026-12-15T12:35:00.000Z";
const ENDPOINTS: [&str; 5] = [
    "/api/v1/ops/admin/accounts",
    "/api/v1/ops/admin/pats",
    "/api/v1/ops/admin/agent-tokens",
    "/api/v1/ops/admin/sessions",
    "/api/v1/ops/admin/audit-events",
];

struct Fixture {
    app: TestApp,
    owner: Uuid,
    admin: Uuid,
    member: Uuid,
    disabled_account: Uuid,
    project1: Uuid,
    project2: Uuid,
    owner_session: Session,
    admin_session: Session,
    member_session: Session,
    owner_pat_ro: CreatedToken,
    admin_pat_ops: CreatedToken,
    member_pat_ops: CreatedToken,
    admin_pat_project: CreatedToken,
    owner_pat_expired: CreatedToken,
    owner_pat_revoked: CreatedToken,
    agent_active: CreatedToken,
    agent_revoked: CreatedToken,
    agent_expired: CreatedToken,
    session_revoked: Uuid,
    session_expired: Uuid,
    session_idle: Uuid,
    session_disabled: Uuid,
    session_secret: Uuid,
}

async fn fixture(db: &support::db::TestDatabase) -> Fixture {
    let app = TestApp::new(db, dt(NOW), Some("expected-p702"));
    let pool = db.pool();
    let owner = seed_account(pool, "owner@p702.test", "owner").await;
    let admin = seed_account(pool, "admin@p702.test", "admin").await;
    let manager = seed_account(pool, "manager@p702.test", "member").await;
    let member = seed_account(pool, "member@p702.test", "member").await;
    let viewer = seed_account(pool, "viewer@p702.test", "member").await;
    let tester = seed_account(pool, "tester@p702.test", "member").await;
    let outsider = seed_account(pool, "outsider@p702.test", "member").await;
    let disabled_account = seed_account(pool, "disabled@p702.test", "member").await;
    sqlx::query("UPDATE accounts SET status = 'disabled' WHERE id = $1")
        .bind(disabled_account)
        .execute(pool)
        .await
        .expect("disable account");
    let project1 = seed_project(
        pool,
        "p702-http",
        "P702 Project atr_pat_TEST_project_secret",
        manager,
    )
    .await;
    let project2 = seed_project(pool, "p702-other", "Other P702 Project", owner).await;
    for (account, role) in [
        (manager, "manager"),
        (member, "member"),
        (viewer, "viewer"),
        (tester, "tester"),
    ] {
        add_membership(pool, project1, account, role, manager).await;
    }
    let _ = (viewer, tester, outsider);

    // Tokens across accounts and lifecycle states.
    let owner_pat_ro = create_pat_record(
        pool,
        owner,
        &[],
        &["ops:read"],
        true,
        "owner ops read",
        None,
        None,
        dt("2026-12-15T11:00:00.000Z"),
    )
    .await;
    let admin_pat_ops = create_pat_record(
        pool,
        admin,
        &[],
        &["ops:admin"],
        false,
        "admin ops admin",
        None,
        None,
        dt("2026-12-15T11:01:00.000Z"),
    )
    .await;
    let member_pat_ops = create_pat_record(
        pool,
        member,
        &[],
        &["ops:read"],
        false,
        "member ops read",
        None,
        None,
        dt("2026-12-15T11:02:00.000Z"),
    )
    .await;
    let admin_pat_project = create_pat_record(
        pool,
        admin,
        &[project1],
        &["project:read"],
        false,
        "admin project read",
        None,
        None,
        dt("2026-12-15T11:03:00.000Z"),
    )
    .await;
    let owner_pat_expired = create_pat_record(
        pool,
        owner,
        &[project1],
        &["ops:read"],
        true,
        "owner expired",
        Some(dt("2026-12-15T12:00:00.000Z")),
        None,
        dt("2026-12-15T10:00:00.000Z"),
    )
    .await;
    let owner_pat_revoked = create_pat_record(
        pool,
        owner,
        &[project1],
        &["ops:read"],
        false,
        "owner revoked",
        None,
        Some(dt("2026-12-15T12:10:00.000Z")),
        dt("2026-12-15T10:05:00.000Z"),
    )
    .await;

    let worker = seed_worker(pool, dt("2026-12-15T12:00:00.000Z")).await;
    let agent_active = create_agent_token_record(
        pool,
        owner,
        &[project1],
        &["worker:claim"],
        "worker token",
        Some(worker),
        None,
        None,
        dt("2026-12-15T11:10:00.000Z"),
    )
    .await;
    let agent_revoked = create_agent_token_record(
        pool,
        admin,
        &[project2],
        &["worker:result"],
        "revoked agent token",
        None,
        None,
        Some(dt("2026-12-15T12:00:00.000Z")),
        dt("2026-12-15T11:11:00.000Z"),
    )
    .await;
    let agent_expired = create_agent_token_record(
        pool,
        owner,
        &[project1],
        &["worker:claim"],
        "expired agent token",
        None,
        Some(dt("2026-12-15T11:00:00.000Z")),
        None,
        dt("2026-12-15T10:10:00.000Z"),
    )
    .await;

    // Interactive sessions (login also writes auth.login.succeeded audit rows). Logins happen at
    // an earlier clock time so the direct audit fixtures stay deterministic within time filters.
    app.set_now(dt("2026-12-15T11:00:00.000Z"));
    let owner_session = login(&app, "owner@p702.test").await;
    let admin_session = login(&app, "admin@p702.test").await;
    let member_session = login(&app, "member@p702.test").await;
    app.set_now(dt(NOW));

    let session_revoked = insert_session(
        pool,
        owner,
        dt("2026-12-15T11:21:00.000Z"),
        dt("2026-12-15T11:30:00.000Z"),
        dt("2026-12-22T11:21:00.000Z"),
        Some(dt("2026-12-15T11:40:00.000Z")),
        Some("127.0.0.1"),
        Some("AtriumP702Test/1.0"),
    )
    .await;
    let session_expired = insert_session(
        pool,
        owner,
        dt("2026-12-15T11:22:00.000Z"),
        dt("2026-12-15T11:30:00.000Z"),
        dt("2026-12-15T12:00:00.000Z"),
        None,
        Some("127.0.0.1"),
        Some("AtriumP702Test/1.0"),
    )
    .await;
    let session_idle = insert_session(
        pool,
        owner,
        dt("2026-12-15T11:23:00.000Z"),
        dt("2026-12-14T10:00:00.000Z"),
        dt("2026-12-22T11:23:00.000Z"),
        None,
        Some("127.0.0.1"),
        Some("AtriumP702Test/1.0"),
    )
    .await;
    let session_disabled = insert_session(
        pool,
        disabled_account,
        dt("2026-12-15T11:24:00.000Z"),
        dt("2026-12-15T12:30:00.000Z"),
        dt("2026-12-22T11:24:00.000Z"),
        None,
        Some("127.0.0.1"),
        Some("AtriumP702Test/1.0"),
    )
    .await;
    let session_secret = insert_session(
        pool,
        owner,
        dt("2026-12-15T11:25:00.000Z"),
        dt("2026-12-15T12:30:00.000Z"),
        dt("2026-12-22T11:25:00.000Z"),
        None,
        Some("127.0.0.1"),
        Some("AtriumP702Test/1.0 atr_pat_TEST_ua_secret"),
    )
    .await;

    // Direct audit rows (metadata contains fake secrets to prove defensive redaction).
    insert_audit_event(
        pool,
        "user",
        Some(owner),
        Some(project1),
        "auth.login.succeeded",
        None,
        None,
        "success",
        json!({"method": "password"}),
        dt("2026-12-15T11:30:00.000Z"),
    )
    .await;
    insert_audit_event(
        pool,
        "user",
        Some(admin),
        Some(project2),
        "token.revoked",
        Some("token"),
        Some(owner_pat_revoked.id),
        "success",
        json!({
            "token_prefix": "atr_pat_TESTprfx",
            "token": "atr_pat_TEST_raw_audit_secret",
            "nested": {"password": "TEST_PASSWORD_SECRET"}
        }),
        dt("2026-12-15T11:31:00.000Z"),
    )
    .await;
    insert_audit_event(
        pool,
        "anonymous",
        None,
        None,
        "auth.login.failed",
        None,
        None,
        "failure",
        json!({"reason": "invalid_password", "detail": "atr_pat_TEST_login_secret"}),
        dt("2026-12-15T11:32:00.000Z"),
    )
    .await;
    insert_audit_event(
        pool,
        "user",
        Some(owner),
        None,
        "token.authorization_denied",
        Some("token"),
        Some(owner_pat_ro.id),
        "denied",
        json!({"reason": "read_only"}),
        dt("2026-12-15T11:33:00.000Z"),
    )
    .await;

    Fixture {
        app,
        owner,
        admin,
        member,
        disabled_account,
        project1,
        project2,
        owner_session,
        admin_session,
        member_session,
        owner_pat_ro,
        admin_pat_ops,
        member_pat_ops,
        admin_pat_project,
        owner_pat_expired,
        owner_pat_revoked,
        agent_active,
        agent_revoked,
        agent_expired,
        session_revoked,
        session_expired,
        session_idle,
        session_disabled,
        session_secret,
    }
}

fn assert_no_secrets(text: &str, fx: &Fixture) {
    for marker in [
        fx.owner_pat_ro.token_hash.as_str(),
        fx.owner_pat_ro.token.as_str(),
        fx.admin_pat_ops.token.as_str(),
        fx.member_pat_ops.token.as_str(),
        fx.admin_pat_project.token.as_str(),
        fx.owner_pat_expired.token.as_str(),
        fx.owner_pat_revoked.token.as_str(),
        fx.agent_active.token_hash.as_str(),
        fx.agent_active.token.as_str(),
        fx.agent_revoked.token.as_str(),
        fx.agent_expired.token.as_str(),
        "atr_pat_TEST_project_secret",
        "atr_pat_TEST_raw_audit_secret",
        "atr_pat_TEST_login_secret",
        "atr_pat_TEST_ua_secret",
        "TEST_PASSWORD_SECRET",
        "password_hash",
        "token_hash",
        "csrf_token_hash",
        "$argon2id$",
    ] {
        assert!(!text.contains(marker), "leaked marker {marker}: {text}");
    }
}

async fn table_counts(pool: &sqlx::PgPool) -> Vec<i64> {
    let row = sqlx::query(
        "SELECT \
            (SELECT count(*) FROM accounts)::bigint AS accounts, \
            (SELECT count(*) FROM personal_access_tokens)::bigint AS pats, \
            (SELECT count(*) FROM agent_tokens)::bigint AS agent_tokens, \
            (SELECT count(*) FROM sessions)::bigint AS sessions, \
            (SELECT count(*) FROM audit_events)::bigint AS audits",
    )
    .fetch_one(pool)
    .await
    .expect("counts");
    ["accounts", "pats", "agent_tokens", "sessions", "audits"]
        .into_iter()
        .map(|column| row.get::<i64, _>(column))
        .collect()
}

#[tokio::test]
async fn ops_admin_auth_matrix_and_read_only_behavior() {
    let Some(db) = migrated_test_db_or_skip("ops_admin_auth_matrix_and_read_only_behavior").await
    else {
        return;
    };
    let fx = fixture(&db).await;
    let app = &fx.app;
    let pool = db.pool();

    // Owner/admin sessions succeed on every admin read endpoint.
    for endpoint in ENDPOINTS {
        for session in [&fx.owner_session, &fx.admin_session] {
            let response = send(app, Method::GET, endpoint, session.read_headers(), None).await;
            assert_eq!(
                response.status,
                StatusCode::OK,
                "{endpoint}: {}",
                response.text
            );
            assert_no_secrets(&response.text, &fx);
            assert!(
                response.body["items"].is_array(),
                "{endpoint}: {}",
                response.text
            );
        }
    }

    // Non-admin sessions (including project managers/members/viewers/testers/outsiders) -> 403.
    for email in [
        "manager@p702.test",
        "member@p702.test",
        "viewer@p702.test",
        "tester@p702.test",
        "outsider@p702.test",
    ] {
        let session = login(app, email).await;
        for endpoint in ENDPOINTS {
            send(app, Method::GET, endpoint, session.read_headers(), None)
                .await
                .assert_error(StatusCode::FORBIDDEN, "forbidden");
        }
    }

    // Unauthenticated -> 401 auth_required envelope.
    for endpoint in ENDPOINTS {
        send(app, Method::GET, endpoint, HeaderMap::new(), None)
            .await
            .assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    }

    // Agent token is denied by the global token policy with 403 insufficient_scope.
    for endpoint in ENDPOINTS {
        send(
            app,
            Method::GET,
            endpoint,
            bearer_headers(&fx.agent_active.token),
            None,
        )
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }

    // PAT matrix: owner/admin account + ops:read/ops:admin (read-only allowed for GET);
    // admin PAT with wrong scope -> insufficient_scope; non-admin PAT -> forbidden.
    for endpoint in ENDPOINTS {
        for token in [&fx.owner_pat_ro, &fx.admin_pat_ops] {
            let response = send(
                app,
                Method::GET,
                endpoint,
                bearer_headers(&token.token),
                None,
            )
            .await;
            assert_eq!(
                response.status,
                StatusCode::OK,
                "{endpoint}: {}",
                response.text
            );
            assert_no_secrets(&response.text, &fx);
        }
        send(
            app,
            Method::GET,
            endpoint,
            bearer_headers(&fx.admin_pat_project.token),
            None,
        )
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
        send(
            app,
            Method::GET,
            endpoint,
            bearer_headers(&fx.member_pat_ops.token),
            None,
        )
        .await
        .assert_error(StatusCode::FORBIDDEN, "forbidden");
    }

    // Reads are strictly read-only: no domain/auth row counts change.
    let before = table_counts(pool).await;
    for endpoint in ENDPOINTS {
        let response = send(
            app,
            Method::GET,
            endpoint,
            fx.owner_session.read_headers(),
            None,
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::OK,
            "{endpoint}: {}",
            response.text
        );
    }
    assert_eq!(
        table_counts(pool).await,
        before,
        "Ops admin GET endpoints must not write accounts/tokens/sessions/audit rows"
    );

    // No unsafe mutation route: POST is rejected and changes nothing.
    let post = send_json(
        app,
        Method::POST,
        "/api/v1/ops/admin/pats",
        fx.owner_session.mutation_headers(),
        Some(&json!({"name": "nope"})),
    )
    .await;
    assert!(post.status.is_client_error());
    assert_eq!(table_counts(pool).await, before);
    let _ = (fx.owner, fx.admin, fx.member, fx.disabled_account);
    let _ = (
        fx.session_idle,
        fx.session_secret,
        fx.agent_revoked,
        fx.agent_expired,
    );
}

#[tokio::test]
async fn ops_admin_lists_filters_pagination_redaction_and_no_project_scoping() {
    let Some(db) = migrated_test_db_or_skip(
        "ops_admin_lists_filters_pagination_redaction_and_no_project_scoping",
    )
    .await
    else {
        return;
    };
    let fx = fixture(&db).await;
    let app = &fx.app;
    let headers = fx.owner_session.read_headers();

    // ---- Accounts ----
    let accounts = send(app, Method::GET, ENDPOINTS[0], headers.clone(), None).await;
    assert_eq!(accounts.status, StatusCode::OK, "{}", accounts.text);
    assert_no_secrets(&accounts.text, &fx);
    let emails: Vec<&str> = accounts.body["items"]
        .as_array()
        .expect("accounts")
        .iter()
        .filter_map(|item| item["email"].as_str())
        .collect();
    for expected in [
        "owner@p702.test",
        "admin@p702.test",
        "member@p702.test",
        "disabled@p702.test",
    ] {
        assert!(emails.contains(&expected), "missing account {expected}");
    }
    let owner_view = accounts.body["items"]
        .as_array()
        .expect("accounts")
        .iter()
        .find(|item| item["email"] == "owner@p702.test")
        .expect("owner view");
    assert_eq!(owner_view["global_role"], "owner");
    assert_eq!(owner_view["status"], "active");
    assert!(owner_view.get("password_hash").is_none());
    let owner_only = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/accounts?global_role=owner&status=active",
        headers.clone(),
        None,
    )
    .await;
    assert_single_email(&owner_only, "owner@p702.test");
    let disabled_only = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/accounts?status=disabled",
        headers.clone(),
        None,
    )
    .await;
    assert_single_email(&disabled_only, "disabled@p702.test");
    let search = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/accounts?q=ADMIN",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(search.status, StatusCode::OK, "{}", search.text);
    assert_eq!(search.body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(search.body["items"][0]["email"], "admin@p702.test");

    let acc_page1 = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/accounts?limit=2",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(acc_page1.status, StatusCode::OK, "{}", acc_page1.text);
    assert_eq!(acc_page1.body["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(acc_page1.body["has_more"], true);
    let acc_cursor = acc_page1.body["next_cursor"]
        .as_str()
        .expect("cursor")
        .to_owned();
    let acc_page2 = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/accounts?limit=2&cursor={acc_cursor}"),
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(acc_page2.status, StatusCode::OK, "{}", acc_page2.text);
    assert_eq!(acc_page2.body["items"].as_array().map(Vec::len), Some(2));
    let ids1: Vec<&str> = acc_page1.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    for item in acc_page2.body["items"].as_array().expect("items") {
        assert!(!ids1.contains(&item["id"].as_str().unwrap_or_default()));
    }
    send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/accounts?status=disabled&limit=2&cursor={acc_cursor}"),
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    send(
        app,
        Method::GET,
        "/api/v1/ops/admin/accounts?cursor=garbage",
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    send(
        app,
        Method::GET,
        "/api/v1/ops/admin/accounts?limit=0",
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/admin/accounts?limit=201",
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/admin/accounts?status=bogus",
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/admin/accounts?extra=1",
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // ---- Personal access tokens ----
    let pats = send(app, Method::GET, ENDPOINTS[1], headers.clone(), None).await;
    assert_eq!(pats.status, StatusCode::OK, "{}", pats.text);
    assert_no_secrets(&pats.text, &fx);
    let pat_items = pats.body["items"].as_array().expect("pats");
    assert_eq!(pat_items.len(), 6);
    let pat_by_name = |name: &str| {
        pat_items
            .iter()
            .find(|item| item["name"] == name)
            .unwrap_or_else(|| panic!("missing pat {name}"))
    };
    let ro = pat_by_name("owner ops read");
    assert_eq!(ro["read_only"], true);
    assert_eq!(ro["state"], "active");
    assert_eq!(ro["scopes"][0], "ops:read");
    assert_eq!(ro["account_email"], "owner@p702.test");
    assert!(ro["token_prefix"].as_str().unwrap().starts_with("atr_pat_"));
    assert_eq!(ro["projects"].as_array().map(Vec::len), Some(0));
    let admin_ops = pat_by_name("admin ops admin");
    assert_eq!(admin_ops["account_global_role"], "admin");
    assert_eq!(admin_ops["scopes"][0], "ops:admin");
    let expired = pat_by_name("owner expired");
    assert_eq!(expired["state"], "expired");
    assert_eq!(expired["projects"].as_array().map(Vec::len), Some(1));
    assert!(
        expired["projects"][0]["name"]
            .as_str()
            .unwrap_or("")
            .contains("[REDACTED]")
    );
    assert!(
        !expired["projects"][0]["name"]
            .as_str()
            .unwrap_or("")
            .contains("atr_pat_TEST_project_secret")
    );
    assert_eq!(pat_by_name("owner revoked")["state"], "revoked");
    assert_eq!(pat_by_name("admin project read")["state"], "active");

    let member_pats = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/pats?account_id={}", fx.member),
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(member_pats.status, StatusCode::OK, "{}", member_pats.text);
    assert_eq!(member_pats.body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(member_pats.body["items"][0]["name"], "member ops read");
    let revoked_pats = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/pats?status=revoked",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(revoked_pats.body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(revoked_pats.body["items"][0]["name"], "owner revoked");
    let expired_list = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/pats?status=expired",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(expired_list.body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(expired_list.body["items"][0]["name"], "owner expired");
    let active_pats = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/pats?status=active",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(active_pats.body["items"].as_array().map(Vec::len), Some(4));
    let pat_page1 = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/pats?limit=2",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(pat_page1.status, StatusCode::OK, "{}", pat_page1.text);
    assert_eq!(pat_page1.body["has_more"], true);
    let pat_cursor = pat_page1.body["next_cursor"]
        .as_str()
        .expect("pat cursor")
        .to_owned();
    let pat_page2 = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/pats?limit=2&cursor={pat_cursor}"),
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(pat_page2.status, StatusCode::OK, "{}", pat_page2.text);
    assert_no_secrets(&pat_page2.text, &fx);
    send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/pats?status=revoked&cursor={pat_cursor}"),
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    send(
        app,
        Method::GET,
        "/api/v1/ops/admin/pats?account_id=not-a-uuid",
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    send(
        app,
        Method::GET,
        "/api/v1/ops/admin/pats?limit=201",
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // ---- Agent tokens ----
    let agents = send(app, Method::GET, ENDPOINTS[2], headers.clone(), None).await;
    assert_eq!(agents.status, StatusCode::OK, "{}", agents.text);
    assert_no_secrets(&agents.text, &fx);
    let agent_items = agents.body["items"].as_array().expect("agent tokens");
    assert_eq!(agent_items.len(), 3);
    let agent_by_name = |name: &str| {
        agent_items
            .iter()
            .find(|item| item["name"] == name)
            .unwrap_or_else(|| panic!("missing agent token {name}"))
    };
    let active_agent = agent_by_name("worker token");
    assert_eq!(active_agent["state"], "active");
    assert!(active_agent["worker_id"].is_string());
    assert_eq!(active_agent["created_by_email"], "owner@p702.test");
    assert_eq!(active_agent["scopes"][0], "worker:claim");
    assert!(
        active_agent["projects"][0]["name"]
            .as_str()
            .unwrap_or("")
            .contains("[REDACTED]")
    );
    assert_eq!(agent_by_name("revoked agent token")["state"], "revoked");
    assert_eq!(agent_by_name("expired agent token")["state"], "expired");
    let admin_agents = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/agent-tokens?account_id={}", fx.admin),
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(admin_agents.body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(admin_agents.body["items"][0]["name"], "revoked agent token");
    let active_agents = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/agent-tokens?status=active",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(
        active_agents.body["items"].as_array().map(Vec::len),
        Some(1)
    );
    let agent_page1 = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/agent-tokens?limit=1",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(agent_page1.body["has_more"], true);
    let agent_cursor = agent_page1.body["next_cursor"]
        .as_str()
        .expect("agent cursor")
        .to_owned();
    let agent_page2 = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/agent-tokens?limit=1&cursor={agent_cursor}"),
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(agent_page2.status, StatusCode::OK, "{}", agent_page2.text);
    assert_no_secrets(&agent_page2.text, &fx);

    // ---- Sessions ----
    let sessions = send(app, Method::GET, ENDPOINTS[3], headers.clone(), None).await;
    assert_eq!(sessions.status, StatusCode::OK, "{}", sessions.text);
    assert_no_secrets(&sessions.text, &fx);
    let session_items = sessions.body["items"].as_array().expect("sessions");
    assert!(session_items.len() >= 8);
    let session_by_id = |id: &str| {
        session_items
            .iter()
            .find(|item| item["id"] == id)
            .unwrap_or_else(|| panic!("missing session {id}"))
    };
    let current = session_by_id(&fx.owner_session.session_id);
    assert_eq!(current["current"], true);
    assert_eq!(current["state"], "active");
    assert_eq!(current["account_email"], "owner@p702.test");
    assert_eq!(current["account_display_name"], "User owner@p702.test");
    let admin_view = session_by_id(&fx.admin_session.session_id);
    assert_eq!(admin_view["current"], false);
    let revoked_view = session_by_id(&fx.session_revoked.to_string());
    assert_eq!(revoked_view["state"], "revoked");
    assert!(revoked_view["revoked_at"].is_string());
    assert_eq!(
        session_by_id(&fx.session_expired.to_string())["state"],
        "expired"
    );
    assert_eq!(
        session_by_id(&fx.session_idle.to_string())["state"],
        "idle_expired"
    );
    let disabled_view = session_by_id(&fx.session_disabled.to_string());
    assert_eq!(disabled_view["state"], "account_disabled");
    assert_eq!(disabled_view["account_status"], "disabled");
    let secret_view = session_by_id(&fx.session_secret.to_string());
    assert!(
        secret_view["user_agent"]
            .as_str()
            .unwrap_or("")
            .contains("[REDACTED]")
    );
    assert!(
        !session_by_id(&fx.member_session.session_id)["current"]
            .as_bool()
            .unwrap_or(true)
    );

    let revoked_sessions = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/sessions?status=revoked",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(
        revoked_sessions.status,
        StatusCode::OK,
        "{}",
        revoked_sessions.text
    );
    let revoked_items = revoked_sessions.body["items"].as_array().expect("revoked");
    assert_ne!(revoked_items.len(), 0);
    assert!(revoked_items.iter().all(|item| item["state"] == "revoked"));
    let idle_sessions = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/sessions?status=idle_expired",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(
        idle_sessions.body["items"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(
        idle_sessions.body["items"][0]["id"],
        fx.session_idle.to_string()
    );
    let expired_sessions = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/sessions?status=expired",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(
        expired_sessions.body["items"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(
        expired_sessions.body["items"][0]["id"],
        fx.session_expired.to_string()
    );
    let disabled_sessions = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/sessions?status=account_disabled",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(
        disabled_sessions.body["items"].as_array().map(Vec::len),
        Some(1)
    );
    let disabled_account_filter = send(
        app,
        Method::GET,
        &format!(
            "/api/v1/ops/admin/sessions?account_id={}",
            fx.disabled_account
        ),
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(
        disabled_account_filter.body["items"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    let session_page1 = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/sessions?limit=2",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(
        session_page1.status,
        StatusCode::OK,
        "{}",
        session_page1.text
    );
    assert_eq!(session_page1.body["has_more"], true);
    let session_cursor = session_page1.body["next_cursor"]
        .as_str()
        .expect("session cursor")
        .to_owned();
    let session_page2 = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/sessions?limit=2&cursor={session_cursor}"),
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(
        session_page2.status,
        StatusCode::OK,
        "{}",
        session_page2.text
    );
    assert_no_secrets(&session_page2.text, &fx);
    send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/sessions?status=revoked&cursor={session_cursor}"),
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");

    // ---- Audit events ----
    let audit = send(app, Method::GET, ENDPOINTS[4], headers.clone(), None).await;
    assert_eq!(audit.status, StatusCode::OK, "{}", audit.text);
    assert_no_secrets(&audit.text, &fx);
    let audit_items = audit.body["items"].as_array().expect("audit items");
    let first = &audit_items[0];
    assert_eq!(first["action"], "token.authorization_denied");
    assert_eq!(first["outcome"], "denied");
    assert_eq!(first["actor_type"], "user");
    assert_eq!(first["account_id"], fx.owner.to_string());
    let revoked_audit = audit_items
        .iter()
        .find(|item| item["action"] == "token.revoked")
        .expect("token.revoked audit");
    assert_eq!(revoked_audit["metadata"]["token"], "[REDACTED]");
    assert_eq!(
        revoked_audit["metadata"]["nested"]["password"],
        "[REDACTED]"
    );
    // audit metadata is defensively redacted (token-shaped values are masked).
    assert_eq!(revoked_audit["metadata"]["token_prefix"], "[REDACTED]");
    assert_eq!(revoked_audit["target"]["kind"], "token", "{revoked_audit}");
    assert_eq!(revoked_audit["project_id"], fx.project2.to_string());
    let failed_login = audit_items
        .iter()
        .find(|item| item["action"] == "auth.login.failed")
        .expect("failed login audit");
    assert_eq!(failed_login["outcome"], "failure");
    assert_eq!(failed_login["actor_type"], "anonymous");
    assert_eq!(failed_login["metadata"]["detail"], "[REDACTED]");

    let by_action = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/audit-events?action=token.revoked",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(by_action.status, StatusCode::OK, "{}", by_action.text);
    assert_eq!(by_action.body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(by_action.body["items"][0]["action"], "token.revoked");
    let denied = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/audit-events?outcome=denied",
        headers.clone(),
        None,
    )
    .await;
    assert_ne!(denied.body["items"].as_array().expect("denied").len(), 0);
    assert!(
        denied.body["items"]
            .as_array()
            .expect("denied")
            .iter()
            .all(|item| item["outcome"] == "denied")
    );
    let by_project = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/audit-events?project_id={}", fx.project1),
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(by_project.body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        by_project.body["items"][0]["action"],
        "auth.login.succeeded"
    );
    let by_account = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/audit-events?account_id={}", fx.admin),
        headers.clone(),
        None,
    )
    .await;
    assert!(
        by_account.body["items"]
            .as_array()
            .expect("account audits")
            .iter()
            .all(|item| item["account_id"] == fx.admin.to_string())
    );
    let by_time = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/audit-events?action=token.authorization_denied&created_after=2026-12-15T11:31:30.000Z",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(by_time.status, StatusCode::OK, "{}", by_time.text);
    let by_time_items = by_time.body["items"].as_array().expect("time audits");
    assert_eq!(by_time_items.len(), 1);
    assert_eq!(by_time_items[0]["action"], "token.authorization_denied");
    let before_time = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/audit-events?action=token.revoked&created_before=2026-12-15T11:32:00.000Z",
        headers.clone(),
        None,
    )
    .await;
    let before_time_items = before_time.body["items"].as_array().expect("before time");
    assert_eq!(before_time_items.len(), 1);
    assert_eq!(before_time_items[0]["action"], "token.revoked");
    let outside_range = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/audit-events?action=token.revoked&created_after=2026-12-15T11:31:30.000Z",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(
        outside_range.body["items"].as_array().map(Vec::len),
        Some(0)
    );

    let audit_page1 = send(
        app,
        Method::GET,
        "/api/v1/ops/admin/audit-events?limit=2",
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(audit_page1.status, StatusCode::OK, "{}", audit_page1.text);
    assert_eq!(audit_page1.body["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(audit_page1.body["has_more"], true);
    let audit_cursor = audit_page1.body["next_cursor"]
        .as_str()
        .expect("audit cursor")
        .to_owned();
    let audit_page2 = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/audit-events?limit=2&cursor={audit_cursor}"),
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(audit_page2.status, StatusCode::OK, "{}", audit_page2.text);
    assert_eq!(audit_page2.body["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(audit_page2.body["items"][0]["action"], "token.revoked");
    assert_eq!(
        audit_page2.body["items"][1]["action"],
        "auth.login.succeeded"
    );
    send(
        app,
        Method::GET,
        &format!("/api/v1/ops/admin/audit-events?outcome=denied&cursor={audit_cursor}"),
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    send(
        app,
        Method::GET,
        "/api/v1/ops/admin/audit-events?cursor=bad",
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    send(
        app,
        Method::GET,
        "/api/v1/ops/admin/audit-events?outcome=bogus",
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/admin/audit-events?action=%20",
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/admin/audit-events?extra=1",
        headers.clone(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // No project-scoped visibility: a global admin PAT with an empty project allowlist still sees
    // rows owned by all accounts; non-admin tokens/sessions never reach any endpoint (auth test).
    let global_pat = send(
        app,
        Method::GET,
        ENDPOINTS[1],
        bearer_headers(&fx.admin_pat_ops.token),
        None,
    )
    .await;
    assert_eq!(global_pat.status, StatusCode::OK, "{}", global_pat.text);
    assert_eq!(global_pat.body["items"].as_array().map(Vec::len), Some(6));
}

fn assert_single_email(response: &p7_02_support::TestResponse, email: &str) {
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(response.body["items"][0]["email"], email);
}
