//! Project-wide studies have no owning team. A narrowed credential cannot inherit
//! project-wide access from a worker binding, even with an existing valid lease.
#![allow(clippy::too_many_lines)]

#[path = "p2_07_support/mod.rs"]
mod p207;
#[path = "p4_06_support/mod.rs"]
mod p406;
mod support;

use atrium_server::supervisor::SupervisorService;
use axum::http::{Method, StatusCode, header};
use p207::{TestApp, send_json};
use p406::{study_child_url, worker_headers};
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

async fn loopback(app: &TestApp) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let router = app.router.clone();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (origin, server)
}

#[tokio::test]
async fn scoped_pat_cannot_read_or_change_unassigned_studies_or_previews() {
    let Some(db) = support::db::migrated_test_db_or_skip("design_team_pat").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, session, ..) =
        p406::seed_design_project(&app).await;
    let created =
        p406::create_study(&app, &session, project, "Team test", Some("Private design")).await;
    let study = Uuid::parse_str(created.body["id"].as_str().unwrap()).unwrap();
    let artifact = p406::upload_project_artifact(
        &app,
        &session,
        project,
        "test.png",
        "screenshot",
        &p207::png_bytes(),
    )
    .await;
    let artifact_id = artifact["id"].as_str().unwrap();
    let pat = p207::create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:read", "design:write", "artifact:read"],
        false,
        "design-scope",
    )
    .await;
    let path = study_child_url(project, study, "/generations");
    let read = send_json(&app, Method::GET, &path, p406::pat_headers(&pat), None).await;
    assert_eq!(read.status, StatusCode::OK);
    let job = read.body["items"][0]["id"].as_str().unwrap();
    let changed = sqlx::query(
        "INSERT INTO personal_access_token_teams(token_id,team_id,created_at)
        SELECT p.id,t.id,now() FROM personal_access_tokens p CROSS JOIN teams t
        WHERE p.name='design-scope' AND t.project_id=$1 AND t.is_default",
    )
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    assert_eq!(changed.rows_affected(), 1);
    let (origin, server) = loopback(&app).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for url in [
        path.clone(),
        format!("{path}/{job}"),
        p406::study_url(project, study),
        format!("/api/v1/artifacts/{artifact_id}/preview"),
        format!("/api/v1/artifacts/{artifact_id}/preview/descriptor"),
        format!("/api/v1/artifacts/{artifact_id}"),
        format!("/api/v1/projects/{project}/artifacts"),
    ] {
        let response = client
            .get(format!("{origin}{url}"))
            .bearer_auth(&pat)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{url}");
    }
    server.abort();
    let cancel = send_json(
        &app,
        Method::POST,
        &format!("{path}/{job}/cancel"),
        p406::pat_headers(&pat),
        Some(&json!({"expected_revision":1})),
    )
    .await;
    assert_eq!(cancel.status, StatusCode::NOT_FOUND);
    let read = send_json(&app, Method::GET, &path, session.read_headers(), None).await;
    assert_eq!(read.body["items"][0]["state"], "queued");
}

