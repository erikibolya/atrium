//! Manual render and preview recovery through the real static-html subprocess and worker.
use super::*;
use atrium_contracts::renderer::RENDER_PREVIEW_CSP;
use atrium_renderer::sandbox::SANDBOX_MODE_ENV;
use atrium_worker::renderer::{RendererDispatchHandler, STATIC_HTML_BIN_ENV};
use p3_04_support::Session;
use serde_json::Value;
use support::db::TestDatabase;

const EMAIL: &str = "render@at-s02-e2e.test";
const OUTSIDER: &str = "outside-render@at-s02-e2e.test";
const HTML: &str = r#"<html><head><link rel="stylesheet" href="style.css"></head><body><h1>Studio publication 482</h1></body></html>"#;
const CSS: &str = "h1{margin-left: 37px;}";
const ASSETS: [(&str, &str, &str); 3] = [
    ("index.html", "text/html", HTML),
    ("style.css", "text/css", CSS),
    ("README.md", "text/plain", "initial\n"), // WorkerFixture's original commit
];

// Cargo only provides CARGO_BIN_EXE_* for binaries in the package under test.
// Ask Cargo for this checkout's adapter, including when running just this test target.
fn static_html() -> PathBuf {
    let output = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "build",
            "--offline",
            "--locked",
            "-p",
            "atrium-renderer",
            "--bin",
            "atrium-renderer-static-html",
            "--message-format=json-render-diagnostics",
        ])
        .stderr(Stdio::inherit())
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .find_map(|line| {
            let message: Value = serde_json::from_str(line).ok()?;
            if message["target"]["name"] == "atrium-renderer-static-html" {
                return message["executable"].as_str().map(PathBuf::from);
            }
            None
        })
        .expect("static-html executable")
}

fn commit_source(fixture: &WorkerFixture, project: Uuid) -> String {
    let repo = fixture.repo_root.join(project.to_string());
    fs::write(repo.join("index.html"), format!("<!doctype html>{HTML}")).unwrap();
    fs::write(repo.join("style.css"), CSS).unwrap();
    let git =
        |args: &[&str]| fixture_git_output(&repo, args, &fixture.root.join("h"), &fixture.tmp_root);
    git(&["add", "index.html", "style.css"]);
    git(&["commit", "-m", "Publish studio fixture"]);
    String::from_utf8(git(&["rev-parse", "HEAD"]))
        .unwrap()
        .trim()
        .to_owned()
}

fn render_runtime(config: WorkerConfig, adapter: &Path) -> WorkerRuntime {
    let handler = RendererDispatchHandler::from_lookup(
        &config,
        Arc::new(AtriumExecutor::default()),
        Arc::new(HttpRenderArtifactUploader::from_config(&config).unwrap()),
        |name| match name {
            STATIC_HTML_BIN_ENV => Some(cli_path(adapter)),
            SANDBOX_MODE_ENV => Some("process".into()),
            _ => None,
        },
    )
    .unwrap();
    let renderers = handler.registrations();
    assert_eq!(renderers.len(), 1);
    let modes = handler.sandbox_modes();
    WorkerRuntime::new(config, Arc::new(handler))
        .unwrap()
        .with_command_kinds(vec![CommandKind::DesignRender])
        .with_renderers(renderers)
        .with_sandbox_modes(modes)
}

// Deliver the exact worker request twice, through the same auth and lease checks.
// Count acknowledgements in the test task too: a panic on a connection alone
// would not fail the test once the first delivery had committed.
fn replay_completions(app: &TestApp, accepted: Arc<AtomicUsize>) -> axum::Router {
    use axum::body::{Body, to_bytes};
    use axum::extract::Request;
    use axum::middleware::{Next, from_fn};

    app.router
        .clone()
        .layer(from_fn(move |request: Request, next: Next| {
            let accepted = accepted.clone();
            async move {
                let path = request.uri().path();
                if !path.starts_with("/api/v1/worker/commands/") || !path.ends_with("/result") {
                    return next.run(request).await;
                }
                let (parts, body) = request.into_parts();
                let bytes = to_bytes(body, 1024 * 1024).await.unwrap();
                let first = next
                    .clone()
                    .run(Request::from_parts(
                        parts.clone(),
                        Body::from(bytes.clone()),
                    ))
                    .await;
                let second = next
                    .run(Request::from_parts(parts, Body::from(bytes)))
                    .await;
                let replay = "x-atrium-idempotent-replay";
                assert_eq!(first.status(), StatusCode::OK);
                assert!(!first.headers().contains_key(replay));
                assert_eq!(second.status(), StatusCode::OK);
                assert_eq!(second.headers()[replay], "true");
                accepted.fetch_add(1, Ordering::SeqCst);
                first
            }
        }))
}

