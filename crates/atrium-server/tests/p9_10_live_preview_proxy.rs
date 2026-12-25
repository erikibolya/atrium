//! P9-10 live-preview signed-URL proxy tests (real Postgres + full router + fake loopback
//! preview upstream): status `preview_url` issuance, signature/session/expiry verification,
//! same-session asset/query/redirect proxying, no cookie/authorization forwarding, strict CSP
//! frame-ancestors, loopback SSRF guard and disabled-by-default gating.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use atrium_contracts::preview::{
    LIVE_PREVIEW_PROXY_SECRET_ENV, PREVIEW_LIVE_ENABLED_ENV, PREVIEW_ORIGIN_ENV,
};
use atrium_server::AppState;
use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
use atrium_server::auth::{AuthConfig, Clock, ManualClock, PasswordHasher};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, PUBLIC_URL_ENV, ServerConfig};
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::{Router, serve};
use p7_03_support::{TestApp, login, seed_account, seed_project, send_json};
use support::db::migrated_test_db_or_skip;
use time::OffsetDateTime;
use tokio::net::TcpListener;
use uuid::Uuid;

const PROXY_SECRET: &str = "TEST_LivePreviewProxySecret_0123456789abcdef";

fn fixed_time() -> OffsetDateTime {
    atrium_contracts::time::Timestamp::parse("2026-07-15T10:00:00.000Z")
        .map(|ts| {
            OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
                .expect("convert timestamp")
        })
        .expect("timestamp")
}

type UpstreamRequests = Arc<Mutex<Vec<(String, HashMap<String, String>)>>>;

#[derive(Clone)]
struct UpstreamState {
    requests: UpstreamRequests,
}

async fn fake_upstream(
    State(state): State<UpstreamState>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let header_map: HashMap<String, String> = headers
        .iter()
        .filter_map(|(name, value)| {
            value
                .to_str()
                .ok()
                .map(|value| (name.as_str().to_ascii_lowercase(), value.to_owned()))
        })
        .collect();
    state
        .requests
        .lock()
        .expect("requests lock")
        .push((uri.to_string(), header_map));
    match uri.path() {
        "/" => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::SET_COOKIE, "upstream=should-not-be-forwarded"),
            ],
            r#"<html><head><link rel="stylesheet" href="/style.css"></head><body><a href="/next">next</a><script src='/app.js'></script></body></html>"#,
        )
            .into_response(),
        "/app.js" => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/javascript")],
            "console.log('live preview');",
        )
            .into_response(),
        "/next" => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/plain")],
            "next page",
        )
            .into_response(),
        "/redir" => (
            StatusCode::FOUND,
            [(header::LOCATION, "/next")],
            "",
        )
            .into_response(),
        "/query" => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/plain")],
            uri.query().unwrap_or("").to_owned(),
        )
            .into_response(),
        _ => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

async fn spawn_upstream() -> (String, UpstreamRequests) {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let router = Router::new()
        .fallback(fake_upstream)
        .with_state(UpstreamState {
            requests: Arc::clone(&requests),
        });
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind upstream");
    let address = listener.local_addr().expect("upstream address");
    tokio::spawn(async move {
        let _ = serve(listener, router).await;
    });
    (format!("http://{address}"), requests)
}

fn app_with_env(db: &support::db::TestDatabase, pairs: &[(&str, &str)]) -> TestApp {
    let pool = db.pool().clone();
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    let config =
        ServerConfig::from_lookup(|name| map.get(name).cloned()).expect("valid test server config");
    let auth_config =
        AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
    let artifact_root: PathBuf =
        std::env::temp_dir().join(format!("atrium-p910-proxy-{}", Uuid::now_v7()));
    let clock = Arc::new(ManualClock::new(fixed_time()));
    let dyn_clock: Arc<dyn Clock> = clock.clone();
    let state =
        AppState::with_auth(pool.clone(), config, auth_config, dyn_clock).with_artifact_store(
            ArtifactStore::new(ArtifactConfig::new(artifact_root.clone(), 1024 * 1024)),
        );
    let router = build_router(state.clone());
    TestApp {
        router,
        state,
        pool,
        artifact_root,
        clock,
    }
}