#[tokio::test]
async fn waiting_generation_reports_loop_gate_without_exposing_selected_task() {
    let Some(db) = support::db::migrated_test_db_or_skip("design_loop_wait").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, session, ..) = p406::seed_design_project(&app).await;
    let study = p406::create_study(&app, &session, project, "Draft", Some("Generate")).await;
    let id = Uuid::parse_str(study.body["id"].as_str().unwrap()).unwrap();
    let selected = Uuid::now_v7();
    for (state, task, expected) in [
        ("paused", None, "loop_paused"),
        ("active", Some(selected), "task_only"),
        ("active", None, "no_generation_worker"),
    ] {
        sqlx::query("UPDATE project_loops SET state=$2, only_task_id=$3 WHERE project_id=$1")
            .bind(project)
            .bind(state)
            .bind(task)
            .execute(&app.pool)
            .await
            .unwrap();
        let read = send_json(
            &app,
            Method::GET,
            &study_child_url(project, id, "/generations"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(read.status, StatusCode::OK);
        assert_eq!(
            read.body["items"][0]["metadata"]["availability"]["generation"],
            expected
        );
        assert!(!read.text.contains(&selected.to_string()));
        assert_eq!(read.body["items"][0]["state"], "queued");
        assert!(read.body["items"][0]["command_id"].is_null());
    }
}

#[tokio::test]
async fn restricted_worker_cannot_claim_project_design() {
    check_worker_scope(false).await;
}

#[tokio::test]
async fn only_compatible_worker_claims_render_without_charging_ineligible_worker() {
    let Some(db) = support::db::migrated_test_db_or_skip("design_renderer_claim").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, session, ..) =
        p406::seed_design_project(&app).await;
    let scopes = ["worker:register", "worker:claim"];
    let first = p406::create_agent_token(&app.pool, manager, project, &scopes).await;
    let second = p406::create_agent_token(&app.pool, manager, project, &scopes).await;
    let registration = send_json(&app, Method::POST, "/api/v1/worker/register", worker_headers(&first),
        Some(&json!({
            "protocol_version":1,"name":"generation-only","version":"0.1.0","build_commit":"abc1234",
            "os":"linux","arch":"x86_64","capacity":{"slots":1,"labels":["test"]},
            "capabilities":{"command_kinds":["design.generate","design.render"],"sandboxes":["process"],
            "opencode":{"version":"unknown"},"renderers":[]}
        }))).await;
    assert_eq!(registration.status, StatusCode::OK);
    let worker = &registration.body["worker_id"];
    let compatible = p406::register_design_worker(&app, &second).await;
    let study = p406::create_study(&app, &session, project, "Render", Some("Static")).await;
    let id = Uuid::parse_str(study.body["id"].as_str().unwrap()).unwrap();
    let plan = p406::render_request(
        vec![p406::sample_variant("desktop", "Desktop", 1440, 900)],
        "dev",
    );
    let render = p406::request_render(
        &app,
        session.mutation_headers(),
        project,
        id,
        &plan,
        Some("renderer-claim"),
    )
    .await;
    assert_eq!(render.status, StatusCode::OK);
    let state = || async {
        sqlx::query_as::<_, (String, i32, String, i32, Option<Uuid>)>(
            "SELECT j.state,j.attempt,c.status,c.attempt,c.worker_id FROM design_render_jobs j
             JOIN worker_commands c ON c.id=j.command_id WHERE j.study_id=$1",
        )
        .bind(id)
        .fetch_one(&app.pool)
        .await
        .unwrap()
    };
    let before = state().await;
    assert_eq!(before.2, "queued");
    let claim = || async {
        send_json(&app, Method::POST, "/api/v1/worker/claim", worker_headers(&first),
            Some(&json!({"worker_id":worker,"available_slots":1,"supported_kinds":["design.generate","design.render"],"wait_ms":0}))).await
    };
    assert_eq!(claim().await.status, StatusCode::NO_CONTENT);
    assert_eq!(state().await, before);
    let generation =
        p406::create_study(&app, &session, project, "Generate", Some("Generate")).await;
    SupervisorService::new(app.pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .unwrap();
    let generated = claim().await;
    assert_eq!(generated.body["command"]["kind"], "design.generate");
    assert_eq!(
        generated.body["command"]["payload"]["study_id"],
        generation.body["id"]
    );
    assert_eq!(state().await, before);
    // Exercise the locked worker row, including a renderer that changed after registration.
    sqlx::query(
        "UPDATE workers SET capabilities=jsonb_set(capabilities,'{renderers}',
                 (capabilities->'renderers') || (capabilities->'renderers')) WHERE id=$1",
    )
    .bind(compatible)
    .execute(&app.pool)
    .await
    .unwrap();
    let duplicate = send_json(&app, Method::POST, "/api/v1/worker/claim", worker_headers(&second),
        Some(&json!({"worker_id":compatible,"available_slots":1,"supported_kinds":["design.render"],"wait_ms":0}))).await;
    assert_eq!(duplicate.status, StatusCode::NO_CONTENT);
    assert_eq!(state().await, before);
    for (name, protocol, stale) in [
        ("playwright-web", 1, false),
        ("static-html", 99, false),
        ("static-html", 1, true),
    ] {
        sqlx::query("UPDATE workers SET stale_build=$2, capabilities=jsonb_set(capabilities,'{renderers}', $3) WHERE id=$1")
            .bind(compatible).bind(stale)
            .bind(json!([{"name":name,"adapter_version":"0.1.0","protocol_versions":[protocol]}]))
            .execute(&app.pool).await.unwrap();
        let blocked = send_json(&app, Method::POST, "/api/v1/worker/claim", worker_headers(&second),
            Some(&json!({"worker_id":compatible,"available_slots":1,"supported_kinds":["design.render"],"wait_ms":0}))).await;
        assert_eq!(blocked.status, StatusCode::NO_CONTENT);
        assert_eq!(state().await, before);
    }
    sqlx::query("UPDATE workers SET stale_build=false WHERE id=$1")
        .bind(compatible)
        .execute(&app.pool)
        .await
        .unwrap();
    let command = p406::claim_design_render(&app, &second, compatible).await;
    assert_eq!(command["kind"], "design.render");
    let after = state().await;
    assert_eq!(after.2, "running");
    assert_eq!(after.3, before.3 + 1);
    assert_eq!(after.4, Some(compatible));
}

#[tokio::test]
async fn narrowed_worker_cannot_continue_design_lease() {
    check_worker_scope(true).await;
}