async fn post(app: &TestApp, session: &Session, route: &str, body: &Value, key: &str) -> Value {
    let mut headers = session.mutation_headers();
    headers.insert("idempotency-key", key.parse().unwrap());
    let response = send_json(app, Method::POST, route, headers, Some(body)).await;
    assert_eq!(
        response.status,
        StatusCode::OK,
        "{route}: {}",
        response.text
    );
    response.body
}

async fn published(pool: &PgPool, job: Uuid, prefix: &str, keys: &[&str]) {
    let row = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let row = sqlx::query(
                "SELECT j.state, j.failure_code, j.failure_message, j.output_prefix, j.result_manifest,
                   j.task_attempts, j.infrastructure_attempts, c.status, c.result, c.payload,
                   (SELECT jsonb_agg(jsonb_build_array(a.filename,a.kind,a.mime,a.size_bytes))
                    FROM artifacts a WHERE a.worker_command_id=c.id) uploads
                 FROM design_render_jobs j JOIN worker_commands c ON c.id=j.command_id
                 WHERE j.id=$1 AND c.kind='design.render'"
            ).bind(job).fetch_one(pool).await.unwrap();
            if !matches!(row.get::<&str,_>("state"), "queued" | "running") {
                return row;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }).await.expect("worker did not publish the render");
    let uploads = row.get::<Option<Value>, _>("uploads");
    assert_eq!(
        row.get::<&str, _>("state"),
        "succeeded",
        "{:?} {:?} {uploads:?}",
        row.get::<Option<String>, _>("failure_code"),
        row.get::<Option<String>, _>("failure_message")
    );
    assert_eq!(row.get::<&str, _>("status"), "completed");
    assert_eq!(row.get::<i32, _>("task_attempts"), 0);
    assert_eq!(row.get::<i32, _>("infrastructure_attempts"), 0);
    assert_eq!(row.get::<&str, _>("output_prefix"), prefix);
    let payload: Value = row.get("payload");
    assert_eq!(payload["output_prefix"], prefix);
    let result: Value = row.get("result");
    assert_eq!(result["status"], "succeeded");
    let manifest: Value = row.get("result_manifest");
    assert_eq!(result["result"]["manifest"], manifest);
    assert_eq!(manifest["request_id"], payload["request_id"]);
    assert_eq!(result["artifacts"], result["result"]["artifacts"]);
    let refs = result["artifacts"].as_array().unwrap();
    let files = manifest["artifacts"].as_array().unwrap();
    assert_eq!(manifest["variants"].as_array().unwrap().len(), keys.len());
    assert_eq!(refs.len(), keys.len() * ASSETS.len());
    assert_eq!(files.len(), refs.len());
    assert_eq!(uploads.unwrap().as_array().unwrap().len(), refs.len());
    for key in keys {
        for (name, mime, content) in ASSETS {
            let path = format!("variants/{key}/{name}");
            let file = files
                .iter()
                .find(|f| f["path"] == path)
                .expect("manifest file");
            assert_eq!(file["mime"], mime, "{path}");
            assert_eq!(file["size_bytes"], content.len(), "{path}");
            assert_eq!(
                file["sha256"],
                atrium_core::renderer::sha256_wire(content.as_bytes()),
                "{path}"
            );
            let reference = refs
                .iter()
                .find(|f| f["path"] == path)
                .expect("relative worker reference");
            for field in ["kind", "mime", "size_bytes", "sha256"] {
                assert_eq!(reference[field], file[field], "{path} {field}");
            }
        }
    }
}

