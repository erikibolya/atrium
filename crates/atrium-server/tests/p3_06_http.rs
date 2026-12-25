//! P3-06 HTTP/router integration tests: audit report read auth matrix (roles/PAT scopes/read-only/
//! allowlist/agent token/non-member 404), filters/pagination/cursors, artifact auth compatibility,
//! remediation endpoint CSRF/idempotency/validation/archived/events and generated task queue path.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments,
    dead_code
)]

#[path = "p2_07_support/mod.rs"]
mod p207;
mod support;

use atrium_contracts::scopes::Scope;
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use p207::{
    TestApp, add_membership, bearer_headers, create_pat, file_part, login, png_bytes, seed_account,
    seed_project, send, send_json, upload_artifact,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::{TestDatabase, migrated_test_db_or_skip};

const FAKE_PAT_SENTINEL: &str = "atr_pat_TEST_p306_http_secret_0123456789abcdef";

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000 + seconds).expect("timestamp")
}

async fn seed_agent_token(pool: &PgPool, created_by: Uuid, project: Uuid) -> String {
    let generated = generate_token(TokenKind::Agent).expect("agent token");
    let record = NewAgentToken {
        id: Uuid::now_v7(),
        name: "P3-06 audit agent token".to_owned(),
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

fn report_findings(keys: &[(&str, &str)]) -> Value {
    Value::Array(
        keys.iter()
            .map(|(key, severity)| {
                json!({
                    "finding_key": key,
                    "severity": severity,
                    "title": format!("Finding {key}"),
                    "description": format!("Description for {key}."),
                    "evidence_refs": ["src/lib.rs:10"],
                    "recommended_remediation": format!("Remediate {key}."),
                })
            })
            .collect(),
    )
}

async fn seed_audit_task_run(pool: &PgPool, project: Uuid, suffix: &str) -> (Uuid, Uuid) {
    let task_id = Uuid::now_v7();
    let run_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status) VALUES ($1, $2, $3, 'audit', 'done')",
    )
    .bind(task_id)
    .bind(project)
    .bind(format!("Audit task {suffix}"))
    .execute(pool)
    .await
    .expect("insert audit task");
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status) VALUES ($1, $2, 1, 'succeeded')",
    )
    .bind(run_id)
    .bind(task_id)
    .execute(pool)
    .await
    .expect("insert audit run");
    (task_id, run_id)
}

async fn seed_report(
    pool: &PgPool,
    project: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    summary: &str,
    findings: Value,
    artifact_refs: Value,
    created_at: OffsetDateTime,
) -> Uuid {
    let id = Uuid::now_v7();
    let scope = json!({"description": "Repository read-only audit", "paths": ["src/"]});
    let content_bytes = 512i32;
    sqlx::query(
        "INSERT INTO audit_reports \
            (id, project_id, task_id, run_id, schema_version, summary, scope, findings, \
             content_bytes, redaction, artifact_refs, created_at) \
         VALUES ($1, $2, $3, $4, 1, $5, $6, $7, $8, \
                 '{\"redacted\":false,\"redacted_fields\":0}'::jsonb, $9, $10)",
    )
    .bind(id)
    .bind(project)
    .bind(task_id)
    .bind(run_id)
    .bind(summary)
    .bind(scope)
    .bind(findings)
    .bind(content_bytes)
    .bind(artifact_refs)
    .bind(created_at)
    .execute(pool)
    .await
    .expect("insert audit report");
    id
}

struct HttpFixture {
    db: TestDatabase,
    app: TestApp,
    owner: Uuid,
    manager: Uuid,
    member: Uuid,
    viewer: Uuid,
    tester: Uuid,
    outsider: Uuid,
    project: Uuid,
    project_b: Uuid,
    task_a: Uuid,
    run_a: Uuid,
    report_a: Uuid,
    task_b: Uuid,
    run_b: Uuid,
    report_b: Uuid,
}

