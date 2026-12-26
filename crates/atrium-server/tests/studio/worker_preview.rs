//! A live worker, git worktree, multipart artifact store and authenticated preview server.
//! Only the model response is scripted. No provider, external repository or desktop profile.
use super::*;
use atrium_worker::renderer::upload::HttpRenderArtifactUploader;
use axum::http::StatusCode;

fn concepts(revision: u32) -> FakeScript {
    let mut script =
        FakeScript::success("Prepared three independent layouts.").with_usage(23, 7, 45);
    for (key, title, size) in [
        ("concept_a", "Compact order", 31),
        ("concept_b", "Guided checkout", 36),
        ("concept_c", "Order summary", 41),
    ] {
        let path = format!("design-variants/{key}");
        let html = format!(
            "<!doctype html><html><head><link rel=\"stylesheet\" href=\"styles.css\"></head>\
             <body><main><p>CHECKOUT / {revision}</p><h1>{title}</h1>\
             <p>Two items in your basket</p><button>Continue to shipping</button></main>\
             <script>window.unsafePreview=true</script></body></html>"
        );
        let css = format!(
            "body {{ font-family: sans-serif; padding: 3rem }} main {{ max-width: 32rem }} \
             main > h1 {{ font-size: {size}px }} main>button {{ padding: 1rem 2rem; border-radius: 8px }}"
        );
        script = script
            .with_file_edit(format!("{path}/index.html"), html)
            .with_file_edit(format!("{path}/styles.css"), css);
    }
    script
}

