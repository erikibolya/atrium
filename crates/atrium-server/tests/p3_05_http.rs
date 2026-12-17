//! P3-05 HTTP/router integration tests: auth/role/PAT/agent-token/CSRF matrix, Proposed
//! visibility, project isolation, archived 409, validation/caps, ETag/revisions, idempotency,
//! pagination, active-slice reads and absence of any curator HTTP route.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p2_07_support/mod.rs"]
mod p207;
mod support;

use atrium_contracts::scopes::Scope;
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use p207::{
    TestApp, TestResponse, add_membership, bearer_headers, create_pat, login, seed_account,
    seed_project, send_json,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::{TestDatabase, migrated_test_db_or_skip};

const FAKE_SECRET: &str = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";

async fn seed_agent_token(pool: &PgPool, created_by: Uuid, project: Uuid) -> String {
    let generated = generate_token(TokenKind::Agent).expect("agent token");
    let record = NewAgentToken {
        id: Uuid::now_v7(),
        name: "P3-05 knowledge agent token".to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: vec![Scope::parse("worker:claim").expect("scope")],
        expires_at: None,
        project_ids: vec![project],
        team_ids: Vec::new(),
        created_by,
        created_at: OffsetDateTime::now_utc(),
    };
    TokenRepository::new(pool.clone())
        .create_agent_token(&record)
        .await
        .expect("create agent token");
    generated.token
}

fn propose_body(title: &str, body: &str, scope: &str, stable_key: Option<&str>) -> Value {
    let mut value = json!({
        "title": title,
        "body": body,
        "scope": scope,
        "summary": "Short summary",
        "citations": [
            {"kind": "task", "reference": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03", "label": "Task"}
        ]
    });
    if scope == "role" {
        value["role_key"] = json!("programmer");
    }
    if let Some(key) = stable_key {
        value["stable_key"] = json!(key);
    }
    value
}

fn knowledge_url(project: Uuid) -> String {
    format!("/api/v1/projects/{project}/knowledge")
}

fn proposal_url(project: Uuid) -> String {
    format!("/api/v1/projects/{project}/knowledge/proposals")
}

fn with_csrf_headers(session: &p207::Session) -> HeaderMap {
    session.mutation_headers()
}

async fn propose(app: &TestApp, project: Uuid, headers: HeaderMap, body: &Value) -> TestResponse {
    send_json(
        app,
        Method::POST,
        &proposal_url(project),
        headers,
        Some(body),
    )
    .await
}

async fn approve(
    app: &TestApp,
    project: Uuid,
    document_id: &str,
    headers: HeaderMap,
    body: Option<&Value>,
) -> TestResponse {
    let uri = format!("/api/v1/projects/{project}/knowledge/{document_id}/approve");
    send_json(app, Method::POST, &uri, headers, body.or(Some(&json!({})))).await
}

async fn reject(
    app: &TestApp,
    project: Uuid,
    document_id: &str,
    headers: HeaderMap,
    body: Option<&Value>,
) -> TestResponse {
    let uri = format!("/api/v1/projects/{project}/knowledge/{document_id}/reject");
    send_json(app, Method::POST, &uri, headers, body.or(Some(&json!({})))).await
}

async fn create_active_via_http(
    app: &TestApp,
    project: Uuid,
    session: &p207::Session,
    body: &Value,
) -> String {
    let response = propose(app, project, with_csrf_headers(session), body).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let id = response.body["id"].as_str().expect("id").to_owned();
    let approved = approve(
        app,
        project,
        &id,
        with_csrf_headers(session),
        Some(&json!({"expected_revision": 1})),
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(approved.body["status"], json!("active"));
    id
}

struct HttpFixture {
    db: TestDatabase,
    app: TestApp,
    owner: Uuid,
    manager: Uuid,
    member: Uuid,
    project: Uuid,
    project_b: Uuid,
}

async fn fixture(test_name: &str) -> Option<HttpFixture> {
    let db = migrated_test_db_or_skip(test_name).await?;
    let app = TestApp::new(&db, 1024 * 1024);
    let pool = db.pool();
    let owner = seed_account(pool, "owner-p305@example.test", "owner").await;
    let manager = seed_account(pool, "manager-p305@example.test", "member").await;
    let member = seed_account(pool, "member-p305@example.test", "member").await;
    let viewer = seed_account(pool, "viewer-p305@example.test", "member").await;
    let tester = seed_account(pool, "tester-p305@example.test", "member").await;
    let outsider = seed_account(pool, "outsider-p305@example.test", "member").await;
    let project = seed_project(pool, "p305-http-project", manager).await;
    let project_b = seed_project(pool, "p305-http-project-b", outsider).await;
    add_membership(pool, project, manager, "manager", manager).await;
    add_membership(pool, project, member, "member", manager).await;
    add_membership(pool, project, viewer, "viewer", manager).await;
    add_membership(pool, project, tester, "tester", manager).await;
    add_membership(pool, project_b, outsider, "manager", outsider).await;
    Some(HttpFixture {
        db,
        app,
        owner,
        manager,
        member,
        project,
        project_b,
    })
}

#[tokio::test]
async fn http_auth_matrix_propose_read_approve_reject() {
    let Some(fixture) = fixture("http_auth_matrix_propose_read_approve_reject").await else {
        return;
    };
    let app = &fixture.app;
    let pool = fixture.db.pool();
    let project = fixture.project;
    let manager_session = login(app, "manager-p305@example.test").await;
    let member_session = login(app, "member-p305@example.test").await;
    let viewer_session = login(app, "viewer-p305@example.test").await;
    let tester_session = login(app, "tester-p305@example.test").await;
    let outsider_session = login(app, "outsider-p305@example.test").await;
    let owner_session = login(app, "owner-p305@example.test").await;

    // Unauthenticated and CSRF enforcement.
    let anon = propose(
        app,
        project,
        HeaderMap::new(),
        &propose_body("Anon", "Body", "project", None),
    )
    .await;
    anon.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    let no_csrf = propose(
        app,
        project,
        member_session.read_headers(),
        &propose_body("No CSRF", "Body", "project", None),
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Role matrix for propose.
    let member_propose = propose(
        app,
        project,
        with_csrf_headers(&member_session),
        &propose_body("Member proposal", "Member body", "project", None),
    )
    .await;
    assert_eq!(
        member_propose.status,
        StatusCode::OK,
        "{}",
        member_propose.text
    );
    assert_eq!(member_propose.body["status"], json!("proposed"));
    assert_eq!(member_propose.body["origin"], json!("proposal"));
    assert_eq!(member_propose.body["revision"], json!(1));
    assert_eq!(member_propose.header("etag"), Some("W/\"1\""));
    let member_doc = member_propose.body["id"].as_str().expect("id").to_owned();

    for (session, expected) in [
        (&viewer_session, StatusCode::FORBIDDEN),
        (&tester_session, StatusCode::FORBIDDEN),
        (&outsider_session, StatusCode::NOT_FOUND),
    ] {
        let response = propose(
            app,
            project,
            with_csrf_headers(session),
            &propose_body("Denied", "Body", "project", None),
        )
        .await;
        assert_eq!(response.status, expected, "{}", response.text);
        if expected == StatusCode::FORBIDDEN {
            response.assert_error(StatusCode::FORBIDDEN, "forbidden");
        } else {
            response.assert_error(StatusCode::NOT_FOUND, "not_found");
        }
    }

    // Manager proposes one document; owner (global) approves it; manager proposes+rejects another.
    let owner_proposed = propose(
        app,
        project,
        with_csrf_headers(&manager_session),
        &propose_body("Owner-approved doc", "Active body", "project", None),
    )
    .await;
    assert_eq!(
        owner_proposed.status,
        StatusCode::OK,
        "{}",
        owner_proposed.text
    );
    let owner_doc = owner_proposed.body["id"].as_str().expect("id").to_owned();
    let owner_approve = approve(
        app,
        project,
        &owner_doc,
        with_csrf_headers(&owner_session),
        Some(&json!({"expected_revision": 1})),
    )
    .await;
    assert_eq!(
        owner_approve.status,
        StatusCode::OK,
        "{}",
        owner_approve.text
    );
    assert_eq!(owner_approve.body["status"], json!("active"));
    assert_eq!(
        owner_approve.body["approved_by"],
        json!(fixture.owner.to_string())
    );
    assert_eq!(owner_approve.header("etag"), Some("W/\"2\""));

    let rejected_proposed = propose(
        app,
        project,
        with_csrf_headers(&manager_session),
        &propose_body("To reject", "Rejected body", "project", None),
    )
    .await;
    assert_eq!(rejected_proposed.status, StatusCode::OK);
    let rejected_doc = rejected_proposed.body["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let reject_response = reject(
        app,
        project,
        &rejected_doc,
        with_csrf_headers(&manager_session),
        Some(&json!({"expected_revision": 1, "note": "Not suitable"})),
    )
    .await;
    assert_eq!(
        reject_response.status,
        StatusCode::OK,
        "{}",
        reject_response.text
    );
    assert_eq!(reject_response.body["status"], json!("rejected"));
    assert_eq!(reject_response.body["decision_note"], json!("Not suitable"));

    // Human-only approval: member/viewer/tester/outsider denied; PATs always denied.
    for (session, expected) in [
        (&member_session, StatusCode::FORBIDDEN),
        (&viewer_session, StatusCode::FORBIDDEN),
        (&tester_session, StatusCode::FORBIDDEN),
        (&outsider_session, StatusCode::NOT_FOUND),
    ] {
        let response = approve(
            app,
            project,
            &member_doc,
            with_csrf_headers(session),
            Some(&json!({})),
        )
        .await;
        assert_eq!(response.status, expected, "{}", response.text);
    }
    let manager_pat = create_pat(
        pool,
        fixture.manager,
        &[project],
        &["knowledge:propose", "knowledge:read", "ops:admin"],
        false,
        "manager-approve-pat",
    )
    .await;
    let pat_approve = approve(
        app,
        project,
        &member_doc,
        bearer_headers(&manager_pat),
        Some(&json!({})),
    )
    .await;
    pat_approve.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let read_only_manager_pat = create_pat(
        pool,
        fixture.manager,
        &[project],
        &["knowledge:propose", "knowledge:read", "ops:admin"],
        true,
        "manager-readonly-pat",
    )
    .await;
    let read_only_approve = approve(
        app,
        project,
        &member_doc,
        bearer_headers(&read_only_manager_pat),
        Some(&json!({})),
    )
    .await;
    read_only_approve.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let manager_propose_pat = create_pat(
        pool,
        fixture.manager,
        &[project],
        &["knowledge:propose"],
        false,
        "manager-propose-only-pat",
    )
    .await;
    let pat_approve_no_scope = approve(
        app,
        project,
        &member_doc,
        bearer_headers(&manager_propose_pat),
        Some(&json!({})),
    )
    .await;
    pat_approve_no_scope.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    // Missing CSRF on manager session approval.
    let approve_no_csrf = approve(
        app,
        project,
        &member_doc,
        manager_session.read_headers(),
        Some(&json!({})),
    )
    .await;
    approve_no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Manager session approves the member's proposal.
    let approve_member = approve(
        app,
        project,
        &member_doc,
        with_csrf_headers(&manager_session),
        Some(&json!({"expected_revision": 1})),
    )
    .await;
    assert_eq!(
        approve_member.status,
        StatusCode::OK,
        "{}",
        approve_member.text
    );
    assert_eq!(approve_member.body["status"], json!("active"));
    assert_eq!(
        approve_member.body["approved_by"],
        json!(fixture.manager.to_string())
    );

    // PAT propose/read scopes, allowlist and read-only checks.
    let member_pat = create_pat(
        pool,
        fixture.member,
        &[project],
        &["knowledge:propose", "knowledge:read"],
        false,
        "member-rw-pat",
    )
    .await;
    let pat_propose = propose(
        app,
        project,
        bearer_headers(&member_pat),
        &propose_body("PAT proposal", "PAT body", "project", None),
    )
    .await;
    assert_eq!(pat_propose.status, StatusCode::OK, "{}", pat_propose.text);
    let pat_doc = pat_propose.body["id"].as_str().expect("id").to_owned();
    let pat_list = send_json(
        app,
        Method::GET,
        &knowledge_url(project),
        bearer_headers(&member_pat),
        None,
    )
    .await;
    assert_eq!(pat_list.status, StatusCode::OK, "{}", pat_list.text);

    let read_only_pat = create_pat(
        pool,
        fixture.member,
        &[project],
        &["knowledge:propose", "knowledge:read"],
        true,
        "member-readonly-pat",
    )
    .await;
    let ro_propose = propose(
        app,
        project,
        bearer_headers(&read_only_pat),
        &propose_body("RO proposal", "Body", "project", None),
    )
    .await;
    ro_propose.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let ro_list = send_json(
        app,
        Method::GET,
        &knowledge_url(project),
        bearer_headers(&read_only_pat),
        None,
    )
    .await;
    assert_eq!(ro_list.status, StatusCode::OK, "{}", ro_list.text);

    let propose_only_pat = create_pat(
        pool,
        fixture.member,
        &[project],
        &["knowledge:propose"],
        false,
        "member-propose-only-pat",
    )
    .await;
    let no_read = send_json(
        app,
        Method::GET,
        &knowledge_url(project),
        bearer_headers(&propose_only_pat),
        None,
    )
    .await;
    no_read.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let wrong_project_pat = create_pat(
        pool,
        fixture.member,
        &[fixture.project_b],
        &["knowledge:propose", "knowledge:read"],
        false,
        "member-wrong-project-pat",
    )
    .await;
    let wrong_allowlist = propose(
        app,
        project,
        bearer_headers(&wrong_project_pat),
        &propose_body("Wrong project", "Body", "project", None),
    )
    .await;
    wrong_allowlist.assert_error(StatusCode::NOT_FOUND, "not_found");
    let wrong_allowlist_read = send_json(
        app,
        Method::GET,
        &knowledge_url(project),
        bearer_headers(&wrong_project_pat),
        None,
    )
    .await;
    wrong_allowlist_read.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Agent tokens are denied globally on knowledge routes.
    let agent_token = seed_agent_token(pool, fixture.manager, project).await;
    for (method, uri) in [
        (Method::GET, knowledge_url(project)),
        (Method::POST, proposal_url(project)),
        (
            Method::POST,
            format!("/api/v1/projects/{project}/knowledge/{pat_doc}/approve"),
        ),
    ] {
        let response = send_json(
            app,
            method,
            &uri,
            bearer_headers(&agent_token),
            Some(&json!({})),
        )
        .await;
        response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }

    // Visibility: default list is Active only; non-manager sees own proposed/rejected only.
    let viewer_list = send_json(
        app,
        Method::GET,
        &knowledge_url(project),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(viewer_list.status, StatusCode::OK, "{}", viewer_list.text);
    let viewer_ids: Vec<String> = viewer_list.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["id"].as_str().map(str::to_owned))
        .collect();
    assert!(viewer_ids.contains(&owner_doc));
    assert!(viewer_ids.contains(&member_doc));
    assert!(!viewer_ids.contains(&rejected_doc));
    assert!(!viewer_ids.contains(&pat_doc));
    assert!(
        viewer_list.body["items"]
            .as_array()
            .expect("items")
            .iter()
            .all(|item| item["status"] == json!("active"))
    );

    let pending_own = propose(
        app,
        project,
        with_csrf_headers(&member_session),
        &propose_body("Member pending", "Pending body", "project", None),
    )
    .await;
    assert_eq!(pending_own.status, StatusCode::OK, "{}", pending_own.text);
    let pending_own_id = pending_own.body["id"].as_str().expect("id").to_owned();
    let manager_pending = propose(
        app,
        project,
        with_csrf_headers(&manager_session),
        &propose_body("Manager pending", "Pending body", "project", None),
    )
    .await;
    assert_eq!(manager_pending.status, StatusCode::OK);
    let manager_pending_id = manager_pending.body["id"].as_str().expect("id").to_owned();

    let member_pending_list = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge?status=proposed"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        member_pending_list.status,
        StatusCode::OK,
        "{}",
        member_pending_list.text
    );
    let ids: Vec<&str> = member_pending_list.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    assert!(ids.contains(&pending_own_id.as_str()));
    assert!(!ids.contains(&manager_pending_id.as_str()));
    // The PAT proposal was created by the same member account, so the proposer sees it.
    assert!(ids.contains(&pat_doc.as_str()));

    let manager_pending_list = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge?status=proposed"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        manager_pending_list.status,
        StatusCode::OK,
        "{}",
        manager_pending_list.text
    );
    let ids: Vec<&str> = manager_pending_list.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    assert!(ids.contains(&pending_own_id.as_str()));
    assert!(ids.contains(&manager_pending_id.as_str()));
    assert!(ids.contains(&pat_doc.as_str()));

    let viewer_get_proposed = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/{pending_own_id}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    viewer_get_proposed.assert_error(StatusCode::NOT_FOUND, "not_found");
    let member_get_own = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/{pending_own_id}"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        member_get_own.status,
        StatusCode::OK,
        "{}",
        member_get_own.text
    );
    let manager_get_member = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/{pending_own_id}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        manager_get_member.status,
        StatusCode::OK,
        "{}",
        manager_get_member.text
    );

    // Project isolation: non-member of B gets 404; member of A cannot read B via id or list.
    let outsider_get = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/{owner_doc}"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_get.assert_error(StatusCode::NOT_FOUND, "not_found");
    let member_b_list = send_json(
        app,
        Method::GET,
        &knowledge_url(fixture.project_b),
        member_session.read_headers(),
        None,
    )
    .await;
    member_b_list.assert_error(StatusCode::NOT_FOUND, "not_found");
    let wrong_project_doc = send_json(
        app,
        Method::GET,
        &format!(
            "/api/v1/projects/{}/knowledge/{owner_doc}",
            fixture.project_b
        ),
        member_session.read_headers(),
        None,
    )
    .await;
    wrong_project_doc.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Audit/event rows persisted for the HTTP mutations; no secrets or bodies in metadata.
    let actions: Vec<String> =
        sqlx::query_scalar("SELECT action FROM audit_events WHERE project_id = $1 ORDER BY seq")
            .bind(project)
            .fetch_all(pool)
            .await
            .expect("audit actions");
    assert!(actions.iter().any(|action| action == "knowledge.proposed"));
    assert!(actions.iter().any(|action| action == "knowledge.approved"));
    assert!(actions.iter().any(|action| action == "knowledge.rejected"));
    let event_types: Vec<String> =
        sqlx::query_scalar("SELECT type FROM events WHERE project_id = $1 ORDER BY seq")
            .bind(project)
            .fetch_all(pool)
            .await
            .expect("event types");
    assert!(event_types.iter().any(|kind| kind == "knowledge.approved"));
    assert!(event_types.iter().any(|kind| kind == "knowledge.rejected"));

    fixture.db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn http_validation_revisions_idempotency_and_archived_project() {
    let Some(fixture) = fixture("http_validation_revisions_idempotency_and_archived_project").await
    else {
        return;
    };
    let app = &fixture.app;
    let pool = fixture.db.pool();
    let project = fixture.project;
    let manager_session = login(app, "manager-p305@example.test").await;
    let member_session = login(app, "member-p305@example.test").await;

    // Validation/caps/secrets never persist rows or echo secret values.
    let secret_body = propose_body("Secret", &format!("Leaked {FAKE_SECRET}"), "project", None);
    let secret_response = propose(
        app,
        project,
        with_csrf_headers(&member_session),
        &secret_body,
    )
    .await;
    secret_response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        secret_response.body["error"]["details"]["issues"][0]["path"],
        json!("/body")
    );
    assert_eq!(
        secret_response.body["error"]["details"]["issues"][0]["code"],
        json!("secret_detected")
    );
    assert!(!secret_response.text.contains(FAKE_SECRET));
    let docs: i64 = sqlx::query_scalar("SELECT count(*) FROM knowledge_documents")
        .fetch_one(pool)
        .await
        .expect("docs");
    assert_eq!(docs, 0);

    let reserved = propose(
        app,
        project,
        with_csrf_headers(&member_session),
        &propose_body("Reserved", "Body", "project", Some("project-guidelines")),
    )
    .await;
    reserved.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        reserved.body["error"]["details"]["issues"]
            .as_array()
            .expect("issues")
            .iter()
            .any(|issue| issue["code"] == json!("reserved_key"))
    );

    let mut long_title = propose_body(&"t".repeat(201), "Body", "project", None);
    long_title["summary"] = Value::Null;
    let long_title_response = propose(
        app,
        project,
        with_csrf_headers(&member_session),
        &long_title,
    )
    .await;
    long_title_response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        long_title_response.body["error"]["details"]["issues"]
            .as_array()
            .expect("issues")
            .iter()
            .any(|issue| issue["path"] == json!("/title") && issue["code"] == json!("too_long"))
    );

    let mut unknown_field = propose_body("Title", "Body", "project", None);
    unknown_field["status"] = json!("active");
    let unknown_response = propose(
        app,
        project,
        with_csrf_headers(&member_session),
        &unknown_field,
    )
    .await;
    unknown_response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Body request cap (64 KiB) returns 413 payload_too_large.
    let huge = propose_body("Huge", &"x".repeat(70_000), "project", None);
    let huge_response = propose(app, project, with_csrf_headers(&member_session), &huge).await;
    huge_response.assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");
    assert!(huge_response.body["error"]["details"]["max_bytes"].is_u64());

    // Idempotency replay/conflict on propose.
    let mut headers = with_csrf_headers(&member_session);
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("p305-http-propose-1"),
    );
    let body = propose_body("Idempotent", "Idempotent body", "project", None);
    let first = propose(app, project, headers.clone(), &body).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let first_id = first.body["id"].as_str().expect("id").to_owned();
    let replay = propose(app, project, headers.clone(), &body).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body["id"], json!(first_id));
    let conflict = propose(
        app,
        project,
        headers,
        &propose_body("Different", "Different body", "project", None),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    // Invalid idempotency header rejected.
    let mut bad_headers = with_csrf_headers(&member_session);
    bad_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("   "),
    );
    let bad_idem = propose(app, project, bad_headers, &body).await;
    bad_idem.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Revision / ETag checks and conflict semantics.
    let mut wrong_if_match = with_csrf_headers(&manager_session);
    wrong_if_match.insert(header::IF_MATCH, HeaderValue::from_static("W/\"9\""));
    let wrong_match = approve(app, project, &first_id, wrong_if_match, Some(&json!({}))).await;
    wrong_match.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(wrong_match.body["error"]["details"]["revision"], json!(1));
    let wrong_body_revision = approve(
        app,
        project,
        &first_id,
        with_csrf_headers(&manager_session),
        Some(&json!({"expected_revision": 9})),
    )
    .await;
    wrong_body_revision.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(
        wrong_body_revision.body["error"]["details"]["revision"],
        json!(1)
    );

    let mut approve_headers = with_csrf_headers(&manager_session);
    approve_headers.insert(header::IF_MATCH, HeaderValue::from_static("W/\"1\""));
    approve_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("p305-http-approve-1"),
    );
    let approved = approve(
        app,
        project,
        &first_id,
        approve_headers.clone(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(approved.body["status"], json!("active"));
    assert_eq!(approved.body["revision"], json!(2));
    assert_eq!(approved.header("etag"), Some("W/\"2\""));
    let approve_replay = approve(app, project, &first_id, approve_headers, Some(&json!({}))).await;
    assert_eq!(
        approve_replay.status,
        StatusCode::OK,
        "{}",
        approve_replay.text
    );
    assert_eq!(
        approve_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    let approved_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_document_history WHERE document_id = $1 AND action = 'approved'",
    )
    .bind(Uuid::parse_str(&first_id).expect("uuid"))
    .fetch_one(pool)
    .await
    .expect("approved history");
    assert_eq!(approved_rows, 1);

    let approve_again = approve(
        app,
        project,
        &first_id,
        with_csrf_headers(&manager_session),
        Some(&json!({})),
    )
    .await;
    approve_again.assert_error(StatusCode::CONFLICT, "conflict");
    let reject_active = reject(
        app,
        project,
        &first_id,
        with_csrf_headers(&manager_session),
        Some(&json!({})),
    )
    .await;
    reject_active.assert_error(StatusCode::CONFLICT, "conflict");

    // Archived project: reads allowed, mutations 409 conflict.
    let pending = propose(
        app,
        project,
        with_csrf_headers(&member_session),
        &propose_body("Pending before archive", "Body", "project", None),
    )
    .await;
    assert_eq!(pending.status, StatusCode::OK, "{}", pending.text);
    let pending_id = pending.body["id"].as_str().expect("id").to_owned();
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("archive project");

    let read_active = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/{first_id}"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(read_active.status, StatusCode::OK, "{}", read_active.text);
    let list_archived = send_json(
        app,
        Method::GET,
        &knowledge_url(project),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        list_archived.status,
        StatusCode::OK,
        "{}",
        list_archived.text
    );
    let archive_propose = propose(
        app,
        project,
        with_csrf_headers(&member_session),
        &propose_body("After archive", "Body", "project", None),
    )
    .await;
    archive_propose.assert_error(StatusCode::CONFLICT, "conflict");
    let archive_approve = approve(
        app,
        project,
        &pending_id,
        with_csrf_headers(&manager_session),
        Some(&json!({})),
    )
    .await;
    archive_approve.assert_error(StatusCode::CONFLICT, "conflict");
    let archive_reject = reject(
        app,
        project,
        &pending_id,
        with_csrf_headers(&manager_session),
        Some(&json!({})),
    )
    .await;
    archive_reject.assert_error(StatusCode::CONFLICT, "conflict");

    fixture.db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn http_pagination_active_slice_history_and_no_curator_route() {
    let Some(fixture) = fixture("http_pagination_active_slice_history_and_no_curator_route").await
    else {
        return;
    };
    let app = &fixture.app;
    let pool = fixture.db.pool();
    let project = fixture.project;
    let manager_session = login(app, "manager-p305@example.test").await;
    let viewer_session = login(app, "viewer-p305@example.test").await;
    let member_session = login(app, "member-p305@example.test").await;

    // Create active project + role guidance, one supersede chain, and a pending proposal.
    let project_doc = create_active_via_http(
        app,
        project,
        &manager_session,
        &propose_body(
            "Project guidance",
            "Project active guidance",
            "project",
            Some("project-style"),
        ),
    )
    .await;
    let role_doc = create_active_via_http(
        app,
        project,
        &manager_session,
        &propose_body(
            "Programmer guidance",
            "Programmer active guidance",
            "role",
            Some("programmer-style"),
        ),
    )
    .await;
    let v1 = create_active_via_http(
        app,
        project,
        &manager_session,
        &propose_body("Chain v1", "Chain v1 body", "project", Some("chain-style")),
    )
    .await;
    let v2 = create_active_via_http(
        app,
        project,
        &manager_session,
        &propose_body("Chain v2", "Chain v2 body", "project", Some("chain-style")),
    )
    .await;
    let pending = propose(
        app,
        project,
        with_csrf_headers(&member_session),
        &propose_body("Pending guidance", "Pending body", "project", None),
    )
    .await;
    assert_eq!(pending.status, StatusCode::OK, "{}", pending.text);
    let pending_id = pending.body["id"].as_str().expect("id").to_owned();

    // Active slice read: only Active same-project matching role/project docs.
    let active_slice = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/active?role_key=programmer"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(active_slice.status, StatusCode::OK, "{}", active_slice.text);
    let slice_ids: Vec<&str> = active_slice.body["documents"]
        .as_array()
        .expect("documents")
        .iter()
        .filter_map(|doc| doc["document_id"].as_str())
        .collect();
    assert!(slice_ids.contains(&project_doc.as_str()));
    assert!(slice_ids.contains(&role_doc.as_str()));
    assert!(slice_ids.contains(&v2.as_str()));
    assert!(!slice_ids.contains(&v1.as_str()));
    assert!(!slice_ids.contains(&pending_id.as_str()));
    assert!(active_slice.body["truncated"].is_boolean());
    assert!(active_slice.body["total_bytes"].is_u64());
    assert!(
        active_slice.body["documents"]
            .as_array()
            .expect("documents")
            .iter()
            .all(|doc| doc["scope"] == json!("role") || doc["scope"] == json!("project"))
    );

    let bad_role = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/active?role_key=tester"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    bad_role.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let unknown_query = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge?unknown=1"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    unknown_query.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Pagination: newest-first Active rows, opaque cursor, invalid cursor/filter errors.
    let page_one = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge?limit=2"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page_one.status, StatusCode::OK, "{}", page_one.text);
    assert_eq!(page_one.body["items"].as_array().expect("items").len(), 2);
    assert_eq!(page_one.body["has_more"], json!(true));
    let cursor = page_one.body["next_cursor"]
        .as_str()
        .expect("next cursor")
        .to_owned();
    let page_two = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge?limit=2&cursor={cursor}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page_two.status, StatusCode::OK, "{}", page_two.text);
    assert_eq!(page_two.body["items"].as_array().expect("items").len(), 1);
    assert_eq!(page_two.body["has_more"], json!(false));
    assert!(page_two.body.get("next_cursor").is_none());

    let reused_cursor = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge?limit=1&cursor={cursor}&scope=role"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    reused_cursor.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    let bad_limit = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge?limit=0"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    bad_limit.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // History/supersede chain visible to members; pending hidden from viewer.
    let history = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/{v2}/history"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.text);
    assert_eq!(
        history.body["versions"].as_array().expect("versions").len(),
        2
    );
    assert_eq!(history.body["versions"][0]["id"], json!(v1));
    assert_eq!(history.body["versions"][1]["id"], json!(v2));
    assert!(
        history.body["history"]
            .as_array()
            .expect("history")
            .iter()
            .any(|entry| entry["action"] == json!("superseded"))
    );
    let pending_history = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/{pending_id}/history"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    pending_history.assert_error(StatusCode::NOT_FOUND, "not_found");

    // No HTTP route exposes the trusted curator (fallback returns the error envelope).
    let curator_paths = [
        format!("/api/v1/projects/{project}/knowledge/curate"),
        format!("/api/v1/projects/{project}/knowledge/{v2}/curate"),
        "/api/v1/curator/apply".to_owned(),
        "/api/v1/knowledge/curated".to_owned(),
        "/api/v1/knowledge/curator".to_owned(),
    ];
    for path in &curator_paths {
        let get_response =
            send_json(app, Method::GET, path, manager_session.read_headers(), None).await;
        get_response.assert_error(StatusCode::NOT_FOUND, "not_found");
        let post_response = send_json(
            app,
            Method::POST,
            path,
            with_csrf_headers(&manager_session),
            Some(&json!({"stable_key": "project-guidelines", "body": "hijack"})),
        )
        .await;
        if post_response.status == StatusCode::METHOD_NOT_ALLOWED {
            // `/knowledge/curate` overlaps the GET `{document_id}` path; POST is not mounted.
            assert!(post_response.status.is_client_error());
        } else {
            post_response.assert_error(StatusCode::NOT_FOUND, "not_found");
        }
    }
    // Direct HTTP proposal with a curator-defined key is rejected before persistence.
    let curator_key_body = propose_body(
        "Direct curated key",
        "Body",
        "project",
        Some("project-guidelines"),
    );
    let direct_curated = propose(
        app,
        project,
        with_csrf_headers(&manager_session),
        &curator_key_body,
    )
    .await;
    direct_curated.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let directly_active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_documents WHERE stable_key = 'project-guidelines'",
    )
    .fetch_one(pool)
    .await
    .expect("directly active count");
    assert_eq!(directly_active, 0);
    let active_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_documents WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("active count");
    assert_eq!(active_count, 3);

    fixture.db.cleanup().await.expect("cleanup");
}