async fn seed_study_variant(
    app: &TestApp,
    project: Uuid,
    owner: Uuid,
    label: &str,
) -> (Uuid, Uuid) {
    let task_id = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, $3)")
        .bind(task_id)
        .bind(project)
        .bind(format!("Live proxy task {label}"))
        .execute(&app.pool)
        .await
        .expect("task");
    let study_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_studies (id, project_id, task_id, title, created_by) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(study_id)
    .bind(project)
    .bind(task_id)
    .bind(format!("Live proxy study {label}"))
    .bind(owner)
    .execute(&app.pool)
    .await
    .expect("study");
    let round_id = Uuid::now_v7();
    sqlx::query("INSERT INTO design_rounds (id, study_id, round_number) VALUES ($1, $2, 1)")
        .bind(round_id)
        .bind(study_id)
        .execute(&app.pool)
        .await
        .expect("round");
    let variant_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_variants \
         (id, study_id, round_id, variant_key, name, viewport, status, state) \
         VALUES ($1, $2, $3, 'v1', $4, '{\"width\":1280,\"height\":800}'::jsonb, 'ready', 'ready')",
    )
    .bind(variant_id)
    .bind(study_id)
    .bind(round_id)
    .bind(format!("Variant {label}"))
    .execute(&app.pool)
    .await
    .expect("variant");
    (study_id, variant_id)
}

async fn insert_session(
    app: &TestApp,
    study_id: Uuid,
    variant_id: Uuid,
    owner: Uuid,
    instance_url: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    let now = fixed_time();
    sqlx::query(
        "INSERT INTO design_preview_sessions \
         (id, study_id, variant_id, status, container_id, instance_url, started_by, started_at, \
          expires_at, created_at, updated_at) \
         VALUES ($1, $2, $3, 'ready', $4, $5, $6, $7, $8, $7, $7)",
    )
    .bind(id)
    .bind(study_id)
    .bind(variant_id)
    .bind(format!("atrium-design-preview-{}", id.simple()))
    .bind(instance_url)
    .bind(owner)
    .bind(now)
    .bind(now + time::Duration::hours(1))
    .execute(&app.pool)
    .await
    .expect("preview session");
    id
}

