//! P7-02 static Ops UI serving tests: strict CSP/security headers, cache policy, SPA fallback,
//! path traversal/source-map/dotfile denial, safe errors, config override and auth gate behavior.

#![allow(clippy::too_many_lines)]

mod p7_02_support;
mod support;

use std::path::PathBuf;

use atrium_server::config::{DATABASE_URL_ENV, OPS_UI_DIR_ENV, ServerConfig, default_ops_ui_dir};
use atrium_server::ops_ui::OPS_UI_CSP;
use axum::http::{HeaderMap, Method, StatusCode};
use serde_json::json;

use p7_02_support::{
    TestApp, bearer_headers, create_agent_token_record, dt, login, seed_account, send, send_json,
};
use support::db::migrated_test_db_or_skip;

const NOW: &str = "2026-12-15T12:35:00.000Z";

fn write_ui_fixture(app: &TestApp) {
    std::fs::create_dir_all(app.ui_dir.join("assets")).expect("create assets");
    std::fs::write(
        app.ui_dir.join("index.html"),
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Atrium Ops</title><link rel=\"stylesheet\" href=\"/ops/assets/index-abc123.css\"></head><body><div id=\"root\"></div><script type=\"module\" src=\"/ops/assets/index-abc123.js\"></script></body></html>",
    )
    .expect("write index");
    std::fs::write(
        app.ui_dir.join("assets/index-abc123.js"),
        "console.log('ops-shell');",
    )
    .expect("write js");
    std::fs::write(
        app.ui_dir.join("assets/index-abc123.css"),
        "body{color:var(--atrium-text-primary)}",
    )
    .expect("write css");
    std::fs::write(
        app.ui_dir.join("assets/index-abc123.js.map"),
        "{\"sources\":[\"src/main.tsx\"]}",
    )
    .expect("write map");
    std::fs::write(app.ui_dir.join(".env"), "DATABASE_URL=postgres://secret")
        .expect("write dotenv");
    std::fs::write(
        app.ui_dir.join("favicon.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
    )
    .expect("write favicon");
    let parent = app.ui_dir.parent().expect("ui parent").to_path_buf();
    let canary = parent.join(format!(
        "p702-secret-canary-{}.txt",
        app.ui_dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("x")
    ));
    std::fs::write(&canary, "P702_TRAVERSAL_CANARY_SECRET").expect("write canary");
}

fn cleanup_canary(app: &TestApp) {
    if let Some(file_name) = app.ui_dir.file_name().and_then(|name| name.to_str()) {
        let canary = app
            .ui_dir
            .parent()
            .map(|parent| parent.join(format!("p702-secret-canary-{file_name}.txt")));
        if let Some(path) = canary {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn assert_security_headers(response: &p7_02_support::TestResponse, expect_no_store: bool) {
    assert_eq!(
        response.header("content-security-policy"),
        Some(OPS_UI_CSP),
        "missing/incorrect CSP"
    );
    let csp = response.header("content-security-policy").expect("csp");
    for directive in [
        "default-src 'self'",
        "script-src 'self'",
        "style-src 'self'",
        "connect-src 'self'",
        "frame-ancestors 'none'",
        "base-uri 'none'",
        "form-action 'self'",
        "object-src 'none'",
    ] {
        assert!(csp.contains(directive), "CSP missing {directive}: {csp}");
    }
    assert!(!csp.contains("unsafe-inline"));
    assert!(!csp.contains("unsafe-eval"));
    assert_eq!(response.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(response.header("x-frame-options"), Some("DENY"));
    assert_eq!(response.header("referrer-policy"), Some("no-referrer"));
    assert_eq!(
        response.header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    assert_eq!(
        response.header("cross-origin-opener-policy"),
        Some("same-origin")
    );
    assert!(response.header("permissions-policy").is_some());
    if expect_no_store {
        assert_eq!(response.header("cache-control"), Some("no-store"));
    }
}

#[test]
fn ops_ui_dir_config_defaults_and_env_override() {
    let config = ServerConfig::from_lookup(|name| {
        (name == DATABASE_URL_ENV)
            .then(|| "postgres://atrium:atrium@localhost:5432/test".to_owned())
    })
    .expect("config");
    assert_eq!(config.ops_ui_dir(), default_ops_ui_dir().as_path());
    assert!(
        config
            .ops_ui_dir()
            .ends_with(PathBuf::from("apps").join("ops").join("dist"))
    );
    assert!(
        !config
            .ops_ui_dir()
            .to_string_lossy()
            .contains("TEST_SECRET")
    );

    let override_dir = "C:/temp/atrium-ops-ui-test-dir";
    let overridden = ServerConfig::from_lookup(|name| match name {
        DATABASE_URL_ENV => Some("postgres://atrium:atrium@localhost:5432/test".to_owned()),
        OPS_UI_DIR_ENV => Some(override_dir.to_owned()),
        _ => None,
    })
    .expect("config");
    assert_eq!(
        overridden.ops_ui_dir(),
        PathBuf::from(override_dir).as_path()
    );
}

#[tokio::test]
async fn signed_desktop_channel_returns_current_manifest_and_signature_without_spa_fallback() {
    let Some(db) = migrated_test_db_or_skip("ops_desktop_channel").await else {
        return;
    };
    let app = TestApp::new(&db, dt(NOW), None);
    std::fs::write(app.ui_dir.join("index.html"), "<html>Ops</html>").unwrap();
    let dir = app.ui_dir.join("updates");
    for channel in ["dev", "linux-x86_64/dev"] {
        std::fs::create_dir_all(dir.join(channel)).unwrap();
    }
    for (name, data, mime) in [
        (
            "dev/latest.json",
            r#"{"version":"0.1.3"}"#,
            "application/json",
        ),
        (
            "dev/latest.json.sig",
            "signature",
            "application/octet-stream",
        ),
        (
            "dev/Atrium_0.1.3_x64-setup.exe",
            "windows",
            "application/octet-stream",
        ),
        (
            "linux-x86_64/dev/latest.json",
            r#"{"version":"0.1.7"}"#,
            "application/json",
        ),
        (
            "linux-x86_64/dev/latest.json.sig",
            "linux signature",
            "application/octet-stream",
        ),
        (
            "linux-x86_64/dev/Atrium_0.1.7_linux-x86_64.bin",
            "\x7fELF",
            "application/octet-stream",
        ),
        (
            "linux-x86_64/dev/Atrium_0.1.7_linux-x86_64.bin.sig",
            "payload signature",
            "application/octet-stream",
        ),
        (
            "linux-x86_64/dev/SHA256SUMS.txt",
            "checksums",
            "text/plain; charset=utf-8",
        ),
    ] {
        std::fs::write(dir.join(name), data).unwrap();
        let response = send(
            &app,
            Method::GET,
            &format!("/ops/updates/{name}"),
            HeaderMap::new(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(response.text, data);
        assert_eq!(response.header("content-type"), Some(mime));
        assert_security_headers(&response, true);
    }
    for path in [
        "/ops/updates/stable/latest.json",
        "/ops/updates/dev/latest",
        "/ops/updates/dev/.staging/latest.json",
        "/ops/updates/dev/Atrium_0.1.7_linux-x86_64.bin",
        "/ops/updates/linux-x86_64/dev/Atrium_0.1.3_x64-setup.exe",
        "/ops/updates/linux-x86_64/dev/.staging/latest.json",
        "/ops/updates/linux-x86_64/stable/latest.json",
    ] {
        let response = send(&app, Method::GET, path, HeaderMap::new(), None).await;
        assert_eq!(response.status, StatusCode::NOT_FOUND);
        assert!(!response.text.contains("<html>Ops"));
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn ops_ui_static_serving_csp_cache_fallback_traversal_and_safe_errors() {
    let Some(db) = migrated_test_db_or_skip(
        "ops_ui_static_serving_csp_cache_fallback_traversal_and_safe_errors",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, dt(NOW), None);
    write_ui_fixture(&app);
    let pool = db.pool();
    let owner = seed_account(pool, "owner@p702ui.test", "owner").await;
    let member = seed_account(pool, "member@p702ui.test", "member").await;
    let agent_token = create_agent_token_record(
        pool,
        owner,
        &[],
        &["worker:claim"],
        "p702 ui agent token",
        None,
        None,
        None,
        dt(NOW),
    )
    .await;
    let _ = member;
    let ui_root = app.ui_dir.to_string_lossy().into_owned();

    // Unauthenticated shell loads at /ops and /ops/ with strict headers and no-store HTML.
    for path in ["/ops", "/ops/"] {
        let response = send(&app, Method::GET, path, HeaderMap::new(), None).await;
        assert_eq!(response.status, StatusCode::OK, "{path}: {}", response.text);
        assert_security_headers(&response, true);
        assert_eq!(
            response.header("content-type"),
            Some("text/html; charset=utf-8")
        );
        assert!(response.text.contains("<div id=\"root\"></div>"));
        assert!(response.text.contains("/ops/assets/index-abc123.js"));
        assert!(!response.text.contains(&ui_root));
        assert!(!response.text.contains("P702_TRAVERSAL_CANARY_SECRET"));
    }

    // Fingerprinted assets are immutable and served with safe MIME types.
    let js = send(
        &app,
        Method::GET,
        "/ops/assets/index-abc123.js",
        HeaderMap::new(),
        None,
    )
    .await;
    assert_eq!(js.status, StatusCode::OK, "{}", js.text);
    assert_security_headers(&js, false);
    assert_eq!(
        js.header("content-type"),
        Some("text/javascript; charset=utf-8")
    );
    assert_eq!(
        js.header("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
    assert_eq!(js.text, "console.log('ops-shell');");

    let css = send(
        &app,
        Method::GET,
        "/ops/assets/index-abc123.css",
        HeaderMap::new(),
        None,
    )
    .await;
    assert_eq!(css.status, StatusCode::OK, "{}", css.text);
    assert_eq!(css.header("content-type"), Some("text/css; charset=utf-8"));
    assert_eq!(
        css.header("cache-control"),
        Some("public, max-age=31536000, immutable")
    );

    let favicon = send(
        &app,
        Method::GET,
        "/ops/favicon.svg",
        HeaderMap::new(),
        None,
    )
    .await;
    assert_eq!(favicon.status, StatusCode::OK, "{}", favicon.text);
    assert_eq!(favicon.header("content-type"), Some("image/svg+xml"));
    assert_eq!(favicon.header("cache-control"), Some("public, max-age=300"));

    // SPA fallback for extension-less client routes; missing assets return safe 404 (not HTML).
    let spa = send(
        &app,
        Method::GET,
        "/ops/runs/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e50",
        HeaderMap::new(),
        None,
    )
    .await;
    assert_eq!(spa.status, StatusCode::OK, "{}", spa.text);
    assert_security_headers(&spa, true);
    assert!(spa.text.contains("<div id=\"root\"></div>"));

    for missing in [
        "/ops/assets/missing.js",
        "/ops/src/main.tsx",
        "/ops/index.tsx",
        "/ops/assets/index-abc123.js.map",
        "/ops/assets/",
        "/ops/.env",
        "/ops/index.html.map",
    ] {
        let response = send(&app, Method::GET, missing, HeaderMap::new(), None).await;
        assert_eq!(
            response.status,
            StatusCode::NOT_FOUND,
            "{missing}: {}",
            response.text
        );
        assert_security_headers(&response, true);
        assert_eq!(response.text, "Not found.");
        assert!(!response.text.contains(&ui_root));
        assert!(!response.text.contains("<div id=\"root\"></div>"));
        assert!(!response.text.contains("P702_TRAVERSAL_CANARY_SECRET"));
        assert!(!response.text.contains("DATABASE_URL"));
    }

    // Path traversal / encoded traversal / backslash / NUL / drive-colon attempts.
    for attack in [
        "/ops/%2e%2e/p702-secret-canary.txt",
        "/ops/assets/%2e%2e/%2e%2e/p702-secret-canary.txt",
        "/ops/..%2f..%2fsecret.txt",
        "/ops/..%5csecret.txt",
        "/ops/assets/..%5c..%5csecret.txt",
        "/ops/%00",
        "/ops/C:%5cWindows%5cwin.ini",
        "/ops/.%2e/.%2e/secret.txt",
        "/ops/%252e%252e/secret.txt",
    ] {
        let response = send(&app, Method::GET, attack, HeaderMap::new(), None).await;
        assert!(
            response.status == StatusCode::NOT_FOUND || response.status == StatusCode::BAD_REQUEST,
            "{attack}: {} {}",
            response.status,
            response.text
        );
        assert_security_headers(&response, true);
        assert!(!response.text.contains("P702_TRAVERSAL_CANARY_SECRET"));
        assert!(!response.text.contains(&ui_root));
        assert!(!response.text.contains("<div id=\"root\"></div>"));
    }

    // Unsafe methods do not mutate; CSP still attached to the 405 response.
    let post = send(
        &app,
        Method::POST,
        "/ops",
        HeaderMap::new(),
        Some(b"{}".to_vec()),
    )
    .await;
    assert!(post.status.is_client_error());
    assert_eq!(
        post.header("content-security-policy"),
        Some(OPS_UI_CSP),
        "405 must carry CSP"
    );

    // The shell is static and unauthenticated, while Ops APIs and admin APIs stay gated.
    let overview = send(
        &app,
        Method::GET,
        "/api/v1/ops/overview",
        HeaderMap::new(),
        None,
    )
    .await;
    overview.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    let accounts = send(
        &app,
        Method::GET,
        "/api/v1/ops/admin/accounts",
        HeaderMap::new(),
        None,
    )
    .await;
    accounts.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    let member_session = login(&app, "member@p702ui.test").await;
    let forbidden = send(
        &app,
        Method::GET,
        "/api/v1/ops/admin/accounts",
        member_session.read_headers(),
        None,
    )
    .await;
    forbidden.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let member_shell = send(
        &app,
        Method::GET,
        "/ops",
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(member_shell.status, StatusCode::OK);
    assert!(member_shell.text.contains("<div id=\"root\"></div>"));
    let agent = send(
        &app,
        Method::GET,
        "/api/v1/ops/admin/accounts",
        bearer_headers(&agent_token.token),
        None,
    )
    .await;
    agent.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Health endpoints remain public and safe.
    let live = send(&app, Method::GET, "/health/live", HeaderMap::new(), None).await;
    assert_eq!(live.status, StatusCode::OK);
    assert_eq!(live.body, json!({"status": "ok"}));

    // Missing build directory -> safe 503 without host paths (not a stack trace/directory list).
    cleanup_canary(&app);
    std::fs::remove_dir_all(&app.ui_dir).expect("remove ui dir");
    for path in ["/ops", "/ops/some/route"] {
        let response = send(&app, Method::GET, path, HeaderMap::new(), None).await;
        assert_eq!(response.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_security_headers(&response, true);
        assert_eq!(response.text, "Ops UI is not available.");
        assert!(!response.text.contains(&ui_root));
    }
    let missing_asset = send(
        &app,
        Method::GET,
        "/ops/assets/missing.js",
        HeaderMap::new(),
        None,
    )
    .await;
    assert_eq!(missing_asset.status, StatusCode::NOT_FOUND);
    assert_security_headers(&missing_asset, true);
    assert_eq!(missing_asset.text, "Not found.");

    // Ensure send_json remains available for header/method coverage in sibling tests.
    let _ = send_json;
}