async fn previews(app: &TestApp, session: &Session, outsider: &Session, study: &str) -> Vec<Value> {
    let response = send_json(
        app,
        Method::GET,
        &format!("{study}/variants"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let mut variants = response.body["items"].as_array().unwrap().clone();
    variants.sort_by_key(|v| v["variant_key"].to_string());
    assert_eq!(variants.len(), 2);
    for (variant, key) in variants.iter().zip(["desktop", "mobile"]) {
        assert_eq!(variant["variant_key"], key);
        assert_eq!(variant["state"], "ready");
        let id = variant["id"].as_str().unwrap();
        let response = p3_04_support::send(
            app,
            Method::GET,
            &format!("/api/v1/design/variants/{id}/preview"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(
            response.header("content-security-policy"),
            Some(RENDER_PREVIEW_CSP)
        );
        assert_eq!(response.header("x-atrium-preview-state"), Some("available"));
        assert_eq!(response.header("x-content-type-options"), Some("nosniff"));
        assert!(response.text.contains("Studio publication 482"));
        let artifacts = variant["metadata"]["artifacts"].as_array().unwrap();
        assert_eq!(artifacts.len(), ASSETS.len());
        for (name, mime, content) in ASSETS {
            let path = format!("variants/{key}/{name}");
            let artifact = artifacts.iter().find(|a| a["path"] == path).unwrap();
            let file = artifact["artifact_id"].as_str().unwrap();
            if name == "index.html" {
                assert_eq!(variant["preview_artifact_id"], file);
            }
            assert_eq!(artifact["mime"], mime);
            let url = format!("/api/v1/artifacts/{file}");
            let anonymous =
                p3_04_support::send(app, Method::GET, &url, axum::http::HeaderMap::new(), None)
                    .await;
            anonymous.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
            let denied =
                p3_04_support::send(app, Method::GET, &url, outsider.read_headers(), None).await;
            denied.assert_error(StatusCode::NOT_FOUND, "not_found");
            let download =
                p3_04_support::send(app, Method::GET, &url, session.read_headers(), None).await;
            assert_eq!(download.status, StatusCode::OK);
            assert_eq!(download.header("content-type"), Some(mime));
            assert_eq!(download.header("x-content-type-options"), Some("nosniff"));
            assert_eq!(
                download.header("content-security-policy"),
                Some("default-src 'none'; sandbox")
            );
            assert_eq!(download.text, content);
            assert_eq!(
                artifact["sha256"],
                atrium_core::renderer::sha256_wire(content.as_bytes())
            );
            assert_eq!(artifact["size_bytes"], content.len());
        }
    }
    variants
}

async fn exercise(
    app: &TestApp,
    session: &Session,
    outsider: &Session,
    project: Uuid,
    commit: &str,
    custom: bool,
) -> (String, Vec<Value>) {
    let base = format!("/api/v1/projects/{project}/design");
    let created = post(app, session, &format!("{base}/studies"),
        &json!({"title":"Static checkout", "brief":"Review a checkout layout on desktop and mobile."}),
        &Uuid::now_v7().to_string()).await;
    let id = created["id"].as_str().unwrap();
    let study = format!("{base}/studies/{id}");
    let mut body = json!({
        "adapter":"static-html","source_commit":commit,
        "adapter_config":{"entry":"index.html","styles":"built"},
        "variants":[
            {"id":"desktop","name":"Desktop","viewport":{"width":1440,"height":900,"device_scale_factor":1.0}},
            {"id":"mobile","name":"Mobile","viewport":{"width":390,"height":844,"device_scale_factor":1.0}}
        ]
    });
    if custom {
        body["output_prefix"] = json!("out");
    }
    let route = format!("{study}/renders");
    let key = format!("render-{id}");
    let render = post(app, session, &route, &body, &key).await;
    assert_eq!(render["replayed"], false);
    let job = &render["job"];
    let prefix = if custom {
        "out".to_owned()
    } else {
        format!("design/{id}/{}", job["round_id"].as_str().unwrap())
    };
    published(
        &app.pool,
        serde_json::from_value(job["id"].clone()).unwrap(),
        &prefix,
        &["desktop", "mobile"],
    )
    .await;
    let replay = post(app, session, &route, &body, &key).await;
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["job"]["id"], job["id"]);
    assert_eq!(replay["study"]["state"], "variants_ready");
    let before = previews(app, session, outsider, &study).await;
    let desktop = before[0]["id"].as_str().unwrap();
    let route = format!("{base}/variants/{desktop}/rebuild");
    let key = format!("rebuild-{desktop}");
    let rebuilt = post(app, session, &route, &json!({}), &key).await;
    assert_eq!(rebuilt["replayed"], false);
    assert_eq!(rebuilt["job"]["state"], "queued", "{rebuilt}");
    let render_id = serde_json::from_value(rebuilt["job"]["design_render_job_id"].clone()).unwrap();
    published(&app.pool, render_id, &prefix, &["desktop"]).await;
    let replay = post(app, session, &route, &json!({}), &key).await;
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["job"]["id"], rebuilt["job"]["id"]);
    assert_eq!(replay["job"]["state"], "succeeded");
    let after = previews(app, session, outsider, &study).await;
    assert_eq!(after[0]["id"], desktop);
    assert_ne!(
        after[0]["preview_artifact_id"],
        before[0]["preview_artifact_id"]
    );
    assert_eq!(
        after[0]["metadata"]["rebuilt_from"]["preview_artifact_id"],
        before[0]["preview_artifact_id"]
    );
    assert_eq!(after[1], before[1]);
    (study, after)
}

#[tokio::test]
async fn static_html_publishes_and_rebuilds_both_prefixes_across_restart() {
    let db = TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL required");
    let adapter = static_html();
    let mut app = TestApp::new(&db);
    let pool = db.pool();
    let owner = seed_account(pool, EMAIL, "member").await;
    seed_account(pool, OUTSIDER, "member").await;
    let project = seed_project(pool, "studio-render", owner).await;
    add_membership(pool, project, owner, "manager", owner).await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let fixture = WorkerFixture::new(project, &token);
    let commit = commit_source(&fixture, project);
    let accepted = Arc::new(AtomicUsize::new(0));
    let server = LiveServer::spawn(replay_completions(&app, accepted.clone())).await;
    let runtime = render_runtime(
        fixture.config_with_lease_ttl(&server.url, "60000"),
        &adapter,
    );
    let stop = Cancellation::new();
    let shutdown = stop.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(shutdown).await });
    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    let session = login(&app, EMAIL).await;
    let outsider = login(&app, OUTSIDER).await;
    let mut saved = Vec::new();
    for custom in [false, true] {
        saved.push(exercise(&app, &session, &outsider, project, &commit, custom).await);
    }
    stop.cancel(CommandCancelReason::Shutdown);
    tokio::time::timeout(Duration::from_secs(10), worker)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    drop(server);
    drop(fixture);
    assert_eq!(accepted.load(Ordering::SeqCst), 4);
    let counts: (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM design_render_jobs), (SELECT count(*) FROM preview_rebuild_jobs),
         (SELECT count(*) FROM worker_commands WHERE kind='design.render'), (SELECT count(*) FROM artifacts),
         (SELECT count(*) FROM design_variants)"
    ).fetch_one(pool).await.unwrap();
    assert_eq!(counts, (4, 2, 4, 18, 4));
    // Reopen the same durable files with fresh server state and a new login.
    let mut restarted = TestApp::new(&db);
    std::mem::swap(&mut app.artifact_root, &mut restarted.artifact_root);
    restarted.state =
        restarted
            .state
            .clone()
            .with_artifact_store(atrium_server::artifacts::ArtifactStore::new(
                atrium_server::artifacts::ArtifactConfig::new(
                    restarted.artifact_root.clone(),
                    1024 * 1024,
                ),
            ));
    restarted.router = atrium_server::build_router(restarted.state.clone());
    drop(app);
    let session = login(&restarted, EMAIL).await;
    let outsider = login(&restarted, OUTSIDER).await;
    for (study, expected) in saved {
        assert_eq!(
            previews(&restarted, &session, &outsider, &study).await,
            expected
        );
    }
    db.cleanup().await.unwrap();
}