async fn fixture(test_name: &str) -> Option<HttpFixture> {
    let db = migrated_test_db_or_skip(test_name).await?;
    let app = TestApp::new(&db, 1024 * 1024);
    let pool = db.pool();
    let owner = seed_account(pool, "owner-p306@example.test", "owner").await;
    let manager = seed_account(pool, "manager-p306@example.test", "member").await;
    let member = seed_account(pool, "member-p306@example.test", "member").await;
    let viewer = seed_account(pool, "viewer-p306@example.test", "member").await;
    let tester = seed_account(pool, "tester-p306@example.test", "member").await;
    let outsider = seed_account(pool, "outsider-p306@example.test", "member").await;
    let project = seed_project(pool, "p306-audit-a", manager).await;
    let project_b = seed_project(pool, "p306-audit-b", outsider).await;
    add_membership(pool, project, manager, "manager", manager).await;
    add_membership(pool, project, member, "member", manager).await;
    add_membership(pool, project, viewer, "viewer", manager).await;
    add_membership(pool, project, tester, "tester", manager).await;
    add_membership(pool, project_b, outsider, "manager", outsider).await;

    let (task_a, run_a) = seed_audit_task_run(pool, project, "a").await;
    let report_a = seed_report(
        pool,
        project,
        task_a,
        run_a,
        "Primary audit summary with two findings.",
        report_findings(&[("alpha-high", "high"), ("beta-medium", "medium")]),
        json!([]),
        at(1),
    )
    .await;
    let (task_a2, run_a2) = seed_audit_task_run(pool, project, "a2").await;
    let _report_a2 = seed_report(
        pool,
        project,
        task_a2,
        run_a2,
        "Second audit summary with one low finding.",
        report_findings(&[("gamma-low", "low")]),
        json!([]),
        at(2),
    )
    .await;
    let (task_b, run_b) = seed_audit_task_run(pool, project_b, "b").await;
    let report_b = seed_report(
        pool,
        project_b,
        task_b,
        run_b,
        "Other project audit summary.",
        report_findings(&[("delta-high", "high")]),
        json!([]),
        at(3),
    )
    .await;
    Some(HttpFixture {
        db,
        app,
        owner,
        manager,
        member,
        viewer,
        tester,
        outsider,
        project,
        project_b,
        task_a,
        run_a,
        report_a,
        task_b,
        run_b,
        report_b,
    })
}

fn project_reports_url(project: Uuid) -> String {
    format!("/api/v1/projects/{project}/audit-reports")
}

fn task_reports_url(task: Uuid) -> String {
    format!("/api/v1/tasks/{task}/audit-reports")
}

fn run_reports_url(run: Uuid) -> String {
    format!("/api/v1/runs/{run}/audit-reports")
}

fn report_url(report: Uuid) -> String {
    format!("/api/v1/audit-reports/{report}")
}

fn remediation_url(report: Uuid) -> String {
    format!("/api/v1/audit-reports/{report}/remediation-tasks")
}