async fn check_worker_scope(narrow_after_claim: bool) {
    let Some(db) = support::db::migrated_test_db_or_skip("design_team_worker").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, session, ..) =
        p406::seed_design_project(&app).await;
    for kind in ["design.generate", "design.render"] {
        let created = p406::create_study(&app, &session, project, kind, Some("Test design")).await;
        let study = Uuid::parse_str(created.body["id"].as_str().unwrap()).unwrap();
        if kind == "design.render" {
            let plan = p406::render_request(
                vec![p406::sample_variant("desktop", "Desktop", 1440, 900)],
                "dev",
            );
            let response = p406::request_render(
                &app,
                session.mutation_headers(),
                project,
                study,
                &plan,
                Some("design-team-render"),
            )
            .await;
            assert_eq!(response.status, StatusCode::OK);
        } else {
            SupervisorService::new(app.pool.clone())
                .tick(OffsetDateTime::now_utc())
                .await
                .unwrap();
        }
        let token = p406::create_agent_token(
            &app.pool,
            manager,
            project,
            &[
                "worker:register",
                "worker:claim",
                "worker:lease",
                "worker:events",
                "worker:result",
            ],
        )
        .await;
        let registration = send_json(&app, Method::POST, "/api/v1/worker/register", worker_headers(&token),
            Some(&json!({
                "protocol_version":1,"name":format!("scope-{}",Uuid::now_v7()),"version":"0.1.0","build_commit":"abc1234",
                "os":"linux","arch":"x86_64","capacity":{"slots":1,"labels":["test"]},
                "capabilities":{"command_kinds":["design.generate","design.render"],"sandboxes":["process"],
                "opencode":{"version":"unknown"},"renderers":[{"name":"static-html","adapter_version":"0.1.0","protocol_versions":[1]}]}
            }))).await;
        assert_eq!(registration.status, StatusCode::OK, "{}", registration.text);
        let worker = Uuid::parse_str(registration.body["worker_id"].as_str().unwrap()).unwrap();
        let narrow = || async {
            let changed = sqlx::query(
                "INSERT INTO agent_token_teams(token_id,team_id,created_at)
                SELECT a.id,t.id,now() FROM agent_tokens a CROSS JOIN teams t
                WHERE a.worker_id=$1 AND t.project_id=$2 AND t.is_default",
            )
            .bind(worker)
            .bind(project)
            .execute(&app.pool)
            .await
            .unwrap();
            assert_eq!(changed.rows_affected(), 1);
        };
        if !narrow_after_claim {
            narrow().await;
        }
        let (origin, server) = loopback(&app).await;
        let claim = reqwest::Client::builder().no_proxy().build().unwrap()
            .post(format!("{origin}/api/v1/worker/claim")).headers(worker_headers(&token))
            .json(&json!({"worker_id":worker,"available_slots":1,"supported_kinds":[kind],"wait_ms":0}))
            .send().await.unwrap();
        server.abort();
        if !narrow_after_claim {
            assert_eq!(claim.status(), StatusCode::NO_CONTENT, "{kind}");
            let read = send_json(
                &app,
                Method::GET,
                &study_child_url(project, study, "/generations"),
                session.read_headers(),
                None,
            )
            .await;
            if kind == "design.generate" {
                assert_eq!(
                    read.body["items"][0]["metadata"]["availability"],
                    json!({"generation":"no_generation_worker","static_html_renderer":false})
                );
            }
            continue;
        }
        assert_eq!(claim.status(), StatusCode::OK, "{kind}");
        let body: serde_json::Value = claim.json().await.unwrap();
        let cmd = &body["command"];
        assert_eq!(cmd["kind"], kind);
        let id = cmd["command_id"].as_str().unwrap();
        let lease = cmd["lease_id"].as_str().unwrap();
        let secret = cmd["lease_token"].as_str().unwrap();
        narrow().await;
        let extend = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/worker/leases/{lease}/heartbeat"),
            worker_headers(&token),
            Some(&json!({"worker_id":worker,"lease_token":secret,"extend_ms":60000})),
        )
        .await;
        assert_eq!(extend.status, StatusCode::NOT_FOUND);
        let events = p406::send_command_events(&app, &token, worker, id, lease, secret).await;
        assert_eq!(events.status, StatusCode::NOT_FOUND);
        let (mime, bytes) = p207::multipart_request_body(&[
            p207::file_part(
                "file",
                Some("preview.html"),
                Some("text/html"),
                b"<h1>Test</h1>",
            ),
            p207::text_part("kind", "preview_html"),
            p207::text_part("command_id", id),
            p207::text_part("lease_id", lease),
            p207::text_part("lease_token", secret),
        ]);
        let mut headers = worker_headers(&token);
        headers.insert(header::CONTENT_TYPE, mime.parse().unwrap());
        let upload = p207::send(
            &app,
            Method::POST,
            "/api/v1/worker/artifacts",
            headers,
            Some(bytes),
        )
        .await;
        assert_eq!(upload.status, StatusCode::NOT_FOUND);
        let result = p406::send_command_result(&app,&token,worker,cmd,"failed",None,
            Some(json!({"code":"timeout","classification":"infrastructure","retryable":true,"message":"Timeout"}))).await;
        assert_eq!(result.status, StatusCode::NOT_FOUND);
        let active: bool = sqlx::query_scalar(
            "SELECT status IN ('claimed','running') FROM worker_commands WHERE id=$1",
        )
        .bind(Uuid::parse_str(id).unwrap())
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert!(active);
    }
}
