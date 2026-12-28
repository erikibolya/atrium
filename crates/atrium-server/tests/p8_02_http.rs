//! P8-02 Brief links and review/approval HTTP integration (real Postgres): same-project
//! knowledge/visual links, Proposed vs Active isolation (linking/approving never activates
//! knowledge), broken-link degradation, human review transitions/feedback/immutable approved
//! snapshots, conversion carry-through only approved Active citations, auth matrix.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::scopes::Scope;
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{
    TestApp, add_membership, bearer_headers, create_pat, login, seed_account, seed_project, send,
    send_json,
};
use support::db::migrated_test_db_or_skip;

fn headers_with(session: &p2_07_support::Session, extra: &[(&str, &str)]) -> HeaderMap {
    let mut headers = session.mutation_headers();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    for (name, value) in extra {
        headers.insert(
            HeaderName::from_bytes(name.as_bytes()).expect("header name"),
            HeaderValue::from_str(value).expect("header"),
        );
    }
    headers
}

fn brief_body() -> Value {
    json!({
        "title": "Linked brief",
        "description": "Brief with references",
        "graph": {
            "nodes": [
                {"id": "a", "kind": "task", "title": "Implement checkout", "text": "Body\n- [ ] passes", "x": 0.2, "y": 0.2}
            ],
            "edges": []
        }
    })
}

async fn insert_knowledge(
    pool: &PgPool,
    project: Uuid,
    account: Uuid,
    status: &str,
    title: &str,
    body: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    let content_bytes =
        i32::try_from(title.chars().count() + body.chars().count()).unwrap_or(i32::MAX);
    let hash = format!("sha256:{:064x}", id.as_u128());
    sqlx::query(
        "INSERT INTO knowledge_documents (id, project_id, scope, role_key, status, origin, title, \
         summary, body, citations, content_bytes, content_hash, caps, version, created_by, \
         approved_by, approved_at, revision) \
         VALUES ($1, $2, 'project', NULL, $3, 'proposal', $4, NULL, $5, '[]'::jsonb, $6, $7, \
         '{}'::jsonb, 1, $8, $9, $10, 1)",
    )
    .bind(id)
    .bind(project)
    .bind(status)
    .bind(title)
    .bind(body)
    .bind(content_bytes)
    .bind(hash)
    .bind(account)
    .bind((status == "active").then_some(account))
    .bind((status == "active").then_some(OffsetDateTime::now_utc()))
    .execute(pool)
    .await
    .expect("insert knowledge");
    id
}

async fn insert_visual_capture_round(
    pool: &PgPool,
    project: Uuid,
    account: Uuid,
    summary: &str,
) -> (Uuid, Uuid) {
    let artifact = Uuid::now_v7();
    let hex = format!("{:064x}", artifact.as_u128());
    sqlx::query(
        "INSERT INTO artifacts (id, project_id, uploaded_by, filename, mime, size_bytes, sha256, \
         storage_key, kind, created_at) VALUES ($1, $2, $3, 'capture.png', 'image/png', 32, $4, $5, \
         'capture_media', now())",
    )
    .bind(artifact)
    .bind(project)
    .bind(account)
    .bind(format!("sha256:{hex}"))
    .bind(format!("sha256/{}/{}/{}", &hex[0..2], &hex[2..4], hex))
    .execute(pool)
    .await
    .expect("artifact");
    let capture = Uuid::now_v7();
    let round = Uuid::now_v7();
    let mut tx = pool.begin().await.expect("tx");
    sqlx::query(
        "INSERT INTO visual_captures (id, project_id, round_id, kind, source, page_title, \
         viewport_width, viewport_height, device_scale_factor, scroll_x, scroll_y, \
         media_artifact_id, media_width, media_height, summary, created_by_kind, created_by_id, \
         created_by_account_id, created_at, submitted_at) \
         VALUES ($1, $2, $3, 'screenshot', 'desktop', 'Checkout page', 1440, 900, 1.0, 0.0, 0.0, \
         $4, 1440, 900, $5, 'user', $6, $7, now(), now())",
    )
    .bind(capture)
    .bind(project)
    .bind(round)
    .bind(artifact)
    .bind(summary)
    .bind(account.to_string())
    .bind(account)
    .execute(tx.as_mut())
    .await
    .expect("capture");
    sqlx::query(
        "INSERT INTO visual_rounds (id, project_id, capture_id, kind, round_number, summary, \
         created_by_kind, created_by_id, created_by_account_id, created_at, submitted_at) \
         VALUES ($1, $2, $3, 'intake', 1, $4, 'user', $5, $6, now(), now())",
    )
    .bind(round)
    .bind(project)
    .bind(capture)
    .bind(summary)
    .bind(account.to_string())
    .bind(account)
    .execute(tx.as_mut())
    .await
    .expect("round");
    tx.commit().await.expect("commit");
    (capture, round)
}