async fn completed_job(pool: &PgPool, job: Uuid) {
    let result = tokio::time::timeout(Duration::from_secs(60), async {
        loop {
            let (state, code, message): (String, Option<String>, Option<String>) = sqlx::query_as(
                "SELECT state, failure_code, failure_message FROM design_generation_jobs WHERE id=$1",
            )
            .bind(job)
            .fetch_one(pool)
            .await
            .unwrap();
            if !matches!(state.as_str(), "queued" | "running") {
                let uploads: Vec<(String, String, i64, String)> = sqlx::query_as(
                    "SELECT a.filename, a.mime, a.size_bytes, left(a.sha256, 16) \
                     FROM artifacts a JOIN design_generation_jobs j ON j.command_id=a.worker_command_id \
                     WHERE j.id=$1 AND a.deleted_at IS NULL ORDER BY a.filename, a.size_bytes",
                ).bind(job).fetch_all(pool).await.unwrap();
                assert_eq!(uploads.len(), 6, "{code:?} {message:?}: {uploads:?}");
                for (name, mime, _, _) in &uploads {
                    let expected = match name.as_str() {
                        "index.html" => "text/html",
                        "styles.css" => "text/css",
                        _ => panic!("unexpected worker file: {name}"),
                    };
                    assert_eq!(mime, expected, "{uploads:?}");
                }
                assert_eq!(state, "succeeded", "{code:?} {message:?}");
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }).await;
    result.expect("worker did not finish and persist generation");
}

fn studio_runtime(
    fixture: &WorkerFixture,
    server: &LiveServer,
    fake: &Arc<FakeRuntime>,
) -> WorkerRuntime {
    let config = fixture.config_with_lease_ttl(&server.url, "60000");
    let handler = DesignGenerationHandler::with_runtime(
        Arc::new(AtriumExecutor::with_runtime(fake.clone())),
        fake.clone(),
        Arc::new(HttpRenderArtifactUploader::from_config(&config).unwrap()),
    );
    WorkerRuntime::new(config, Arc::new(handler))
        .unwrap()
        .with_command_kinds(vec![CommandKind::DesignGenerate])
}

#[tokio::test]
async fn studio_designer_override_reaches_the_runtime_and_missing_model_stops_before_prompt() {
    for available in [true, false] {
        let Some(db) = migrated_test_db_or_skip("studio_designer_override").await else {
            return;
        };
        let app = TestApp::new(&db);
        let pool = db.pool();
        let (owner, project, job) =
            seed_design_generation_for_worker(pool, &app, "designer-model").await;
        let model = "example/studio#high";
        assert_eq!(sqlx::query("UPDATE roles SET model=$1 WHERE project_id=$2 AND key='designer' AND team_id IS NULL")
            .bind(model).bind(project).execute(pool).await.unwrap().rows_affected(), 1);
        let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
        let server = LiveServer::spawn(app.router.clone()).await;
        let fixture = WorkerFixture::new(project, &token);
        let mut script =
            concepts(1).with_available_models([if available { model } else { "example/other" }]);
        script.model = Some(model.to_owned());
        let fake = Arc::new(FakeRuntime::new(script));
        let runtime = studio_runtime(&fixture, &server, &fake);
        let stop = Cancellation::new();
        let shutdown = stop.clone();
        let worker = tokio::spawn(async move { runtime.run_with_shutdown(shutdown).await });
        wait_for_worker_registration(pool, Duration::from_secs(10)).await;
        SupervisorService::new(pool.clone())
            .tick(OffsetDateTime::now_utc())
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(60), async {
            loop {
                let state: String =
                    sqlx::query_scalar("SELECT state FROM design_generation_jobs WHERE id=$1")
                        .bind(job)
                        .fetch_one(pool)
                        .await
                        .unwrap();
                if !matches!(state.as_str(), "queued" | "running") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .unwrap();
        stop.cancel(CommandCancelReason::Shutdown);
        worker.await.unwrap().unwrap();
        let pinned: Option<String> = sqlx::query_scalar(
            "SELECT c.payload->>'model' FROM design_generation_jobs j JOIN worker_commands c ON c.id=j.command_id WHERE j.id=$1")
            .bind(job).fetch_one(pool).await.unwrap();
        assert_eq!(pinned.as_deref(), Some(model));
        if available {
            assert_eq!(fake.recorded().sessions[0].model.as_deref(), Some(model));
            completed_job(pool, job).await;
        } else {
            assert!(fake.recorded().sessions.is_empty() && fake.recorded().prompts.is_empty());
            SupervisorService::new(pool.clone())
                .tick(OffsetDateTime::now_utc())
                .await
                .unwrap();
            let persisted: (String, String, String, bool, i32, i32, i64, String) = sqlx::query_as(
                "SELECT state, failure_class, failure_code, retryable, task_attempts, infrastructure_attempts,
                 (SELECT count(*) FROM spend_ledger WHERE project_id=j.project_id),
                 (SELECT status FROM budget_reservations WHERE design_generation_job_id=j.id)
                 FROM design_generation_jobs j WHERE j.id=$1").bind(job).fetch_one(pool).await.unwrap();
            assert_eq!(
                persisted,
                (
                    "failed".into(),
                    "configuration".into(),
                    "model_unavailable".into(),
                    false,
                    0,
                    0,
                    0,
                    "released".into()
                )
            );
        }
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn studio_worker_uploads_sanitized_relative_assets_and_preserves_three_previews_on_reload() {
    let Some(db) = migrated_test_db_or_skip("studio_worker_live").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, job) =
        seed_design_generation_for_worker(pool, &app, "studio-worker").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![concepts(1)]));
    let runtime = studio_runtime(&fixture, &server, &fake);
    let stop = Cancellation::new();
    let shutdown = stop.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(shutdown).await });
    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .unwrap();
    completed_job(pool, job).await;
    stop.cancel(CommandCancelReason::Shutdown);
    tokio::time::timeout(Duration::from_secs(10), worker)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(fake.recorded().sessions.len(), 1);
    let (study, branch, commit): (Uuid, String, String) = sqlx::query_as(
        "SELECT study_id, isolated_ref, isolated_commit FROM design_generation_jobs WHERE id=$1",
    )
    .bind(job)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_ne!(branch, "dev");
    let repo = fixture.repo_root.join(project.to_string());
    let head = Command::new("git")
        .args(["rev-parse", "dev"])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert!(head.status.success());
    assert_ne!(String::from_utf8(head.stdout).unwrap().trim(), commit);
    let merges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id=$1 AND kind='merge_run'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(merges, 0);
    let route = format!(
        "{}/api/v1/projects/{project}/design/studies/{study}",
        server.url
    );
    let mut original = Vec::new();
    for reload in [false, true] {
        let session = login(&app, "studio-worker@at-s02-e2e.test").await;
        let http = reqwest::Client::new();
        let get = |url: String| http.get(url).headers(session.read_headers());
        let detail = get(route.clone())
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap();
        assert_eq!(detail["state"], "variants_ready");
        let variants = get(format!("{route}/variants"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap();
        let items = variants["items"].as_array().unwrap();
        assert_eq!(items.len(), 3);
        let mut current = Vec::new();
        for variant in items {
            let id = variant["id"].as_str().unwrap();
            let url = format!("{}/api/v1/design/variants/{id}/preview", server.url);
            assert_eq!(
                http.get(&url).send().await.unwrap().status(),
                StatusCode::UNAUTHORIZED
            );
            let preview = get(url).send().await.unwrap().error_for_status().unwrap();
            assert_eq!(preview.headers()["x-atrium-preview-state"], "available");
            let html = preview.text().await.unwrap();
            assert!(
                html.contains("CHECKOUT / 1") && html.contains("styles.css"),
                "{html}"
            );
            assert!(!html.contains("<script") && !html.contains("unsafePreview"));
            let assets = variant["metadata"]["artifacts"].as_array().unwrap();
            let style = assets.iter().find(|item| item["role"] == "asset").unwrap();
            assert_eq!(style["mime"], "text/css");
            let style_id = style["artifact_id"].as_str().unwrap();
            let css_url = format!("{}/api/v1/artifacts/{style_id}/preview", server.url);
            assert_eq!(
                http.get(&css_url).send().await.unwrap().status(),
                StatusCode::UNAUTHORIZED
            );
            let css = get(css_url)
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();
            assert!(
                css.headers()["content-type"]
                    .to_str()
                    .unwrap()
                    .starts_with("text/css")
            );
            assert!(css.text().await.unwrap().contains("font-size"));
            current.push((id.to_owned(), html));
        }
        current.sort();
        if reload {
            assert_eq!(current, original);
        } else {
            original = current;
        }
    }
    assert_eq!(
        original
            .iter()
            .map(|(_, html)| html)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
    drop(server);
    db.cleanup().await.unwrap();
    match std::env::var("ATRIUM_STUDIO_BROWSER").as_deref() {
        Ok("1") => browser_scenario(false).await,
        Ok("capture") => browser_scenario(true).await,
        _ => {}
    }
}

// Exercise the real membership approval gate before giving the browser a session.
async fn capture_member(
    app: &TestApp,
    project: Uuid,
    manager_email: &str,
    owner: Uuid,
) -> p3_04_support::Session {
    let email = "capture-browser@atrium.test";
    let member = seed_account(&app.pool, email, "member").await;
    add_membership(&app.pool, project, member, "tester", owner).await;
    let manager = login(app, manager_email).await;
    let response = send_json(
        app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/memberships/{member}"),
        manager.mutation_headers(),
        Some(&json!({"role":"member","require_task_approval":true})),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.body["task_approver_id"], owner.to_string());
    login(app, email).await
}

async fn check_capture_result(pool: &PgPool, project: Uuid, owner: Uuid, fake: &FakeRuntime) {
    let counts: (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM visual_captures), (SELECT count(*) FROM tasks),
                (SELECT count(*) FROM design_studies), (SELECT count(*) FROM design_generation_jobs),
                (SELECT count(*) FROM design_variants WHERE state='ready'),
                (SELECT count(*) FROM worker_commands WHERE kind IN ('run_task','merge_run'))",
    ).fetch_one(pool).await.unwrap();
    assert_eq!(counts, (1, 1, 1, 1, 3, 0));
    let (capture, round, media): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "SELECT c.id, c.round_id, c.media_artifact_id FROM visual_captures c
         JOIN visual_task_links l ON l.capture_id=c.id AND l.kind='created_task' AND l.round_id<>c.round_id
         JOIN tasks t ON t.id=l.task_id AND t.project_id=c.project_id
         JOIN design_studies s ON s.source_capture_id=c.id AND s.source_round_id=c.round_id
         WHERE c.project_id=$1 AND t.status='backlog' AND t.pending_approver_id=$2
           AND s.project_id=c.project_id AND s.state='variants_ready' AND s.task_id IS NULL
           AND s.selected_variant_id IS NULL",
    ).bind(project).bind(owner).fetch_one(pool).await.unwrap();
    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), 1);
    assert_eq!(recorded.prompts.len(), 1);
    let prompt = &recorded.prompts[0];
    assert_eq!(
        prompt
            .matches("Align the heading with the order list")
            .count(),
        1
    );
    assert!(prompt.contains("Checkout layout"));
    for id in [capture, round, media] {
        assert!(!prompt.contains(&id.to_string()));
    }
    assert!(!prompt.contains("iVBORw0KGgo"));
}

// Only this test binary has the fixture routes, on a dedicated loopback address so local
// development sessions on localhost or 127.0.0.1 are never replaced.
async fn browser_scenario(capture: bool) {
    use axum::http::{HeaderMap, header};
    use axum::response::Html;
    use axum::routing::{get, post};
    let db = migrated_test_db_or_skip("studio_browser")
        .await
        .expect("PostgreSQL required");
    let pool = db.pool();
    let app = TestApp::new(&db);
    let email = "studio-browser@atrium.test";
    let owner = seed_account(pool, email, "member").await;
    let project = seed_project(pool, "studio-preview", owner).await;
    add_membership(pool, project, owner, "manager", owner).await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let session = if capture {
        capture_member(&app, project, email, owner).await
    } else {
        login(&app, email).await
    };
    let mut headers = HeaderMap::new();
    for pair in session.cookie.split("; ") {
        headers.append(
            header::SET_COOKIE,
            format!("{pair}; Path=/api; HttpOnly; SameSite=Strict; Max-Age=600")
                .parse()
                .unwrap(),
        );
    }
    headers.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/target/studio-test");
    let js = fs::read(dir.join("studio.js")).expect("build:studio-test");
    let css = fs::read(dir.join("studio.css")).expect("build:studio-test");
    let done = Arc::new(tokio::sync::Notify::new());
    let notify = Arc::clone(&done);
    let router = app.router.clone()
        .route("/", get(async move || (headers, Html(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Atrium Studio test</title>\
             <link rel=\"stylesheet\" href=\"/studio.css\"></head><body><div id=\"root\"></div>\
             <script type=\"module\" src=\"/studio.js\"></script></body></html>"
        ))))
        .route("/studio.js", get(async move || ([(header::CONTENT_TYPE, "text/javascript")], js)))
        .route("/studio.css", get(async move || ([(header::CONTENT_TYPE, "text/css")], css)))
        .route("/finish", post(async move |headers: HeaderMap| {
            if !headers.contains_key("x-studio-fixture") {
                return StatusCode::FORBIDDEN;
            }
            notify.notify_one();
            StatusCode::NO_CONTENT
        }));
    let listener = TcpListener::bind("127.0.0.87:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = LiveServer {
        url,
        handle: tokio::spawn(async move { axum::serve(listener, router).await.unwrap() }),
    };
    let fixture = WorkerFixture::new(project, &token);
    let scripts = if capture {
        vec![concepts(1)]
    } else {
        vec![
            FakeScript::success("Incomplete first draft").with_usage(10, 4, 7),
            concepts(1),
            concepts(2),
        ]
    };
    let fake = Arc::new(FakeRuntime::with_scripts(scripts));
    let runtime = studio_runtime(&fixture, &server, &fake);
    let stop = Cancellation::new();
    let shutdown = stop.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(shutdown).await });
    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    // In single-threaded libtest the test name is already on stdout without a newline.
    println!("\nSTUDIO_TEST_URL={}", server.url);
    let supervisor = SupervisorService::new(pool.clone());
    let mut ticks = tokio::time::interval(Duration::from_millis(500));
    tokio::time::timeout(Duration::from_secs(600), async {
        loop {
            tokio::select! {
                () = done.notified() => break,
                _ = ticks.tick() => supervisor.tick(OffsetDateTime::now_utc()).await.unwrap(),
            };
        }
    })
    .await
    .expect("studio browser did not complete");
    stop.cancel(CommandCancelReason::Shutdown);
    tokio::time::timeout(Duration::from_secs(10), worker)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    if capture {
        check_capture_result(pool, project, owner, &fake).await;
    } else {
        check_studio_result(pool, project, &fake).await;
    }
    drop(server);
    db.cleanup().await.unwrap();
}

