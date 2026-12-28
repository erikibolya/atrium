//! P4-01 HTTP auth matrix, PAT scopes/read-only/allowlist, CSRF, archived project, error
//! envelopes, download headers, worker-leased uploads and upload rejection rate limiting.

#![allow(clippy::too_many_lines)]

mod p4_01_support;
mod support;

use atrium_contracts::time::Timestamp;
use atrium_server::artifacts::content_sha256;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use serde_json::json;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use p4_01_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, create_pat, file_part, login,
    png_bytes, seed_account, seed_project, seed_run_and_lease, seed_worker, send, send_json,
    text_part, upload_project_artifact, upload_run_artifact, upload_worker_artifact,
};
use support::db::migrated_test_db_or_skip;

fn rfc3339(value: OffsetDateTime) -> String {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000).unwrap();
    Timestamp::from_unix_millis(millis).unwrap().to_string()
}

#[tokio::test]
async fn artifact_cannot_restore_an_unreadable_file_or_resurrect_an_expired_one() {
    let Some(db) = migrated_test_db_or_skip("artifact_live_restore").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "restore", owner).await;
    let headers = login(&app, "owner@example.test").await.mutation_headers();
    let bytes = png_bytes();
    let saved = upload_project_artifact(
        &app,
        &project.to_string(),
        &headers,
        &[file_part("file", Some("layout.png"), None, &bytes)],
    )
    .await;
    let id = Uuid::parse_str(saved.body["id"].as_str().unwrap()).unwrap();
    let route = format!("/api/v1/artifacts/{id}");
    let delete = send_json(&app, Method::DELETE, &route, headers.clone(), None).await;
    assert_eq!(delete.status, StatusCode::OK);
    let restore = async || {
        send_json(
            &app,
            Method::POST,
            &format!("{route}/restore"),
            headers.clone(),
            None,
        )
        .await
    };
    let file = app
        .artifact_root
        .join(atrium_server::artifacts::storage_key_for(
            &atrium_server::artifacts::sha256_hex(&bytes),
        ));
    std::fs::write(&file, vec![8; bytes.len()]).unwrap();
    restore()
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    std::fs::write(file, &bytes).unwrap();
    sqlx::query("UPDATE artifacts SET retention_until=now() WHERE id=$1")
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    restore()
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    let after:(bool,i64,i64)=sqlx::query_as(
        "SELECT deleted_at IS NOT NULL,revision,(SELECT count(*) FROM events WHERE type='artifact.restored') FROM artifacts WHERE id=$1"
    ).bind(id).fetch_one(&app.pool).await.unwrap();
    assert_eq!(after, (true, 2, 0));
    let extend = send_json(
        &app,
        Method::PUT,
        &format!("{route}/retention"),
        headers.clone(),
        Some(&json!({"retention_until":null})),
    )
    .await;
    assert_eq!(extend.status, StatusCode::OK);
    assert_eq!(restore().await.status, StatusCode::OK);
    assert_eq!(restore().await.body["revision"], 4);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn artifact_stale_delete() {
    stale_artifact(Method::DELETE, "").await;
}
#[tokio::test]
async fn artifact_stale_restore() {
    stale_artifact(Method::POST, "/restore").await;
}
#[tokio::test]
async fn artifact_stale_retention() {
    stale_artifact(Method::PUT, "/retention").await;
}