#[tokio::test]
async fn brief_links_respect_project_and_knowledge_lifecycle() {
    let Some(db) = migrated_test_db_or_skip("brief_links_lifecycle").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "p82-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p82-links", owner).await;
    let member = seed_account(&app.pool, "p82-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "p82-viewer@example.test", "member").await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    let owner_session = login(&app, "p82-owner@example.test").await;
    let member_session = login(&app, "p82-member@example.test").await;
    let viewer_session = login(&app, "p82-viewer@example.test").await;
    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&member_session, &[]),
        Some(&brief_body()),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let brief_id = created.body["id"].as_str().unwrap().to_owned();

    let proposed = insert_knowledge(
        &app.pool,
        project,
        owner,
        "proposed",
        "Proposed proposal <script>x</script>",
        "Proposed body text with secret hint",
    )
    .await;
    let active = insert_knowledge(
        &app.pool,
        project,
        owner,
        "active",
        "Active guidance",
        "Active body: always verify totals",
    )
    .await;
    let other_project = seed_project(&app.pool, "p82-other", owner).await;
    let foreign_doc = insert_knowledge(
        &app.pool,
        other_project,
        owner,
        "active",
        "Foreign doc",
        "Foreign body",
    )
    .await;
    let (capture, round) =
        insert_visual_capture_round(&app.pool, project, owner, "Overlap on checkout").await;
    let (foreign_capture, _) =
        insert_visual_capture_round(&app.pool, other_project, owner, "Foreign capture").await;

    let links_path = format!("/api/v1/projects/{project}/briefs/{brief_id}/links");
    // Manager links a Proposed knowledge doc: visible Proposed, never activated.
    let link_proposed = send_json(
        &app,
        Method::POST,
        &links_path,
        headers_with(&owner_session, &[]),
        Some(&json!({"kind": "knowledge_document", "target_id": proposed})),
    )
    .await;
    assert_eq!(
        link_proposed.status,
        StatusCode::OK,
        "{}",
        link_proposed.text
    );
    assert_eq!(link_proposed.body["target_status"], "proposed");
    assert!(
        !link_proposed.body["target_title"]
            .as_str()
            .unwrap()
            .contains("<script")
    );
    assert_eq!(link_proposed.body["broken"], false);
    let status_after: String =
        sqlx::query_scalar("SELECT status FROM knowledge_documents WHERE id = $1")
            .bind(proposed)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(
        status_after, "proposed",
        "linking must never activate knowledge"
    );

    // Non-manager member cannot see/link manager-proposed document -> 404 invisibility.
    let member_proposed = insert_knowledge(
        &app.pool,
        project,
        owner,
        "proposed",
        "Hidden proposed",
        "Hidden body",
    )
    .await;
    let member_denied = send_json(
        &app,
        Method::POST,
        &links_path,
        headers_with(&member_session, &[]),
        Some(&json!({"kind": "knowledge_document", "target_id": member_proposed})),
    )
    .await;
    member_denied.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Member links Active knowledge, capture and round.
    for (kind, target) in [
        ("knowledge_document", active),
        ("capture", capture),
        ("round", round),
    ] {
        let response = send_json(
            &app,
            Method::POST,
            &links_path,
            headers_with(&member_session, &[]),
            Some(&json!({"kind": kind, "target_id": target})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{kind}: {}", response.text);
        assert_eq!(response.body["broken"], false);
        if kind == "knowledge_document" {
            assert_eq!(response.body["target_status"], "active");
        }
    }

    // Cross-project knowledge/capture targets return 404 and create nothing.
    for (kind, target) in [
        ("knowledge_document", foreign_doc),
        ("capture", foreign_capture),
    ] {
        let response = send_json(
            &app,
            Method::POST,
            &links_path,
            headers_with(&owner_session, &[]),
            Some(&json!({"kind": kind, "target_id": target})),
        )
        .await;
        response.assert_error(StatusCode::NOT_FOUND, "not_found");
    }

    // Manager reads links and sees Proposed status visibly.
    let list = send(
        &app,
        Method::GET,
        &links_path,
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    let items = list.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 4);
    let proposed_view = items
        .iter()
        .find(|item| item["target_id"] == proposed.to_string())
        .unwrap();
    assert_eq!(proposed_view["target_status"], "proposed");
    // Viewer can read links but not mutate.
    let viewer_list = send(
        &app,
        Method::GET,
        &links_path,
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(viewer_list.status, StatusCode::OK, "{}", viewer_list.text);
    let viewer_add = send_json(
        &app,
        Method::POST,
        &links_path,
        headers_with(&viewer_session, &[]),
        Some(&json!({"kind": "capture", "target_id": capture})),
    )
    .await;
    viewer_add.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let link_id = items[0]["id"].as_str().unwrap().to_owned();
    let viewer_delete = send(
        &app,
        Method::DELETE,
        &format!("{links_path}/{link_id}"),
        viewer_session.mutation_headers(),
        None,
    )
    .await;
    viewer_delete.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Delete link -> 204; list drops it.
    let delete = send(
        &app,
        Method::DELETE,
        &format!("{links_path}/{link_id}"),
        member_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(delete.status, StatusCode::NO_CONTENT, "{}", delete.text);
    let list_after = send(
        &app,
        Method::GET,
        &links_path,
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list_after.body["items"].as_array().unwrap().len(), 3);

    // Missing/deleted target degrades gracefully (broken indicator, no leaked snapshot content).
    let missing_target = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO brief_links (id, brief_id, project_id, revision, kind, target_id, target_title, 
         target_excerpt, created_by) VALUES ($1, $2, $3, 1, 'capture', $4, 'Deleted capture', 
         'Deleted excerpt', $5)",
    )
    .bind(Uuid::now_v7())
    .bind(Uuid::parse_str(&brief_id).unwrap())
    .bind(project)
    .bind(missing_target)
    .bind(owner)
    .execute(&app.pool)
    .await
    .expect("insert broken link row");
    let list_broken = send(
        &app,
        Method::GET,
        &links_path,
        member_session.read_headers(),
        None,
    )
    .await;
    let broken = list_broken.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["target_id"] == missing_target.to_string())
        .unwrap();
    assert_eq!(broken["broken"], true);
    assert!(broken["target_title"].is_null());
    assert!(broken["target_excerpt"].is_null());

    // Project isolation for list/get: outsider 404; cross-project brief id 404.
    let _outsider = seed_account(&app.pool, "p82-outsider@example.test", "member").await;
    let outsider_session = login(&app, "p82-outsider@example.test").await;
    let hidden = send(
        &app,
        Method::GET,
        &links_path,
        outsider_session.read_headers(),
        None,
    )
    .await;
    hidden.assert_error(StatusCode::NOT_FOUND, "not_found");
    let wrong_brief = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{other_project}/briefs/{brief_id}/links"),
        owner_session.read_headers(),
        None,
    )
    .await;
    wrong_brief.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Read-only PAT denied link mutations; task:read PAT can list.
    let ro = create_pat(
        &app.pool,
        owner,
        &[project],
        &["task:read", "task:write"],
        true,
        "p82-ro",
    )
    .await;
    let ro_list = send(&app, Method::GET, &links_path, bearer_headers(&ro), None).await;
    assert_eq!(ro_list.status, StatusCode::OK, "{}", ro_list.text);
    let ro_add = send_json(
        &app,
        Method::POST,
        &links_path,
        bearer_headers(&ro),
        Some(&json!({"kind": "capture", "target_id": capture})),
    )
    .await;
    ro_add.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Agent token denied even on review routes.
    let generated = generate_token(TokenKind::Agent).expect("agent token");
    TokenRepository::new(app.pool.clone())
        .create_agent_token(&NewAgentToken {
            id: Uuid::now_v7(),
            name: "p82-agent".to_owned(),
            token_hash: generated.token_hash.clone(),
            token_prefix: generated.token_prefix.clone(),
            scopes: vec![Scope::parse("worker:claim").unwrap()],
            expires_at: None,
            project_ids: vec![project],
            team_ids: Vec::new(),
            created_by: owner,
            created_at: OffsetDateTime::now_utc(),
        })
        .await
        .expect("agent token");
    let agent = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/review/approve"),
        bearer_headers(&generated.token),
        None,
    )
    .await;
    agent.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
}