#[tokio::test]
async fn audit_report_reads_auth_matrix_filters_pagination_and_artifact_auth() {
    let Some(fixture) =
        fixture("audit_report_reads_auth_matrix_filters_pagination_and_artifact_auth").await
    else {
        return;
    };
    let app = &fixture.app;
    let pool = fixture.db.pool();
    let project = fixture.project;

    // Upload a P2-07 artifact to the audit run, then seed a report referencing it.
    let manager_session = login(app, "manager-p306@example.test").await;
    let upload = upload_artifact(
        app,
        &fixture.run_a.to_string(),
        &manager_session.mutation_headers(),
        &[
            file_part(
                "file",
                Some("audit-proof.png"),
                Some("image/png"),
                &png_bytes(),
            ),
            p207::text_part("kind", "screenshot"),
        ],
    )
    .await;
    assert_eq!(
        upload.status,
        StatusCode::OK,
        "upload failed: {}",
        upload.text
    );
    let artifact_id = upload.body["id"].as_str().expect("artifact id").to_owned();
    let artifact_sha = upload.body["sha256"].as_str().expect("sha").to_owned();
    let artifact_size = upload.body["size_bytes"].as_u64().expect("size");
    let artifact_ref = json!({
        "kind": "screenshot",
        "path": "captures/audit-proof.png",
        "sha256": artifact_sha,
        "size_bytes": artifact_size,
        "mime": "image/png",
    });
    let artifact_report_id = {
        let (task, run) = seed_audit_task_run(pool, project, "artifact").await;
        seed_report(
            pool,
            project,
            task,
            run,
            "Audit summary with artifact reference.",
            report_findings(&[("artifact-finding", "info")]),
            json!([artifact_ref]),
            at(4),
        )
        .await
    };

    // Unauthenticated / agent token rejection on every route.
    for uri in [
        project_reports_url(project),
        report_url(fixture.report_a),
        task_reports_url(fixture.task_a),
        run_reports_url(fixture.run_a),
    ] {
        let anon = send(app, Method::GET, &uri, HeaderMap::new(), None).await;
        anon.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    }
    let agent_token = seed_agent_token(pool, fixture.owner, project).await;
    for uri in [
        project_reports_url(project),
        report_url(fixture.report_a),
        task_reports_url(fixture.task_a),
        run_reports_url(fixture.run_a),
    ] {
        let denied = send(app, Method::GET, &uri, bearer_headers(&agent_token), None).await;
        denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }

    // Session roles: owner/manager/member/viewer/tester may read; outsider gets 404.
    let owner_session = login(app, "owner-p306@example.test").await;
    let member_session = login(app, "member-p306@example.test").await;
    let viewer_session = login(app, "viewer-p306@example.test").await;
    let tester_session = login(app, "tester-p306@example.test").await;
    let outsider_session = login(app, "outsider-p306@example.test").await;
    for session in [
        &owner_session,
        &manager_session,
        &member_session,
        &viewer_session,
        &tester_session,
    ] {
        let response = send(
            app,
            Method::GET,
            &project_reports_url(project),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["items"].as_array().expect("items").len(), 3);
        let detail = send(
            app,
            Method::GET,
            &report_url(fixture.report_a),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
        assert_eq!(detail.body["id"], json!(fixture.report_a.to_string()));
        assert_eq!(
            detail.body["findings"].as_array().expect("findings").len(),
            2
        );
        assert_eq!(detail.body["remediation_links"], json!([]));
        assert_eq!(detail.body["content_bytes"], json!(512));
        assert_eq!(detail.body["redaction"]["redacted"], json!(false));
    }
    let outsider = send(
        app,
        Method::GET,
        &project_reports_url(project),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_other = send(
        app,
        Method::GET,
        &report_url(fixture.report_a),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_other.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_task = send(
        app,
        Method::GET,
        &task_reports_url(fixture.task_a),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_task.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_run = send(
        app,
        Method::GET,
        &run_reports_url(fixture.run_a),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_run.assert_error(StatusCode::NOT_FOUND, "not_found");

    // PAT scope/read-only/allowlist matrix on project list and detail.
    let task_read_ro = create_pat(
        pool,
        fixture.member,
        &[project],
        &["task:read"],
        true,
        "task-ro",
    )
    .await;
    let run_read = create_pat(
        pool,
        fixture.member,
        &[project],
        &["run:read"],
        false,
        "run",
    )
    .await;
    let project_read_ro = create_pat(
        pool,
        fixture.member,
        &[project],
        &["project:read"],
        true,
        "project-ro",
    )
    .await;
    let wrong_scope = create_pat(
        pool,
        fixture.member,
        &[project],
        &["task:write"],
        false,
        "write-only",
    )
    .await;
    let other_allowlist = create_pat(
        pool,
        fixture.member,
        &[fixture.project_b],
        &["task:read"],
        false,
        "other",
    )
    .await;
    for token in [&task_read_ro, &run_read, &project_read_ro] {
        let list = send(
            app,
            Method::GET,
            &project_reports_url(project),
            bearer_headers(token),
            None,
        )
        .await;
        assert_eq!(list.status, StatusCode::OK, "{}", list.text);
        let detail = send(
            app,
            Method::GET,
            &report_url(fixture.report_a),
            bearer_headers(token),
            None,
        )
        .await;
        assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
        let by_task = send(
            app,
            Method::GET,
            &task_reports_url(fixture.task_a),
            bearer_headers(token),
            None,
        )
        .await;
        assert_eq!(by_task.status, StatusCode::OK, "{}", by_task.text);
        let by_run = send(
            app,
            Method::GET,
            &run_reports_url(fixture.run_a),
            bearer_headers(token),
            None,
        )
        .await;
        assert_eq!(by_run.status, StatusCode::OK, "{}", by_run.text);
    }
    let denied_scope = send(
        app,
        Method::GET,
        &project_reports_url(project),
        bearer_headers(&wrong_scope),
        None,
    )
    .await;
    denied_scope.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let denied_detail_scope = send(
        app,
        Method::GET,
        &report_url(fixture.report_a),
        bearer_headers(&wrong_scope),
        None,
    )
    .await;
    denied_detail_scope.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let denied_allowlist = send(
        app,
        Method::GET,
        &project_reports_url(project),
        bearer_headers(&other_allowlist),
        None,
    )
    .await;
    denied_allowlist.assert_error(StatusCode::NOT_FOUND, "not_found");
    let denied_detail_allowlist = send(
        app,
        Method::GET,
        &report_url(fixture.report_a),
        bearer_headers(&other_allowlist),
        None,
    )
    .await;
    denied_detail_allowlist.assert_error(StatusCode::NOT_FOUND, "not_found");

    // By-task / by-run reports return only the matching report.
    let task_reports = send(
        app,
        Method::GET,
        &task_reports_url(fixture.task_a),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(task_reports.status, StatusCode::OK, "{}", task_reports.text);
    assert_eq!(task_reports.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        task_reports.body["items"][0]["id"],
        json!(fixture.report_a.to_string())
    );
    let run_reports = send(
        app,
        Method::GET,
        &run_reports_url(fixture.run_a),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(run_reports.status, StatusCode::OK, "{}", run_reports.text);
    assert_eq!(
        run_reports.body["items"][0]["task_id"],
        json!(fixture.task_a.to_string())
    );

    // Filters.
    let by_task_filter = send(
        app,
        Method::GET,
        &format!(
            "{}?task_id={}",
            project_reports_url(project),
            fixture.task_a
        ),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        by_task_filter.status,
        StatusCode::OK,
        "{}",
        by_task_filter.text
    );
    assert_eq!(by_task_filter.body["items"].as_array().unwrap().len(), 1);
    let by_run_filter = send(
        app,
        Method::GET,
        &format!("{}?run_id={}", project_reports_url(project), fixture.run_a),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        by_run_filter.status,
        StatusCode::OK,
        "{}",
        by_run_filter.text
    );
    assert_eq!(by_run_filter.body["items"].as_array().unwrap().len(), 1);
    let by_severity = send(
        app,
        Method::GET,
        &format!("{}?severity=medium", project_reports_url(project)),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(by_severity.status, StatusCode::OK, "{}", by_severity.text);
    let items = by_severity.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], json!(fixture.report_a.to_string()));
    // severity+task filters are intersected.
    let none = send(
        app,
        Method::GET,
        &format!(
            "{}?severity=info&task_id={}",
            project_reports_url(project),
            fixture.task_b
        ),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(none.body["items"].as_array().unwrap().len(), 0);

    // Pagination and cursor binding.
    let page1 = send(
        app,
        Method::GET,
        &format!("{}?limit=1", project_reports_url(project)),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page1.status, StatusCode::OK, "{}", page1.text);
    assert_eq!(page1.body["has_more"], json!(true));
    let cursor = page1.body["next_cursor"]
        .as_str()
        .expect("next_cursor")
        .to_owned();
    let page2 = send(
        app,
        Method::GET,
        &format!("{}?limit=1&cursor={}", project_reports_url(project), cursor),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page2.status, StatusCode::OK, "{}", page2.text);
    let page1_id = page1.body["items"][0]["id"].as_str().unwrap();
    let page2_id = page2.body["items"][0]["id"].as_str().unwrap();
    assert_ne!(page1_id, page2_id);
    // Cursor reuse with different filter -> 400 invalid_cursor.
    let reused = send(
        app,
        Method::GET,
        &format!(
            "{}?limit=1&severity=high&cursor={}",
            project_reports_url(project),
            cursor
        ),
        member_session.read_headers(),
        None,
    )
    .await;
    reused.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    let bad_cursor = send(
        app,
        Method::GET,
        &format!("{}?cursor=not-a-cursor", project_reports_url(project)),
        member_session.read_headers(),
        None,
    )
    .await;
    bad_cursor.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");

    // Query validation/error envelopes.
    let unknown = send(
        app,
        Method::GET,
        &format!("{}?bogus=1", project_reports_url(project)),
        member_session.read_headers(),
        None,
    )
    .await;
    unknown.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let bad_severity = send(
        app,
        Method::GET,
        &format!("{}?severity=blocker", project_reports_url(project)),
        member_session.read_headers(),
        None,
    )
    .await;
    bad_severity.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    for limit in ["0", "201"] {
        let response = send(
            app,
            Method::GET,
            &format!("{}?limit={limit}", project_reports_url(project)),
            member_session.read_headers(),
            None,
        )
        .await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    let task_unknown_filter = send(
        app,
        Method::GET,
        &format!(
            "{}?task_id={}",
            task_reports_url(fixture.task_a),
            fixture.task_b
        ),
        member_session.read_headers(),
        None,
    )
    .await;
    task_unknown_filter.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Artifact refs in report detail are safe metadata; download uses existing artifact auth.
    let artifact_report = send(
        app,
        Method::GET,
        &report_url(artifact_report_id),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        artifact_report.status,
        StatusCode::OK,
        "{}",
        artifact_report.text
    );
    assert_eq!(
        artifact_report.body["artifact_refs"][0]["path"],
        json!("captures/audit-proof.png")
    );
    assert_eq!(
        artifact_report.body["artifact_refs"][0]["sha256"],
        upload.body["sha256"]
    );
    let download = send(
        app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(download.status, StatusCode::OK);
    assert_eq!(download.bytes, png_bytes());
    let download_outsider = send(
        app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    download_outsider.assert_error(StatusCode::NOT_FOUND, "not_found");
    let artifact_read_pat = create_pat(
        pool,
        fixture.member,
        &[project],
        &["artifact:read"],
        false,
        "artifact",
    )
    .await;
    let download_pat = send(
        app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        bearer_headers(&artifact_read_pat),
        None,
    )
    .await;
    assert_eq!(download_pat.status, StatusCode::OK);
    let download_wrong_pat = send(
        app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        bearer_headers(&task_read_ro),
        None,
    )
    .await;
    download_wrong_pat.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // No secrets or host paths in read responses; report payload has no host paths.
    for response in [
        &page1,
        &page2,
        &artifact_report,
        &task_reports,
        &run_reports,
    ] {
        assert!(!response.text.contains(FAKE_PAT_SENTINEL));
        assert!(!response.text.contains(&artifact_read_pat));
        assert!(!response.text.contains(&task_read_ro));
        assert!(!response.text.contains(env!("CARGO_MANIFEST_DIR")));
        assert!(!response.text.contains("/home/"));
        assert!(!response.text.contains("C:\\"));
    }

    // Archived projects remain readable.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("archive");
    let archived_list = send(
        app,
        Method::GET,
        &project_reports_url(project),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        archived_list.status,
        StatusCode::OK,
        "{}",
        archived_list.text
    );
    let archived_detail = send(
        app,
        Method::GET,
        &report_url(fixture.report_a),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        archived_detail.status,
        StatusCode::OK,
        "{}",
        archived_detail.text
    );
}

#[tokio::test]
async fn remediation_http_auth_csrf_idempotency_validation_archived_and_events() {
    let Some(fixture) =
        fixture("remediation_http_auth_csrf_idempotency_validation_archived_and_events").await
    else {
        return;
    };
    let app = &fixture.app;
    let pool = fixture.db.pool();
    let project = fixture.project;
    let report = fixture.report_a;
    let url = remediation_url(report);
    let manager_session = login(app, "manager-p306@example.test").await;
    let member_session = login(app, "member-p306@example.test").await;
    let viewer_session = login(app, "viewer-p306@example.test").await;
    let tester_session = login(app, "tester-p306@example.test").await;
    let outsider_session = login(app, "outsider-p306@example.test").await;
    let owner_session = login(app, "owner-p306@example.test").await;

    let body = json!({"mode": "selected", "finding_keys": ["alpha-high"], "priority": 3});
    // Anonymous/agent token.
    let anon = send_json(app, Method::POST, &url, HeaderMap::new(), Some(&body)).await;
    anon.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    let agent_token = seed_agent_token(pool, fixture.owner, project).await;
    let agent = send_json(
        app,
        Method::POST,
        &url,
        bearer_headers(&agent_token),
        Some(&body),
    )
    .await;
    agent.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    // Cookie CSRF required.
    let no_csrf = send_json(
        app,
        Method::POST,
        &url,
        member_session.read_headers(),
        Some(&body),
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    // Viewer/tester lack TaskWrite -> 403 forbidden.
    for session in [&viewer_session, &tester_session] {
        let response = send_json(
            app,
            Method::POST,
            &url,
            session.mutation_headers(),
            Some(&body),
        )
        .await;
        response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    }
    // Outsider / non-member -> 404.
    let outsider = send_json(
        app,
        Method::POST,
        &url,
        outsider_session.mutation_headers(),
        Some(&body),
    )
    .await;
    outsider.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_project_b = send_json(
        app,
        Method::POST,
        &remediation_url(fixture.report_b),
        outsider_session.mutation_headers(),
        Some(&json!({"mode": "all"})),
    )
    .await;
    assert_eq!(
        outsider_project_b.status,
        StatusCode::OK,
        "{}",
        outsider_project_b.text
    );
    assert_eq!(
        outsider_project_b.body["links"][0]["finding_key"],
        json!("delta-high")
    );

    // Member creates selected remediation with Idempotency-Key.
    let mut headers = member_session.mutation_headers();
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("rem-key-1"),
    );
    let created = send_json(app, Method::POST, &url, headers.clone(), Some(&body)).await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert_eq!(created.body["report_id"], json!(report.to_string()));
    assert_eq!(created.body["links"].as_array().unwrap().len(), 1);
    assert_eq!(created.body["links"][0]["finding_key"], json!("alpha-high"));
    assert_eq!(created.body["tasks"].as_array().unwrap().len(), 1);
    let generated_task_id = created.body["tasks"][0]["id"]
        .as_str()
        .expect("task id")
        .to_owned();
    assert_eq!(created.body["tasks"][0]["kind"], json!("implementation"));
    assert_eq!(created.body["tasks"][0]["status"], json!("backlog"));
    assert_eq!(created.body["tasks"][0]["priority"], json!(3));
    assert_eq!(
        created.body["tasks"][0]["project_id"],
        json!(project.to_string())
    );
    let description = created.body["tasks"][0]["description"]
        .as_str()
        .expect("description");
    assert!(description.contains(&report.to_string()));
    assert!(description.contains("alpha-high"));
    assert!(
        created.body["tasks"][0]["acceptance_criteria"]
            .as_str()
            .expect("acceptance")
            .contains("alpha-high")
    );

    // Replay returns the stored response with X-Atrium-Idempotent-Replay: true.
    let replay = send_json(app, Method::POST, &url, headers.clone(), Some(&body)).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body, created.body);
    // Same key different body -> 409 idempotency_conflict.
    let conflict = send_json(
        app,
        Method::POST,
        &url,
        headers,
        Some(&json!({"mode": "all"})),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    // Manager creates remaining finding via mode all; links/tasks returned in report order.
    let all = send_json(
        app,
        Method::POST,
        &url,
        manager_session.mutation_headers(),
        Some(&json!({"mode": "all"})),
    )
    .await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    assert_eq!(all.body["links"].as_array().unwrap().len(), 2);
    assert_eq!(all.body["links"][0]["finding_key"], json!("alpha-high"));
    assert_eq!(all.body["links"][1]["finding_key"], json!("beta-medium"));
    assert_eq!(
        all.body["links"][0]["remediation_task_id"],
        json!(generated_task_id)
    );
    let beta_task_id = all.body["links"][1]["remediation_task_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(beta_task_id, generated_task_id);

    // Owner can also call (all links exist -> 200 idempotent overlap, no duplicates).
    let owner_call = send_json(
        app,
        Method::POST,
        &url,
        owner_session.mutation_headers(),
        Some(&json!({"mode": "all"})),
    )
    .await;
    assert_eq!(owner_call.status, StatusCode::OK, "{}", owner_call.text);
    assert_eq!(owner_call.body["links"].as_array().unwrap().len(), 2);

    // Report detail now includes persisted remediation links.
    let detail = send(
        app,
        Method::GET,
        &report_url(report),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(
        detail.body["remediation_links"].as_array().unwrap().len(),
        2
    );
    let tasks_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'implementation'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("tasks count");
    assert_eq!(tasks_count, 2);

    // Events and audit rows emitted; no secrets/tokens/host paths.
    let event_payload: Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id = $1 AND type = 'audit.remediation_created' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("remediation event");
    assert_eq!(event_payload["report_id"], json!(report.to_string()));
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'audit.remediation_created'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("audit count");
    assert!(audit_count >= 2);
    let event_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(payload::text, ' '), '') FROM events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("event text");
    let audit_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(metadata::text, ' '), '') FROM audit_events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("audit text");
    for text in [&event_text, &audit_text, &created.text, &all.text] {
        assert!(!text.contains(&agent_token));
        assert!(!text.contains(FAKE_PAT_SENTINEL));
        assert!(!text.contains("/home/"));
        assert!(!text.contains("C:\\"));
    }

    // PAT matrix on remediation endpoint.
    let write_pat = create_pat(
        pool,
        fixture.member,
        &[project],
        &["task:write"],
        false,
        "p306-write",
    )
    .await;
    let readonly_write_pat = create_pat(
        pool,
        fixture.member,
        &[project],
        &["task:write"],
        true,
        "p306-ro-write",
    )
    .await;
    let read_pat = create_pat(
        pool,
        fixture.member,
        &[project],
        &["task:read"],
        false,
        "p306-read",
    )
    .await;
    let other_write_pat = create_pat(
        pool,
        fixture.member,
        &[fixture.project_b],
        &["task:write"],
        false,
        "p306-other",
    )
    .await;
    let ro_denied = send_json(
        app,
        Method::POST,
        &url,
        bearer_headers(&readonly_write_pat),
        Some(&json!({"mode": "all"})),
    )
    .await;
    ro_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let read_scope_denied = send_json(
        app,
        Method::POST,
        &url,
        bearer_headers(&read_pat),
        Some(&json!({"mode": "all"})),
    )
    .await;
    read_scope_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let other_pat_denied = send_json(
        app,
        Method::POST,
        &url,
        bearer_headers(&other_write_pat),
        Some(&json!({"mode": "all"})),
    )
    .await;
    other_pat_denied.assert_error(StatusCode::NOT_FOUND, "not_found");
    let write_pat_allowed = send_json(
        app,
        Method::POST,
        &url,
        bearer_headers(&write_pat),
        Some(&json!({"mode": "all"})),
    )
    .await;
    assert_eq!(
        write_pat_allowed.status,
        StatusCode::OK,
        "{}",
        write_pat_allowed.text
    );
    assert_eq!(write_pat_allowed.body["links"].as_array().unwrap().len(), 2);

    // Validation / malformed requests on an existing project report.
    let unknown_field = send_json(
        app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({"mode": "all", "unexpected": true})),
    )
    .await;
    unknown_field.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let empty_selected = send_json(
        app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({"mode": "selected", "finding_keys": []})),
    )
    .await;
    empty_selected.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let unknown_key = send_json(
        app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({"mode": "selected", "finding_keys": ["missing-key"]})),
    )
    .await;
    unknown_key.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let all_with_keys = send_json(
        app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({"mode": "all", "finding_keys": ["alpha-high"]})),
    )
    .await;
    all_with_keys.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let wrong_content_type = send(
        app,
        Method::POST,
        &url,
        {
            let mut headers = member_session.mutation_headers();
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain"));
            headers
        },
        Some(b"{}".to_vec()),
    )
    .await;
    wrong_content_type.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");
    let malformed_json = send(
        app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(b"{not json".to_vec()),
    )
    .await;
    malformed_json.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    // Invalid report id path is 404.
    let missing_report = send_json(
        app,
        Method::POST,
        &remediation_url(Uuid::now_v7()),
        member_session.mutation_headers(),
        Some(&json!({"mode": "all"})),
    )
    .await;
    missing_report.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Generated remediation task is an ordinary task visible through the task API and can be
    // queued through the normal task queue endpoint.
    let task_get = send(
        app,
        Method::GET,
        &format!("/api/v1/tasks/{generated_task_id}"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(task_get.status, StatusCode::OK, "{}", task_get.text);
    assert_eq!(task_get.body["kind"], json!("implementation"));
    assert_eq!(task_get.body["status"], json!("backlog"));
    let queue_response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/tasks/{beta_task_id}/queue"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        queue_response.status,
        StatusCode::OK,
        "{}",
        queue_response.text
    );
    assert_eq!(queue_response.body["task"]["status"], json!("ready"));
    let queued_command: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' AND status = 'queued'",
    )
    .bind(Uuid::parse_str(&beta_task_id).unwrap())
    .fetch_one(pool)
    .await
    .expect("queued command");
    assert_eq!(queued_command, 1);

    // Archived project rejects remediation with 409 conflict; report reads still work.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("archive");
    let archived = send_json(
        app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({"mode": "all"})),
    )
    .await;
    archived.assert_error(StatusCode::CONFLICT, "conflict");
    let readable = send(
        app,
        Method::GET,
        &report_url(report),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(readable.status, StatusCode::OK, "{}", readable.text);
}