async fn check_studio_result(pool: &PgPool, project: Uuid, fake: &FakeRuntime) {
    assert_eq!(fake.recorded().sessions.len(), 3);
    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM design_studies WHERE state='variants_ready'), \
         (SELECT count(*) FROM design_rounds), (SELECT count(*) FROM design_variants), \
         (SELECT count(*) FROM worker_commands WHERE kind='merge_run')",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(counts, (1, 2, 6, 0));
    let isolated: bool = sqlx::query_scalar(
        "SELECT pl.state='active' AND pl.only_generation_job_id IS NULL AND pl.only_task_id IS NULL \
            AND pl.generation_attempts_used IS NULL AND j.attempt=1 AND pl.deadline_at IS NOT NULL \
            AND EXISTS (SELECT FROM audit_events a WHERE a.project_id=pl.project_id AND a.action='loop.updated' \
                AND a.metadata->>'state'='paused' AND a.metadata->>'only_generation_job_id'=j.id::text \
                AND a.metadata->>'generation_attempts_used'='0' AND (a.metadata->>'revision')::bigint=pl.revision-1) \
            AND (SELECT count(*) FROM audit_events a WHERE a.project_id=pl.project_id AND a.action='loop.updated' \
                AND a.metadata->>'state'='active' AND a.metadata->>'previous_only_generation_job_id'=j.id::text)=1 \
            AND j.state='succeeded' AND s.generation_job_id=j.id AND s.selected_variant_id IS NULL \
            AND NOT EXISTS (SELECT FROM worker_commands WHERE kind='run_task') \
         FROM project_loops pl JOIN design_generation_jobs j ON j.project_id=pl.project_id \
            JOIN design_studies s ON j.study_id=s.id AND s.generation_job_id=j.id \
         WHERE pl.project_id=$1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(isolated);
}