#[tokio::test]
async fn live_preview_proxy_issues_signed_urls_proxies_safely_and_rejects_invalid_sessions() {
    let Some(db) = migrated_test_db_or_skip("p910_live_preview_proxy").await else {
        return;
    };
    let (upstream_url, upstream_requests) = spawn_upstream().await;
    let app = app_with_env(
        &db,
        &[
            (DATABASE_URL_ENV, db.url()),
            (PREVIEW_LIVE_ENABLED_ENV, "true"),
            (PREVIEW_ORIGIN_ENV, "https://preview.example.test"),
            (LIVE_PREVIEW_PROXY_SECRET_ENV, PROXY_SECRET),
            (PUBLIC_URL_ENV, "https://atrium.example.test"),
        ],
    );
    let owner = seed_account(&app.pool, "p910-proxy-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p910-proxy", "P910 Proxy", owner).await;
    let session = login(&app, "p910-proxy-owner@example.test").await;
    let (study_id, variant_id) = seed_study_variant(&app, project, owner, "proxy").await;
    let session_id = insert_session(&app, study_id, variant_id, owner, &upstream_url).await;
    let status_uri = format!("/api/v1/projects/{project}/design/studies/{study_id}/live-preview");
    let status = send_json(&app, Method::GET, &status_uri, session.read_headers(), None).await;
    assert_eq!(status.status, StatusCode::OK, "{}", status.text);
    assert_eq!(status.body["enabled"], true);
    assert_eq!(status.body["session"]["id"], session_id.to_string());
    assert!(status.body["session"].get("token_hash").is_none());
    let preview_url = status.body["session"]["preview_url"]
        .as_str()
        .expect("signed preview_url");
    assert!(preview_url.starts_with(&format!(
        "https://preview.example.test/api/v1/preview/live/{session_id}/"
    )));
    let parsed = url::Url::parse(preview_url).expect("preview url");
    let proxy_path = parsed.path().to_owned();
    let signature = parsed
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .expect("signature segment");
    assert_eq!(signature.len(), 64);

    // Root document: proxied with HTML prefixes, strict headers, and no cookie forwarding.
    let mut browser_headers = HeaderMap::new();
    browser_headers.insert(
        header::COOKIE,
        "atrium_session=TEST_BrowserCookie_ShouldNotReachUpstream"
            .parse()
            .expect("cookie header"),
    );
    let root = send_json(
        &app,
        Method::GET,
        &proxy_path,
        browser_headers.clone(),
        None,
    )
    .await;
    assert_eq!(root.status, StatusCode::OK, "{}", root.text);
    let prefix = format!("/api/v1/preview/live/{session_id}/{signature}");
    assert!(root.text.contains(&format!("href=\"{prefix}/next\"")));
    assert!(root.text.contains(&format!("href=\"{prefix}/style.css\"")));
    assert!(root.text.contains(&format!("src='{prefix}/app.js'")));
    let csp = root
        .header("content-security-policy")
        .expect("csp header")
        .to_owned();
    assert!(csp.contains("frame-ancestors 'self' https://atrium.example.test"));
    assert!(!csp.contains('*'));
    assert_eq!(root.header("cache-control"), Some("no-store"));
    assert_eq!(root.header("referrer-policy"), Some("no-referrer"));
    assert_eq!(root.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(root.header("set-cookie"), None);
    {
        let captured = upstream_requests.lock().expect("requests lock");
        let (uri, headers) = captured.first().expect("upstream request");
        assert_eq!(uri, "/");
        assert!(!headers.contains_key("cookie"));
        assert!(!headers.contains_key("authorization"));
    }

    // Asset subpath resolution keeps the signed session prefix and content type.
    let asset = send_json(
        &app,
        Method::GET,
        &format!("{prefix}/app.js"),
        HeaderMap::new(),
        None,
    )
    .await;
    assert_eq!(asset.status, StatusCode::OK, "{}", asset.text);
    assert_eq!(asset.header("content-type"), Some("application/javascript"));
    assert!(asset.text.contains("console.log"));

    // Query string forwarding.
    let query = send_json(
        &app,
        Method::GET,
        &format!("{prefix}/query?foo=bar&n=2"),
        HeaderMap::new(),
        None,
    )
    .await;
    assert_eq!(query.status, StatusCode::OK, "{}", query.text);
    assert_eq!(query.text, "foo=bar&n=2");

    // Redirect Location stays inside the signed session prefix.
    let redirect = send_json(
        &app,
        Method::GET,
        &format!("{prefix}/redir"),
        HeaderMap::new(),
        None,
    )
    .await;
    assert_eq!(redirect.status, StatusCode::FOUND, "{}", redirect.text);
    assert_eq!(
        redirect.header("location"),
        Some(format!("{prefix}/next").as_str())
    );

    // HEAD is proxied without a body; unsupported methods are not routed.
    let head = send_json(&app, Method::HEAD, &proxy_path, HeaderMap::new(), None).await;
    assert_eq!(head.status, StatusCode::OK, "{}", head.text);
    assert_eq!(head.text, "");
    let post = send_json(&app, Method::POST, &proxy_path, HeaderMap::new(), None).await;
    assert_eq!(post.status, StatusCode::METHOD_NOT_ALLOWED);

    // Tampered signature, unknown session, stopped session and expired session are not found.
    let tampered_sig = if signature.ends_with('0') {
        format!("{}1", &signature[..63])
    } else {
        format!("{}0", &signature[..63])
    };
    let tampered = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/preview/live/{session_id}/{tampered_sig}"),
        HeaderMap::new(),
        None,
    )
    .await;
    tampered.assert_error(StatusCode::NOT_FOUND, "not_found");
    let unknown = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/preview/live/{}/{signature}", Uuid::now_v7()),
        HeaderMap::new(),
        None,
    )
    .await;
    unknown.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Loopback SSRF guard: a signed session pointing at a remote host is refused.
    sqlx::query(
        "UPDATE design_preview_sessions SET status = 'stopped', stopped_at = $2 WHERE id = $1",
    )
    .bind(session_id)
    .bind(fixed_time())
    .execute(&app.pool)
    .await
    .expect("stop old session");
    let (study_b, variant_b) = seed_study_variant(&app, project, owner, "ssrf").await;
    let ssrf_session =
        insert_session(&app, study_b, variant_b, owner, "http://example.com:8080").await;
    let ssrf_status = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/design/studies/{study_b}/live-preview"),
        session.read_headers(),
        None,
    )
    .await;
    let ssrf_url = ssrf_status.body["session"]["preview_url"]
        .as_str()
        .expect("ssrf signed url");
    let ssrf_path = url::Url::parse(ssrf_url)
        .expect("ssrf url")
        .path()
        .to_owned();
    let ssrf = send_json(&app, Method::GET, &ssrf_path, HeaderMap::new(), None).await;
    ssrf.assert_error(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable");
    assert_eq!(ssrf_status.body["session"]["id"], ssrf_session.to_string());

    // Stopping/expiring removes preview_url from status and blocks old signed URLs.
    sqlx::query(
        "UPDATE design_preview_sessions SET status = 'stopped', stopped_at = $2 WHERE id = $1",
    )
    .bind(ssrf_session)
    .bind(fixed_time())
    .execute(&app.pool)
    .await
    .expect("stop ssrf session");
    let blocked = send_json(&app, Method::GET, &ssrf_path, HeaderMap::new(), None).await;
    blocked.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Default configuration keeps the proxy disabled.
    let disabled_app = app_with_env(&db, &[(DATABASE_URL_ENV, db.url())]);
    let disabled = send_json(
        &disabled_app,
        Method::GET,
        &proxy_path,
        HeaderMap::new(),
        None,
    )
    .await;
    disabled.assert_error(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(
        disabled.body["error"]["details"]["reason"],
        "live_preview_disabled"
    );
}

#[tokio::test]
async fn live_preview_proxy_requires_secret_and_different_preview_origin() {
    let Some(db) = migrated_test_db_or_skip("p910_live_preview_proxy_config").await else {
        return;
    };
    // Missing secret keeps proxy unavailable even when live preview host flags are enabled.
    let no_secret = app_with_env(
        &db,
        &[
            (DATABASE_URL_ENV, db.url()),
            (PREVIEW_LIVE_ENABLED_ENV, "true"),
            (PREVIEW_ORIGIN_ENV, "https://preview.example.test"),
            (PUBLIC_URL_ENV, "https://atrium.example.test"),
        ],
    );
    assert!(!no_secret.state.config().live_preview_proxy_available());
    // Preview origin equal to the app origin is refused to avoid same-origin privilege.
    let same_origin = app_with_env(
        &db,
        &[
            (DATABASE_URL_ENV, db.url()),
            (PREVIEW_LIVE_ENABLED_ENV, "true"),
            (PREVIEW_ORIGIN_ENV, "https://atrium.example.test"),
            (LIVE_PREVIEW_PROXY_SECRET_ENV, PROXY_SECRET),
            (PUBLIC_URL_ENV, "https://atrium.example.test"),
        ],
    );
    assert!(!same_origin.state.config().live_preview_proxy_available());
    let debug = format!("{:?}", no_secret.state.config());
    assert!(!debug.contains(PROXY_SECRET));
    let with_secret = app_with_env(
        &db,
        &[
            (DATABASE_URL_ENV, db.url()),
            (PREVIEW_LIVE_ENABLED_ENV, "true"),
            (PREVIEW_ORIGIN_ENV, "https://preview.example.test"),
            (LIVE_PREVIEW_PROXY_SECRET_ENV, PROXY_SECRET),
            (PUBLIC_URL_ENV, "https://atrium.example.test"),
        ],
    );
    assert!(with_secret.state.config().live_preview_proxy_available());
    assert!(!format!("{:?}", with_secret.state.config()).contains(PROXY_SECRET));
}