async fn stale_artifact(method: Method, suffix: &str) {
    let Some(db) = migrated_test_db_or_skip("artifact_stale").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "stale", owner).await;
    let mut headers = login(&app, "owner@example.test").await.mutation_headers();
    let saved = upload_project_artifact(
        &app,
        &project.to_string(),
        &headers,
        &[file_part("file", Some("layout.png"), None, &png_bytes())],
    )
    .await;
    let id = Uuid::parse_str(saved.body["id"].as_str().unwrap()).unwrap();
    let route = format!("/api/v1/artifacts/{id}");
    let until = json!({"retention_until":rfc3339(OffsetDateTime::now_utc()+Duration::hours(2))});
    let changed = if suffix == "/restore" {
        send_json(&app, Method::DELETE, &route, headers.clone(), None).await
    } else {
        send_json(
            &app,
            Method::PUT,
            &format!("{route}/retention"),
            headers.clone(),
            Some(&until),
        )
        .await
    };
    assert_eq!(changed.body["revision"], 2);
    let snapshot = async || {
        sqlx::query_scalar::<_,serde_json::Value>(
        "SELECT jsonb_build_array(to_jsonb(a),(SELECT count(*) FROM events WHERE project_id=$2),
            (SELECT count(*) FROM audit_events WHERE project_id=$2)) FROM artifacts a WHERE id=$1"
    ).bind(id).bind(project).fetch_one(&app.pool).await.unwrap()
    };
    let before = snapshot().await;
    let body = (method == Method::PUT).then(|| json!({"retention_until":null}));
    headers.insert(header::IF_MATCH, HeaderValue::from_static("W/\"1\""));
    let attempt = send_json(
        &app,
        method.clone(),
        &format!("{route}{suffix}"),
        headers.clone(),
        body.as_ref(),
    )
    .await;
    attempt.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(snapshot().await, before);
    headers.insert(header::IF_MATCH, HeaderValue::from_static("W/\"2\""));
    let ok = support::db::with_one_connection(
        &app.pool,
        send_json(
            &app,
            method,
            &format!("{route}{suffix}"),
            headers,
            body.as_ref(),
        ),
    )
    .await;
    assert_eq!(ok.body["revision"], 3, "{}", ok.text);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn newly_expired_upload_cannot_publish_a_dead_attachment() {
    let Some(db) = migrated_test_db_or_skip("upload_expired").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "expired", owner).await;
    let headers = login(&app, "owner@example.test").await.mutation_headers();
    let response = upload_project_artifact(
        &app,
        &project.to_string(),
        &headers,
        &[
            text_part(
                "retention_until",
                &rfc3339(OffsetDateTime::now_utc() - Duration::seconds(1)),
            ),
            file_part("file", Some("layout.png"), None, &png_bytes()),
        ],
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    let row_count: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(row_count, 0);
    assert_eq!(app.state.artifact_store().scan_stored_blobs().unwrap(), []);
    assert_eq!(app.state.artifact_store().count_temp_files().unwrap(), 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn artifact_late_project_upload_revocation_cannot_publish() {
    delayed_artifact_upload(false).await;
}

#[tokio::test]
async fn artifact_late_run_upload_revocation_cannot_publish() {
    delayed_artifact_upload(true).await;
}

async fn delayed_artifact_upload(run_upload: bool) {
    let Some(db) = migrated_test_db_or_skip("artifact_authorization").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "author@example.test", "member").await;
    let project = seed_project(&app.pool, "artifacts", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let worker = seed_worker(&app.pool, "artifact-worker").await;
    let run = seed_run_and_lease(&app, project, worker).await;
    let headers = login(&app, "author@example.test").await.mutation_headers();
    let parts = [file_part("file", Some("private.png"), None, &png_bytes())];
    let upload = async || {
        if run_upload {
            upload_run_artifact(&app, &run.run_id.to_string(), &headers, &parts).await
        } else {
            upload_project_artifact(&app, &project.to_string(), &headers, &parts).await
        }
    };
    let response = support::db::during_write(&app.pool, "audit_events", upload(), async {
        sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
            .bind(member)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    })
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    let stored:(i64,i64,i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM artifacts),(SELECT count(*) FROM events WHERE type='artifact.created'),
          (SELECT count(*) FROM audit_events WHERE action='artifact.created')"
    ).fetch_one(&app.pool).await.unwrap();
    assert_eq!(stored, (0, 0, 0));
    let store = app.state.artifact_store();
    assert_eq!(store.count_temp_files().unwrap(), 0);
    assert_eq!(store.scan_stored_blobs().unwrap(), []);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn artifact_late_delete_loses_permission_during_audit() {
    delayed_metadata(Method::DELETE, "").await;
}

#[tokio::test]
async fn artifact_late_restore_loses_permission_during_audit() {
    delayed_metadata(Method::POST, "/restore").await;
}

#[tokio::test]
async fn artifact_late_retention_loses_permission_during_audit() {
    delayed_metadata(Method::PUT, "/retention").await;
}

async fn delayed_metadata(method: Method, suffix: &str) {
    let Some(db) = migrated_test_db_or_skip("artifact_metadata_permission").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "author@example.test", "member").await;
    let project = seed_project(&app.pool, "artifacts", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let headers = login(&app, "author@example.test").await.mutation_headers();
    let stored = upload_project_artifact(
        &app,
        &project.to_string(),
        &headers,
        &[file_part("file", Some("layout.png"), None, &png_bytes())],
    )
    .await;
    assert_eq!(stored.status, StatusCode::CREATED);
    let id = Uuid::parse_str(stored.body["id"].as_str().unwrap()).unwrap();
    let root = format!("/api/v1/artifacts/{id}");
    if suffix == "/restore" {
        let deleted = send_json(&app, Method::DELETE, &root, headers.clone(), None).await;
        assert_eq!(deleted.status, StatusCode::OK);
    }
    let snapshot = async || {
        sqlx::query_scalar::<_, serde_json::Value>(
            "SELECT jsonb_build_array(a.revision,a.deleted_at,a.retention_until,
           (SELECT count(*) FROM events WHERE project_id=$2),
           (SELECT count(*) FROM audit_events WHERE project_id=$2)) FROM artifacts a WHERE id=$1",
        )
        .bind(id)
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap()
    };
    let before = snapshot().await;
    let body = (method == Method::PUT)
        .then(|| json!({"retention_until":rfc3339(OffsetDateTime::now_utc()+Duration::hours(2))}));
    let response = support::db::during_write(&app.pool, "audit_events",
        send_json(&app, method, &format!("{root}{suffix}"), headers, body.as_ref()), async {
            sqlx::query("UPDATE project_memberships SET role='viewer' WHERE project_id=$1 AND account_id=$2 RETURNING role")
                .bind(project).bind(member).fetch_one(&app.pool).await.unwrap();
        }).await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(snapshot().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn artifact_http_auth_matrix_pat_agent_archived_csrf_headers_and_errors() {
    let Some(db) = migrated_test_db_or_skip(
        "artifact_http_auth_matrix_pat_agent_archived_csrf_headers_and_errors",
    )
    .await
    else {
        return;
    };
    let app = TestApp::with_config(&db, |config| {
        config.max_bytes = 4096;
        config.project_max_bytes = Some(1024 * 1024);
    });
    let owner = seed_account(&app.pool, "http-owner@example.test", "owner").await;
    let manager = seed_account(&app.pool, "http-manager@example.test", "member").await;
    let member = seed_account(&app.pool, "http-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "http-viewer@example.test", "member").await;
    let tester = seed_account(&app.pool, "http-tester@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "http-outsider@example.test", "member").await;
    let project = seed_project(&app.pool, "http-project", owner).await;
    let other_project = seed_project(&app.pool, "http-other", owner).await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    add_membership(&app.pool, project, tester, "tester", owner).await;
    let owner_session = login(&app, "http-owner@example.test").await;
    let manager_session = login(&app, "http-manager@example.test").await;
    let member_session = login(&app, "http-member@example.test").await;
    let viewer_session = login(&app, "http-viewer@example.test").await;
    let tester_session = login(&app, "http-tester@example.test").await;
    let outsider_session = login(&app, "http-outsider@example.test").await;
    let worker = seed_worker(&app.pool, "http-worker").await;
    let run = seed_run_and_lease(&app, project, worker).await;
    let png = png_bytes();
    let project_url = format!("/api/v1/projects/{project}/artifacts");

    // Member upload succeeds; replay with role/PAT/CSRF matrix.
    let uploaded = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[
            text_part("kind", "screenshot"),
            file_part("file", Some("matrix.png"), None, &png),
        ],
    )
    .await;
    assert_eq!(uploaded.status, StatusCode::CREATED, "{}", uploaded.text);
    let artifact_id = uploaded.body["id"].as_str().unwrap().to_owned();
    let artifact_uuid = Uuid::parse_str(&artifact_id).unwrap();
    let (storage_key,): (String,) =
        sqlx::query_as("SELECT storage_key FROM artifacts WHERE id = $1")
            .bind(artifact_uuid)
            .fetch_one(&app.pool)
            .await
            .unwrap();

    // Manager and global owner may upload.
    for session in [&manager_session, &owner_session] {
        let response = upload_project_artifact(
            &app,
            &project.to_string(),
            &session.mutation_headers(),
            &[file_part("file", Some("role.txt"), None, b"role upload")],
        )
        .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.text);
    }
    // Viewer/tester lack ArtifactWrite; outsider 404; no auth 401; missing CSRF 403.
    for session in [&viewer_session, &tester_session] {
        let denied = upload_project_artifact(
            &app,
            &project.to_string(),
            &session.mutation_headers(),
            &[file_part("file", Some("x.txt"), None, b"hello")],
        )
        .await;
        denied.assert_error(StatusCode::FORBIDDEN, "forbidden");
    }
    let outsider_upload = upload_project_artifact(
        &app,
        &project.to_string(),
        &outsider_session.mutation_headers(),
        &[file_part("file", Some("x.txt"), None, b"hello")],
    )
    .await;
    outsider_upload.assert_error(StatusCode::NOT_FOUND, "not_found");
    let no_auth = upload_project_artifact(
        &app,
        &project.to_string(),
        &HeaderMap::new(),
        &[file_part("file", Some("x.txt"), None, b"hello")],
    )
    .await;
    no_auth.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    let no_csrf = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.read_headers(),
        &[file_part("file", Some("x.txt"), None, b"hello")],
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    // Run artifact route keeps P2 compatibility and the same auth policy.
    let run_upload_viewer = upload_run_artifact(
        &app,
        &run.run_id.to_string(),
        &viewer_session.mutation_headers(),
        &[file_part("file", Some("run.txt"), None, b"run upload")],
    )
    .await;
    run_upload_viewer.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let run_upload_member = upload_run_artifact(
        &app,
        &run.run_id.to_string(),
        &member_session.mutation_headers(),
        &[file_part("file", Some("run.txt"), None, b"run upload")],
    )
    .await;
    assert_eq!(
        run_upload_member.status,
        StatusCode::OK,
        "{}",
        run_upload_member.text
    );

    // Read access: members/viewers/testers can download; outsiders get 404; no auth 401.
    for session in [
        &owner_session,
        &manager_session,
        &member_session,
        &viewer_session,
        &tester_session,
    ] {
        let download = send(
            &app,
            Method::GET,
            &format!("/api/v1/artifacts/{artifact_id}"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(download.status, StatusCode::OK, "{}", download.text);
        assert_eq!(download.bytes, png);
        assert_eq!(download.header("content-type"), Some("image/png"));
        let disposition = download.header("content-disposition").unwrap();
        assert!(disposition.starts_with("attachment;"));
        assert!(disposition.contains("filename*=UTF-8''matrix.png"));
        assert_eq!(download.header("x-content-type-options"), Some("nosniff"));
        assert_eq!(
            download.header("cross-origin-resource-policy"),
            Some("same-origin")
        );
        assert!(
            download
                .header("content-security-policy")
                .unwrap()
                .contains("default-src 'none'")
        );
        assert!(
            download
                .header("etag")
                .unwrap()
                .contains(&content_sha256(&png))
        );
        let metadata = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/artifacts/{artifact_id}/metadata"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(metadata.status, StatusCode::OK, "{}", metadata.text);
        let list = send_json(
            &app,
            Method::GET,
            &project_url,
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    }
    for uri in [
        format!("/api/v1/artifacts/{artifact_id}"),
        format!("/api/v1/artifacts/{artifact_id}/metadata"),
        project_url.clone(),
    ] {
        let outsider = send_json(
            &app,
            Method::GET,
            &uri,
            outsider_session.read_headers(),
            None,
        )
        .await;
        outsider.assert_error(StatusCode::NOT_FOUND, "not_found");
        let unauthenticated = send_json(&app, Method::GET, &uri, HeaderMap::new(), None).await;
        unauthenticated.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    }

    // PAT scope, read-only and allowlist matrix.
    let pat_read = create_pat(
        &app.pool,
        member,
        &[project],
        &["artifact:read"],
        false,
        "http-read-pat",
    )
    .await;
    let pat_read_headers = bearer_headers(&pat_read);
    let pat_download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        pat_read_headers.clone(),
        None,
    )
    .await;
    assert_eq!(pat_download.status, StatusCode::OK);
    assert_eq!(pat_download.bytes, png);
    let pat_read_upload = upload_project_artifact(
        &app,
        &project.to_string(),
        &pat_read_headers,
        &[file_part("file", Some("pat.txt"), None, b"no write scope")],
    )
    .await;
    pat_read_upload.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_read_delete = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/artifacts/{artifact_id}"),
        pat_read_headers.clone(),
        None,
    )
    .await;
    pat_read_delete.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let pat_write = create_pat(
        &app.pool,
        member,
        &[project],
        &["artifact:write"],
        false,
        "http-write-pat",
    )
    .await;
    let pat_write_headers = bearer_headers(&pat_write);
    let pat_write_upload = upload_project_artifact(
        &app,
        &project.to_string(),
        &pat_write_headers,
        &[file_part("file", Some("write.txt"), None, b"write scope")],
    )
    .await;
    assert_eq!(
        pat_write_upload.status,
        StatusCode::CREATED,
        "{}",
        pat_write_upload.text
    );
    let pat_write_download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        pat_write_headers.clone(),
        None,
    )
    .await;
    pat_write_download.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let pat_ro = create_pat(
        &app.pool,
        member,
        &[project],
        &["artifact:read", "artifact:write"],
        true,
        "http-ro-pat",
    )
    .await;
    let pat_ro_headers = bearer_headers(&pat_ro);
    let pat_ro_download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        pat_ro_headers.clone(),
        None,
    )
    .await;
    assert_eq!(pat_ro_download.status, StatusCode::OK);
    let pat_ro_upload = upload_project_artifact(
        &app,
        &project.to_string(),
        &pat_ro_headers,
        &[file_part("file", Some("ro.txt"), None, b"read only")],
    )
    .await;
    pat_ro_upload.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_ro_delete = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/artifacts/{artifact_id}"),
        pat_ro_headers.clone(),
        None,
    )
    .await;
    pat_ro_delete.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let pat_other_project = create_pat(
        &app.pool,
        owner,
        &[other_project],
        &["artifact:read", "artifact:write"],
        false,
        "http-other-pat",
    )
    .await;
    let other_headers = bearer_headers(&pat_other_project);
    let allowlist_download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        other_headers.clone(),
        None,
    )
    .await;
    allowlist_download.assert_error(StatusCode::NOT_FOUND, "not_found");
    let allowlist_metadata = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}/metadata"),
        other_headers.clone(),
        None,
    )
    .await;
    allowlist_metadata.assert_error(StatusCode::NOT_FOUND, "not_found");
    let allowlist_list =
        send_json(&app, Method::GET, &project_url, other_headers.clone(), None).await;
    allowlist_list.assert_error(StatusCode::NOT_FOUND, "not_found");
    let allowlist_upload = upload_project_artifact(
        &app,
        &project.to_string(),
        &other_headers,
        &[file_part("file", Some("other.txt"), None, b"other")],
    )
    .await;
    allowlist_upload.assert_error(StatusCode::NOT_FOUND, "not_found");

    let pat_wrong_scope = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:read"],
        false,
        "http-task-read-pat",
    )
    .await;
    let wrong_headers = bearer_headers(&pat_wrong_scope);
    let wrong_download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        wrong_headers.clone(),
        None,
    )
    .await;
    wrong_download.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let wrong_metadata = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}/metadata"),
        wrong_headers.clone(),
        None,
    )
    .await;
    wrong_metadata.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let wrong_list = send_json(&app, Method::GET, &project_url, wrong_headers, None).await;
    wrong_list.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Agent tokens are rejected on every non-worker artifact route.
    let agent_token = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &["worker:execute"],
        Some(worker),
    )
    .await;
    let agent_headers = bearer_headers(&agent_token);
    let agent_upload = upload_project_artifact(
        &app,
        &project.to_string(),
        &agent_headers,
        &[file_part("file", Some("agent.txt"), None, b"agent")],
    )
    .await;
    agent_upload.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    for (method, uri) in [
        (Method::GET, format!("/api/v1/artifacts/{artifact_id}")),
        (
            Method::GET,
            format!("/api/v1/artifacts/{artifact_id}/metadata"),
        ),
        (Method::GET, project_url.clone()),
        (Method::DELETE, format!("/api/v1/artifacts/{artifact_id}")),
    ] {
        let response = send_json(&app, method, &uri, agent_headers.clone(), None).await;
        response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }
    let denied_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'agent_token.route_denied' AND outcome = 'denied'",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(denied_audits >= 4);

    // CSRF required on all cookie mutations (delete/restore/retention/run upload).
    let no_csrf_delete = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/artifacts/{artifact_id}"),
        member_session.read_headers(),
        None,
    )
    .await;
    no_csrf_delete.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let no_csrf_restore = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/artifacts/{artifact_id}/restore"),
        member_session.read_headers(),
        None,
    )
    .await;
    no_csrf_restore.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let no_csrf_retention = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/artifacts/{artifact_id}/retention"),
        member_session.read_headers(),
        Some(&json!({"retention_until": null})),
    )
    .await;
    no_csrf_retention.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Viewer cannot mutate; outsider sees 404; validation errors are typed envelopes.
    let viewer_delete = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/artifacts/{artifact_id}"),
        viewer_session.mutation_headers(),
        None,
    )
    .await;
    viewer_delete.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let outsider_delete = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/artifacts/{artifact_id}"),
        outsider_session.mutation_headers(),
        None,
    )
    .await;
    outsider_delete.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_restore = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/artifacts/{artifact_id}/restore"),
        outsider_session.mutation_headers(),
        None,
    )
    .await;
    outsider_restore.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_retention = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/artifacts/{artifact_id}/retention"),
        outsider_session.mutation_headers(),
        Some(&json!({"retention_until": null})),
    )
    .await;
    outsider_retention.assert_error(StatusCode::NOT_FOUND, "not_found");
    for (body, expected_status, expected_code) in [
        (
            json!({}),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
        (
            json!({"retention_until": "not-a-timestamp"}),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
        (
            json!({"retention_until": 123}),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
        (
            json!({"retention_until": null, "extra": true}),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        ),
    ] {
        let response = send_json(
            &app,
            Method::PUT,
            &format!("/api/v1/artifacts/{artifact_id}/retention"),
            member_session.mutation_headers(),
            Some(&body),
        )
        .await;
        response.assert_error(expected_status, expected_code);
    }
    let mut wrong_ct_headers = member_session.mutation_headers();
    wrong_ct_headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain"));
    let wrong_ct = send(
        &app,
        Method::PUT,
        &format!("/api/v1/artifacts/{artifact_id}/retention"),
        wrong_ct_headers,
        Some(b"{}".to_vec()),
    )
    .await;
    wrong_ct.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");
    let mut bad_json_headers = member_session.mutation_headers();
    bad_json_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    let bad_json = send(
        &app,
        Method::PUT,
        &format!("/api/v1/artifacts/{artifact_id}/retention"),
        bad_json_headers,
        Some(b"{bad".to_vec()),
    )
    .await;
    bad_json.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Request-id correlation and generic 404 envelope for malformed ids.
    let fixed_request_id = Uuid::now_v7();
    let mut request_id_headers = member_session.read_headers();
    request_id_headers.insert(
        "x-request-id",
        HeaderValue::from_str(&fixed_request_id.to_string()).unwrap(),
    );
    let bad_id = send_json(
        &app,
        Method::GET,
        "/api/v1/artifacts/not-a-uuid",
        request_id_headers,
        None,
    )
    .await;
    bad_id.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(bad_id.request_id(), fixed_request_id);
    assert_eq!(
        bad_id.body["error"]["request_id"],
        fixed_request_id.to_string()
    );

    // HTML/SVG active content is served as an attachment with safe headers, never inline.
    let html = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[file_part(
            "file",
            Some("preview.html"),
            Some("text/html"),
            b"<!doctype html><html><body>hello</body></html>",
        )],
    )
    .await;
    assert_eq!(html.status, StatusCode::CREATED, "{}", html.text);
    let html_id = html.body["id"].as_str().unwrap();
    let html_download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{html_id}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(html_download.status, StatusCode::OK);
    assert_eq!(html_download.header("content-type"), Some("text/html"));
    assert!(
        html_download
            .header("content-disposition")
            .unwrap()
            .starts_with("attachment;")
    );
    assert_eq!(
        html_download.header("x-content-type-options"),
        Some("nosniff")
    );
    assert_eq!(
        html_download.header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    assert!(
        html_download
            .header("content-security-policy")
            .unwrap()
            .contains("default-src 'none'")
    );

    // No responses leak credentials, storage keys or host paths.
    for response in [
        &uploaded,
        &pat_download,
        &html_download,
        &no_csrf_delete,
        &agent_upload,
    ] {
        assert!(!response.text.contains(&pat_read));
        assert!(!response.text.contains(&agent_token));
        assert!(!response.text.contains(&storage_key));
        assert!(
            !response
                .text
                .contains(&app.artifact_root.to_string_lossy().to_string())
        );
        assert!(!response.text.contains("http-member@example.test"));
    }

    // Archived projects reject mutations with 409 conflict but allow reads.
    let to_soft_delete = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[file_part("file", Some("soft.txt"), None, b"soft delete me")],
    )
    .await;
    assert_eq!(
        to_soft_delete.status,
        StatusCode::CREATED,
        "{}",
        to_soft_delete.text
    );
    let soft_id = to_soft_delete.body["id"].as_str().unwrap().to_owned();
    let soft_deleted = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/artifacts/{soft_id}"),
        member_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(soft_deleted.status, StatusCode::OK, "{}", soft_deleted.text);
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let archived_upload = upload_project_artifact(
        &app,
        &project.to_string(),
        &member_session.mutation_headers(),
        &[file_part("file", Some("arch.txt"), None, b"archived")],
    )
    .await;
    archived_upload.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        archived_upload.body["error"]["message"],
        "Project is archived and read-only."
    );
    let archived_run_upload = upload_run_artifact(
        &app,
        &run.run_id.to_string(),
        &member_session.mutation_headers(),
        &[file_part("file", Some("arch-run.txt"), None, b"archived")],
    )
    .await;
    archived_run_upload.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_delete = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/artifacts/{artifact_id}"),
        member_session.mutation_headers(),
        None,
    )
    .await;
    archived_delete.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_restore = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/artifacts/{soft_id}/restore"),
        member_session.mutation_headers(),
        None,
    )
    .await;
    archived_restore.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_retention = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/artifacts/{artifact_id}/retention"),
        member_session.mutation_headers(),
        Some(&json!({"retention_until": rfc3339(OffsetDateTime::now_utc() + Duration::hours(1))})),
    )
    .await;
    archived_retention.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(archived_download.status, StatusCode::OK);
    let archived_list = send_json(
        &app,
        Method::GET,
        &project_url,
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        archived_list.status,
        StatusCode::OK,
        "{}",
        archived_list.text
    );
    let archived_metadata = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}/metadata"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(archived_metadata.status, StatusCode::OK);

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_artifact_busy_grant_rolls_back_before_inviting_a_retry() {
    let Some(db) = migrated_test_db_or_skip("artifact_worker_busy").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let pool = &app.pool;
    let owner = seed_account(pool, "upload@example.test", "owner").await;
    let project = seed_project(pool, "worker-upload", owner).await;
    let worker = seed_worker(pool, "busy-upload").await;
    let run = seed_run_and_lease(&app, project, worker).await;
    let token =
        create_agent_token(pool, owner, &[project], &["worker:execute"], Some(worker)).await;
    let headers = bearer_headers(&token);
    let png = png_bytes();
    let parts = [
        text_part("command_id", &run.command_id.to_string()),
        text_part("lease_id", &run.lease_id.to_string()),
        text_part("lease_token", &run.lease_token),
        file_part("file", Some("render.png"), None, &png),
    ];
    let upload = || upload_worker_artifact(&app, &headers, &parts);
    let counts = async || {
        let rows: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM artifacts WHERE worker_command_id=$1),
                    (SELECT count(*) FROM events WHERE type='artifact.created' AND run_id=$2),
                    (SELECT count(*) FROM audit_events WHERE action='artifact.created')",
        )
        .bind(run.command_id)
        .bind(run.run_id)
        .fetch_one(pool)
        .await
        .unwrap();
        (
            rows,
            app.state
                .artifact_store()
                .scan_stored_blobs()
                .unwrap()
                .len(),
        )
    };
    let mut lock = pool.begin().await.unwrap();
    sqlx::query("SELECT project_id FROM agent_token_projects WHERE project_id=$1 FOR UPDATE")
        .bind(project)
        .fetch_one(lock.as_mut())
        .await
        .unwrap();
    let busy = tokio::time::timeout(std::time::Duration::from_secs(5), upload())
        .await
        .expect("a temporary grant conflict must not block worker delivery");
    busy.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(counts().await, ((0, 0, 0), 0));
    assert_eq!(busy.body["error"]["retryable"], true);
    assert!(
        busy.body["error"]["details"]["retry_after_ms"]
            .as_u64()
            .is_some_and(|ms| (1..=1000).contains(&ms))
    );
    assert!(!busy.text.contains(&token) && !busy.text.contains(&run.lease_token));
    lock.commit().await.unwrap();
    let created = upload().await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    assert_eq!(created.body["sha256"], content_sha256(&png));
    assert_eq!(counts().await, ((1, 1, 1), 1));
    drop(app);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn artifact_worker_upload_is_lease_bound_scope_safe_and_redacted() {
    let Some(db) =
        migrated_test_db_or_skip("artifact_worker_upload_is_lease_bound_scope_safe_and_redacted")
            .await
    else {
        return;
    };
    let app = TestApp::with_config(&db, |config| {
        config.max_bytes = 4096;
    });
    let owner = seed_account(&app.pool, "worker-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "worker-project", owner).await;
    let other_project = seed_project(&app.pool, "worker-other", owner).await;
    let worker = seed_worker(&app.pool, "worker-upload").await;
    let worker2 = seed_worker(&app.pool, "worker-upload-2").await;
    let worker3 = seed_worker(&app.pool, "worker-upload-3").await;
    let run = seed_run_and_lease(&app, project, worker).await;
    let lease_token = run.lease_token.clone();
    let agent_token = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &["worker:execute"],
        Some(worker),
    )
    .await;
    let agent_headers = bearer_headers(&agent_token);
    let png = png_bytes();
    let worker_parts = |run: &p4_01_support::SeedRun, extra_kind: Option<&str>| {
        let mut parts = vec![
            text_part("command_id", &run.command_id.to_string()),
            text_part("lease_id", &run.lease_id.to_string()),
            text_part("lease_token", &run.lease_token),
        ];
        if let Some(kind) = extra_kind {
            parts.push(text_part("kind", kind));
        }
        parts.push(file_part("file", Some("render.png"), None, &png));
        parts
    };
    let uploaded = upload_worker_artifact(
        &app,
        &agent_headers,
        &worker_parts(&run, Some("screenshot")),
    )
    .await;
    assert_eq!(uploaded.status, StatusCode::CREATED, "{}", uploaded.text);
    assert_eq!(uploaded.body["source"], "worker");
    assert_eq!(uploaded.body["worker_id"], worker.to_string());
    assert_eq!(
        uploaded.body["worker_command_id"],
        run.command_id.to_string()
    );
    assert_eq!(uploaded.body["task_id"], run.task_id.to_string());
    assert_eq!(uploaded.body["run_id"], run.run_id.to_string());
    assert_eq!(uploaded.body["mime"], "image/png");
    assert_eq!(uploaded.body["kind"], "screenshot");
    assert_eq!(uploaded.body["sha256"], content_sha256(&png));
    assert!(uploaded.body.get("uploaded_by").is_none());
    assert!(!uploaded.text.contains(&lease_token));
    assert!(!uploaded.text.contains(&agent_token));
    let artifact_id = uploaded.body["id"].as_str().unwrap();
    let artifact_uuid = Uuid::parse_str(artifact_id).unwrap();
    let worker_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'artifact.created' AND resource_id = $1 \
         AND actor_type = 'worker' AND worker_id = $2 AND run_id = $3",
    )
    .bind(artifact_id)
    .bind(worker)
    .bind(run.run_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(worker_events, 1);
    let (actor_type, action): (String, String) = sqlx::query_as(
        "SELECT actor_type, action FROM audit_events WHERE action = 'artifact.created' AND target_id = $1",
    )
    .bind(artifact_uuid)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(actor_type, "worker");
    assert_eq!(action, "artifact.created");
    let count_before_rejections: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let blobs_before: usize = app
        .state
        .artifact_store()
        .scan_stored_blobs()
        .unwrap()
        .len();

    // Stale/forged lease token is rejected with 409 lease_lost and no metadata/blob.
    let mut stale_parts = worker_parts(&run, None);
    stale_parts[2] = text_part("lease_token", "TEST_WrongLeaseToken");
    let stale = upload_worker_artifact(&app, &agent_headers, &stale_parts).await;
    stale.assert_error(StatusCode::CONFLICT, "lease_lost");
    assert!(!stale.text.contains("TEST_WrongLeaseToken"));

    // Expired lease rejected.
    sqlx::query(
        "UPDATE worker_commands SET lease_expires_at = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(run.command_id)
    .execute(&app.pool)
    .await
    .unwrap();
    let expired = upload_worker_artifact(&app, &agent_headers, &worker_parts(&run, None)).await;
    expired.assert_error(StatusCode::CONFLICT, "lease_lost");
    // A long legacy lease also expires before recovery.
    sqlx::query(
        "UPDATE worker_commands SET lease_expires_at = now() + interval '90 minutes', \
         updated_at = now() - interval '3 minutes' WHERE id = $1",
    )
    .bind(run.command_id)
    .execute(&app.pool)
    .await
    .unwrap();
    let expired = upload_worker_artifact(&app, &agent_headers, &worker_parts(&run, None)).await;
    expired.assert_error(StatusCode::CONFLICT, "lease_lost");
    sqlx::query(
        "UPDATE worker_commands SET lease_expires_at = now() + interval '10 minutes', updated_at = now() WHERE id = $1",
    )
    .bind(run.command_id)
    .execute(&app.pool)
    .await
    .unwrap();

    // Terminal command rejects uploads under lost lease.
    sqlx::query("UPDATE worker_commands SET status = 'cancelled' WHERE id = $1")
        .bind(run.command_id)
        .execute(&app.pool)
        .await
        .unwrap();
    let terminal = upload_worker_artifact(&app, &agent_headers, &worker_parts(&run, None)).await;
    terminal.assert_error(StatusCode::CONFLICT, "lease_lost");
    sqlx::query("UPDATE worker_commands SET status = 'running' WHERE id = $1")
        .bind(run.command_id)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM artifacts")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        count_before_rejections
    );
    assert_eq!(
        app.state
            .artifact_store()
            .scan_stored_blobs()
            .unwrap()
            .len(),
        blobs_before
    );
    assert_eq!(app.state.artifact_store().count_temp_files().unwrap(), 0);

    // Wrong worker binding (token bound to worker2) cannot upload worker1's command.
    let token_worker2 = create_agent_token(
        &app.pool,
        owner,
        &[project, other_project],
        &["worker:execute"],
        Some(worker2),
    )
    .await;
    let wrong_worker = upload_worker_artifact(
        &app,
        &bearer_headers(&token_worker2),
        &worker_parts(&run, None),
    )
    .await;
    wrong_worker.assert_error(StatusCode::CONFLICT, "lease_lost");

    // Missing worker scope and unbound token are denied.
    let token_missing_scope = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &["worker:claim"],
        Some(worker3),
    )
    .await;
    let missing_scope = upload_worker_artifact(
        &app,
        &bearer_headers(&token_missing_scope),
        &worker_parts(&run, None),
    )
    .await;
    missing_scope.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let unbound = create_agent_token(&app.pool, owner, &[project], &["worker:execute"], None).await;
    let unbound_upload =
        upload_worker_artifact(&app, &bearer_headers(&unbound), &worker_parts(&run, None)).await;
    unbound_upload.assert_error(StatusCode::NOT_FOUND, "not_found");

    // PAT and session cookies are rejected on the worker route.
    let pat = create_pat(
        &app.pool,
        owner,
        &[project],
        &["artifact:read", "artifact:write"],
        false,
        "worker-route-pat",
    )
    .await;
    let pat_upload =
        upload_worker_artifact(&app, &bearer_headers(&pat), &worker_parts(&run, None)).await;
    pat_upload.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let session = login(&app, "worker-owner@example.test").await;
    let session_upload =
        upload_worker_artifact(&app, &session.mutation_headers(), &worker_parts(&run, None)).await;
    session_upload.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let no_auth = upload_worker_artifact(&app, &HeaderMap::new(), &worker_parts(&run, None)).await;
    no_auth.assert_error(StatusCode::UNAUTHORIZED, "auth_required");

    // Missing lease fields are validation errors and leak no token.
    let missing_fields = upload_worker_artifact(
        &app,
        &agent_headers,
        &[file_part("file", Some("x.png"), None, &png)],
    )
    .await;
    missing_fields.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        missing_fields.body["error"]["details"]["issues"][0]["path"],
        "/command_id"
    );

    // Archived project rejects worker uploads with 409 conflict.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let archived = upload_worker_artifact(&app, &agent_headers, &worker_parts(&run, None)).await;
    archived.assert_error(StatusCode::CONFLICT, "conflict");

    // No audit/event row leaks the lease token.
    let leaked_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE metadata::text LIKE '%' || $1 || '%'",
    )
    .bind(&lease_token)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(leaked_audit, 0);
    let leaked_events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE payload::text LIKE '%' || $1 || '%'")
            .bind(&lease_token)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(leaked_events, 0);
    // Allowlist: a token scoped only to other_project cannot upload for project1's command
    // (non-allowlisted project -> 404) but succeeds for a command in its own project.
    let worker4 = seed_worker(&app.pool, "worker-upload-4").await;
    let run4 = seed_run_and_lease(&app, other_project, worker4).await;
    let token_worker4 = create_agent_token(
        &app.pool,
        owner,
        &[other_project],
        &["worker:execute"],
        Some(worker4),
    )
    .await;
    let allowlist_denied = upload_worker_artifact(
        &app,
        &bearer_headers(&token_worker4),
        &worker_parts(&run, None),
    )
    .await;
    allowlist_denied.assert_error(StatusCode::NOT_FOUND, "not_found");
    let allowlist_ok = upload_worker_artifact(
        &app,
        &bearer_headers(&token_worker4),
        &worker_parts(&run4, None),
    )
    .await;
    assert_eq!(
        allowlist_ok.status,
        StatusCode::CREATED,
        "{}",
        allowlist_ok.text
    );
    let _ = (&token_worker2, &token_worker4);

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn artifact_upload_rejections_are_rate_limited_with_retry_after() {
    let Some(db) =
        migrated_test_db_or_skip("artifact_upload_rejections_are_rate_limited_with_retry_after")
            .await
    else {
        return;
    };
    let app = TestApp::with_config(&db, |config| {
        config.max_bytes = 4096;
    });
    let owner = seed_account(&app.pool, "rate-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "rate-project", owner).await;
    let session = login(&app, "rate-owner@example.test").await;
    for _ in 0..30 {
        let rejected = upload_project_artifact(
            &app,
            &project.to_string(),
            &session.mutation_headers(),
            &[file_part("file", Some("../evil.png"), None, &png_bytes())],
        )
        .await;
        rejected.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    let limited = upload_project_artifact(
        &app,
        &project.to_string(),
        &session.mutation_headers(),
        &[file_part("file", Some("../evil.png"), None, &png_bytes())],
    )
    .await;
    limited.assert_error(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    let retry_after = limited
        .header("retry-after")
        .expect("retry-after header")
        .parse::<u64>()
        .expect("seconds");
    assert!(retry_after >= 1);
    assert!(
        limited.body["error"]["details"]["retry_after_ms"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );
    let rate_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'auth.rate_limited' AND outcome = 'denied'",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(rate_audits >= 1);
    drop(app);
    db.cleanup().await.expect("cleanup");
}