#[tokio::test]
async fn brief_link_writes_cannot_outlive_a_session() {
    let Some(db) = migrated_test_db_or_skip("brief_link_session").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "references", owner).await;
    let session = login(&app, "owner@example.test").await;
    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&session, &[]),
        Some(&brief_body()),
    )
    .await;
    let base = format!(
        "/api/v1/projects/{project}/briefs/{}/links",
        created.body["id"].as_str().unwrap()
    );
    let target = insert_knowledge(&app.pool, project, owner, "active", "Style", "Background").await;
    let body = json!({"kind":"knowledge_document","target_id":target});
    let add = async |session: &p2_07_support::Session| {
        send_json(
            &app,
            Method::POST,
            &base,
            headers_with(session, &[]),
            Some(&body),
        )
        .await
    };
    let revoke = async || {
        sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 AND revoked_at IS NULL RETURNING id")
            .bind(owner).fetch_one(&app.pool).await.unwrap();
    };
    let rows = async || {
        sqlx::query_as::<_,(i64,i64,i64)>(
        "SELECT (SELECT count(*) FROM brief_links),(SELECT count(*) FROM audit_events WHERE action IN ('brief.link_added','brief.link_removed')),
         (SELECT count(*) FROM events WHERE type='brief.link_changed')"
    ).fetch_one(&app.pool).await.unwrap()
    };
    let stale = support::db::during_write(&app.pool, "audit_events", add(&session), revoke()).await;
    assert_eq!(stale.status, StatusCode::UNAUTHORIZED);
    assert_eq!(rows().await, (0, 0, 0));
    let next = login(&app, "owner@example.test").await;
    let saved = add(&next).await;
    assert_eq!(saved.status, StatusCode::OK);
    let before = rows().await;
    assert_eq!(before.0, 1);
    assert_eq!(before.1, 1);
    let remove = support::db::during_write(
        &app.pool,
        "audit_events",
        send_json(
            &app,
            Method::DELETE,
            &format!("{base}/{}", saved.body["id"].as_str().unwrap()),
            headers_with(&next, &[]),
            None,
        ),
        revoke(),
    )
    .await;
    assert_eq!(remove.status, StatusCode::UNAUTHORIZED);
    assert_eq!(rows().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn brief_link_creation_replay_and_list_work_with_one_database_connection() {
    let Some(db) = migrated_test_db_or_skip("brief_link_pool").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "member@example.test", "member").await;
    let project = seed_project(&app.pool, "references", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let session = login(&app, "member@example.test").await;
    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&session, &[]),
        Some(&brief_body()),
    )
    .await;
    let id = created.body["id"].as_str().unwrap();
    let brief = format!("/api/v1/projects/{project}/briefs/{id}");
    let base = format!("{brief}/links");
    let target = insert_knowledge(&app.pool, project, owner, "active", "Style", "Background").await;
    let body = json!({"kind":"knowledge_document","target_id":target});
    let add = async || {
        send_json(
            &app,
            Method::POST,
            &base,
            headers_with(&session, &[]),
            Some(&body),
        )
        .await
    };
    let saved = support::db::with_one_connection(&app.pool, add()).await;
    assert_eq!(saved.status, StatusCode::OK);
    let replay = support::db::with_one_connection(&app.pool, add()).await;
    assert_eq!(replay.body, saved.body);
    let list = support::db::with_one_connection(
        &app.pool,
        send_json(&app, Method::GET, &base, session.read_headers(), None),
    )
    .await;
    assert_eq!(list.body["items"], json!([saved.body]));
    let edit = send_json(
        &app,
        Method::PATCH,
        &brief,
        headers_with(&session, &[]),
        Some(&json!({"title":"Updated"})),
    )
    .await;
    assert_eq!(edit.status, StatusCode::OK);
    let old = format!("{base}/{}", saved.body["id"].as_str().unwrap());
    let stale = send_json(
        &app,
        Method::DELETE,
        &old,
        headers_with(&session, &[("if-match", "W/\"1\"")]),
        None,
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    let hidden = send_json(
        &app,
        Method::DELETE,
        &old,
        headers_with(&session, &[]),
        None,
    )
    .await;
    hidden.assert_error(StatusCode::NOT_FOUND, "not_found");
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM brief_links")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(rows, 2);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn brief_review_flow_immutable_approved_and_conversion_citations() {
    let Some(db) = migrated_test_db_or_skip("brief_review_flow").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "p82-rev-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p82-review", owner).await;
    let member = seed_account(&app.pool, "p82-rev-member@example.test", "member").await;
    let reviewer = seed_account(&app.pool, "p82-rev-reviewer@example.test", "member").await;
    let viewer = seed_account(&app.pool, "p82-rev-viewer@example.test", "member").await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, reviewer, "manager", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    let member_session = login(&app, "p82-rev-member@example.test").await;
    let reviewer_session = login(&app, "p82-rev-reviewer@example.test").await;
    let viewer_session = login(&app, "p82-rev-viewer@example.test").await;

    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&member_session, &[]),
        Some(&brief_body()),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let brief_id = created.body["id"].as_str().unwrap().to_owned();
    let base = format!("/api/v1/projects/{project}/briefs/{brief_id}");

    let active = insert_knowledge(
        &app.pool,
        project,
        owner,
        "active",
        "Active totals rule",
        "Active body: totals must match invoice lines",
    )
    .await;
    let proposed = insert_knowledge(
        &app.pool,
        project,
        owner,
        "proposed",
        "Proposed unapproved rule",
        "Proposed body: should never reach converted task",
    )
    .await;
    let (capture, _) =
        insert_visual_capture_round(&app.pool, project, owner, "Capture note: button overlaps")
            .await;
    let links_path = format!("{base}/links");
    for (kind, target) in [
        ("knowledge_document", active),
        ("knowledge_document", proposed),
        ("capture", capture),
    ] {
        let response = send_json(
            &app,
            Method::POST,
            &links_path,
            headers_with(&reviewer_session, &[]),
            Some(&json!({"kind": kind, "target_id": target})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }

    // Viewer cannot submit review.
    let viewer_submit = send_json(
        &app,
        Method::POST,
        &format!("{base}/review/submit"),
        headers_with(&viewer_session, &[]),
        Some(&json!({"expected_revision": 1})),
    )
    .await;
    viewer_submit.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Approval outside in_review is rejected (draft state).
    let approve_not_in_review = send_json(
        &app,
        Method::POST,
        &format!("{base}/review/approve"),
        headers_with(&reviewer_session, &[]),
        Some(&json!({"expected_revision": 1})),
    )
    .await;
    approve_not_in_review.assert_error(StatusCode::CONFLICT, "conflict");

    // Submit draft -> in_review (revision 2); links carry forward.
    let submitted = send_json(
        &app,
        Method::POST,
        &format!("{base}/review/submit"),
        headers_with(&member_session, &[("if-match", "W/\"1\"")]),
        Some(&json!({"note": "Ready for review"})),
    )
    .await;
    assert_eq!(submitted.status, StatusCode::OK, "{}", submitted.text);
    assert_eq!(submitted.body["status"], "in_review");
    assert_eq!(submitted.body["revision"], 2);
    let links_after_submit = send(
        &app,
        Method::GET,
        &links_path,
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        links_after_submit.body["items"].as_array().unwrap().len(),
        3
    );

    // In-review edits/links blocked; stale revision 409; approval outside review 409.
    let edit_in_review = send_json(
        &app,
        Method::PATCH,
        &base,
        headers_with(&member_session, &[]),
        Some(&json!({"title": "Changed"})),
    )
    .await;
    edit_in_review.assert_error(StatusCode::CONFLICT, "conflict");
    let link_in_review = send_json(
        &app,
        Method::POST,
        &links_path,
        headers_with(&reviewer_session, &[]),
        Some(&json!({"kind": "capture", "target_id": capture})),
    )
    .await;
    link_in_review.assert_error(StatusCode::CONFLICT, "conflict");
    let stale_submit = send_json(
        &app,
        Method::POST,
        &format!("{base}/review/submit"),
        headers_with(&member_session, &[]),
        Some(&json!({"expected_revision": 1})),
    )
    .await;
    stale_submit.assert_error(StatusCode::CONFLICT, "revision_conflict");
    // Request changes requires feedback.
    let no_feedback = send_json(
        &app,
        Method::POST,
        &format!("{base}/review/request-changes"),
        headers_with(&reviewer_session, &[]),
        Some(&json!({"expected_revision": 2})),
    )
    .await;
    no_feedback.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let changes = send_json(
        &app,
        Method::POST,
        &format!("{base}/review/request-changes"),
        headers_with(&reviewer_session, &[]),
        Some(&json!({"expected_revision": 2, "feedback": "Clarify acceptance criteria"})),
    )
    .await;
    assert_eq!(changes.status, StatusCode::OK, "{}", changes.text);
    assert_eq!(changes.body["status"], "changes_requested");
    assert_eq!(changes.body["revision"], 3);

    // Re-submit then approve.
    let resubmit = send_json(
        &app,
        Method::POST,
        &format!("{base}/review/submit"),
        headers_with(&member_session, &[]),
        Some(&json!({"expected_revision": 3})),
    )
    .await;
    assert_eq!(resubmit.status, StatusCode::OK, "{}", resubmit.text);
    assert_eq!(resubmit.body["revision"], 4);
    let approved = send_json(
        &app,
        Method::POST,
        &format!("{base}/review/approve"),
        headers_with(&reviewer_session, &[]),
        Some(&json!({"expected_revision": 4, "feedback": "Looks good"})),
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(approved.body["status"], "approved");
    assert_eq!(approved.body["revision"], 5);
    assert_eq!(approved.body["approved_revision"], 5);

    // Approving the brief never activates Proposed knowledge.
    let status_after: String =
        sqlx::query_scalar("SELECT status FROM knowledge_documents WHERE id = $1")
            .bind(proposed)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(status_after, "proposed");
    let active_unchanged: String =
        sqlx::query_scalar("SELECT status FROM knowledge_documents WHERE id = $1")
            .bind(active)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(active_unchanged, "active");

    // Conversion commit on approved brief carries only Active knowledge + capture citations,
    // never Proposed content, inside explicit untrusted delimiters.
    let commit_path = format!("{base}/convert/commit");
    let drafts = json!([{
        "node_id": "a",
        "title": "Implement checkout",
        "description": "Body",
        "kind": "implementation",
        "priority": 0,
        "acceptance_criteria": ["passes"],
        "dependency_node_ids": [],
        "is_goal": false
    }]);
    let commit = send_json(
        &app,
        Method::POST,
        &commit_path,
        headers_with(&member_session, &[]),
        Some(&json!({"drafts": drafts, "expected_revision": 5})),
    )
    .await;
    assert_eq!(commit.status, StatusCode::OK, "{}", commit.text);
    let description = commit.body["tasks"][0]["description"].as_str().unwrap();
    assert!(description.contains("<<<ATRIUM_BRIEF_REFERENCES_V1>>>"));
    assert!(description.contains("Active totals rule"));
    assert!(description.contains("Capture note: button overlaps"));
    assert!(!description.contains("Proposed unapproved rule"));
    assert!(!description.contains("should never reach converted task"));
    assert!(description.contains("[active]"));

    // Approved snapshot is immutable: editing opens a new draft revision and invalidates approval.
    let new_draft = send_json(
        &app,
        Method::PATCH,
        &base,
        headers_with(&member_session, &[("if-match", "W/\"5\"")]),
        Some(&json!({"title": "Approved brief v2"})),
    )
    .await;
    assert_eq!(new_draft.status, StatusCode::OK, "{}", new_draft.text);
    assert_eq!(new_draft.body["status"], "draft");
    assert_eq!(new_draft.body["revision"], 6);
    assert!(new_draft.body.get("approved_revision").is_none());
    let snapshot: String = sqlx::query_scalar(
        "SELECT status FROM brief_revisions WHERE brief_id = $1 AND revision = 5",
    )
    .bind(Uuid::parse_str(&brief_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        snapshot, "approved",
        "approved revision snapshot stays immutable"
    );

    // Review history persisted with typed feedback.
    let history = send(
        &app,
        Method::GET,
        &format!("{base}/reviews"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.text);
    let actions: Vec<String> = history.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["action"].as_str().unwrap().to_owned())
        .collect();
    for expected in [
        "submitted",
        "changes_requested",
        "submitted",
        "approved",
        "new_revision",
    ] {
        assert!(
            actions.iter().any(|a| a == expected),
            "missing review action {expected}: {actions:?}"
        );
    }
    let feedback_entry = history.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["action"] == "changes_requested")
        .unwrap();
    assert_eq!(feedback_entry["feedback"], "Clarify acceptance criteria");

    // Audit/events persisted for review/links.
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action IN \
         ('brief.approved', 'brief.changes_requested', 'brief.submitted', 'brief.converted')",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(audits >= 5);
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type IN \
         ('brief.submitted', 'brief.approved', 'brief.changes_requested', 'brief.converted')",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(events >= 5);
}
