//! P4-07 static preview serving HTTP tests: XSS sanitizer/CSP defense in depth, exact headers,
//! auth matrix/PAT scopes/read-only/agent token/non-member 404/archived readability, missing/
//! corrupt placeholder behavior, project isolation and live-preview disabled default.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments
)]

#[path = "p2_07_support/mod.rs"]
mod p207;
#[path = "p4_06_support/mod.rs"]
mod p406;
#[path = "p4_07_support/mod.rs"]
mod p407;
mod support;

use atrium_contracts::renderer::RENDER_PREVIEW_CSP;
use axum::http::{HeaderMap, Method, StatusCode};
use serde_json::Value;
use uuid::Uuid;

use p207::{TestApp, bearer_headers, create_pat, login, send, send_json};
use p407::{
    artifact_descriptor_url, artifact_preview_url, assert_preview_headers, blob_path,
    fetch_artifact_preview, fetch_preview, preview_descriptor_url, preview_url, render_one_variant,
    soft_delete_artifact, worker_token,
};
use support::db::migrated_test_db_or_skip;

fn assert_no_paths_or_storage_keys(text: &str, storage_key: &str, host_path: &str) {
    assert!(
        !text.contains(storage_key),
        "response leaked storage key: {text}"
    );
    assert!(
        !text.contains(host_path),
        "response leaked host path: {text}"
    );
}

#[tokio::test]
async fn preview_serving_resanitizes_html_css_svg_and_enforces_exact_csp_headers() {
    let Some(db) = migrated_test_db_or_skip(
        "preview_serving_resanitizes_html_css_svg_and_enforces_exact_csp_headers",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, 4 * 1024 * 1024);
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _os,
        _ms,
        session,
        _vs,
        _ts,
    ) = p406::seed_design_project(&app).await;
    let malicious_html: &[u8] = b"<!doctype html><html><head>\
        <style>@import url(https://evil.test/import.css); body { background: url(https://evil.test/bg.png); color: blue; }</style>\
        <link rel=\"stylesheet\" href=\"https://evil.test/ext.css\"></head><body>\
        <script>alert('xss1')</script>\
        <img src=\"https://evil.test/pixel.png\" onerror=\"alert('xss2')\" alt=\"pic\">\
        <a href=\"javascript:alert('xss3')\">bad link</a>\
        <iframe src=\"https://evil.test/frame\"></iframe>\
        <form action=\"https://evil.test/post\"><input name=\"x\"><button>Go</button></form>\
        <svg onload=\"alert('xss4')\"><script>alert('xss5')</script>\
          <foreignObject><div>escaped</div></foreignObject>\
          <a href=\"javascript:alert('xss6')\"><circle r=\"4\"/></a>\
          <circle r=\"5\" fill=\"red\"/></svg>\
        <meta http-equiv=\"refresh\" content=\"0;url=https://evil.test\">\
        <p onclick=\"alert('xss7')\" style=\"background:url(https://evil.test/x)\">Safe text</p>\
        </body></html>";
    let rendered = render_one_variant(&app, manager, &session, project, malicious_html).await;

    // Variant preview re-sanitizes stored HTML at serve time.
    let preview = fetch_preview(&app, session.read_headers(), rendered.variant_id).await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    assert_preview_headers(&preview, "text/html; charset=utf-8");
    assert_eq!(preview.header("x-atrium-preview-state"), Some("available"));
    let body = preview.text.as_str();
    assert!(body.contains("Safe text"), "body: {body}");
    let lower = body.to_lowercase();
    for forbidden in [
        "<script",
        "javascript:",
        "onerror",
        "onclick",
        "onload",
        "https://evil.test",
        "<iframe",
        "<form",
        "<foreignobject",
        "@import",
        "url(",
        "<meta",
        "<input",
        "alert(",
    ] {
        assert!(
            !lower.contains(forbidden),
            "forbidden {forbidden} in: {body}"
        );
    }

    // Descriptor exposes exact CSP/header contract, no storage key, no live preview, no token URL.
    let descriptor = send_json(
        &app,
        Method::GET,
        &preview_descriptor_url(rendered.variant_id),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(descriptor.status, StatusCode::OK, "{}", descriptor.text);
    assert_eq!(descriptor.header("cache-control"), Some("no-store"));
    assert_eq!(descriptor.body["state"], "available");
    assert_eq!(descriptor.body["csp"]["policy"], RENDER_PREVIEW_CSP);
    assert_eq!(descriptor.body["csp"]["sandboxed_iframe"], true);
    assert_eq!(descriptor.body["csp"]["allow_scripts"], false);
    assert_eq!(descriptor.body["csp"]["allow_same_origin"], false);
    assert_eq!(
        descriptor.body["headers"]["content_security_policy"],
        RENDER_PREVIEW_CSP
    );
    assert_eq!(
        descriptor.body["headers"]["x_content_type_options"],
        "nosniff"
    );
    assert_eq!(
        descriptor.body["headers"]["cross_origin_resource_policy"],
        "same-origin"
    );
    assert_eq!(descriptor.body["headers"]["cache_control"], "no-store");
    assert_eq!(descriptor.body["delivery"], "sandboxed_iframe_api_origin");
    assert_eq!(descriptor.body["live_preview"]["enabled"], false);
    assert_eq!(descriptor.body["live_preview"]["default_enabled"], false);
    assert_eq!(
        descriptor.body["live_preview"]["tokens_in_url_allowed"],
        false
    );
    assert_eq!(
        descriptor.body["preview_url"],
        Value::String(preview_url(rendered.variant_id))
    );
    assert!(
        !descriptor.body["preview_url"]
            .as_str()
            .unwrap()
            .contains('?')
    );
    let artifacts = descriptor.body["artifacts"].as_array().expect("artifacts");
    assert!(artifacts.len() >= 2);
    assert!(artifacts.iter().any(|item| item["role"] == "preview"));
    assert!(artifacts.iter().any(|item| item["role"] == "screenshot"));
    let preview_storage_key = p407::artifact_storage_key(&app, rendered.preview_artifact_id).await;
    assert_no_paths_or_storage_keys(
        &descriptor.text,
        &preview_storage_key,
        p406::host_path_sentinel(),
    );
    assert_no_paths_or_storage_keys(
        &preview.text,
        &preview_storage_key,
        p406::host_path_sentinel(),
    );

    // CSS artifact preview is sanitized through the shared CSS sanitizer.
    let css = b"body{color:red;background:url(https://evil.test/bg.png)} @import url(https://evil.test/a.css); p{width:expression(alert(1));behavior:url(x)}";
    let css_upload =
        p406::upload_project_artifact(&app, &session, project, "styles.css", "asset", css).await;
    let css_id = Uuid::parse_str(css_upload["id"].as_str().expect("css id")).expect("uuid");
    let css_preview = fetch_artifact_preview(&app, session.read_headers(), css_id).await;
    assert_eq!(css_preview.status, StatusCode::OK, "{}", css_preview.text);
    assert_preview_headers(&css_preview, "text/css; charset=utf-8");
    assert_eq!(
        css_preview.header("x-atrium-preview-state"),
        Some("available")
    );
    let css_lower = css_preview.text.to_lowercase();
    assert!(css_lower.contains("color"));
    assert!(css_lower.contains("red"));
    for forbidden in [
        "@import",
        "url(",
        "https://evil.test",
        "expression",
        "behavior",
    ] {
        assert!(
            !css_lower.contains(forbidden),
            "forbidden {forbidden} in css preview: {}",
            css_preview.text
        );
    }

    // SVG artifact preview strips scripts/foreignObject/external refs/event attributes.
    let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"><script>alert(2)</script><foreignObject><iframe src=\"https://evil.test/f\"></iframe></foreignObject><a href=\"javascript:alert(3)\"><circle r=\"4\"/></a><circle r=\"5\" fill=\"red\"/></svg>";
    let svg_upload =
        p406::upload_project_artifact(&app, &session, project, "icon.svg", "asset", svg).await;
    let svg_id = Uuid::parse_str(svg_upload["id"].as_str().expect("svg id")).expect("uuid");
    let svg_preview = fetch_artifact_preview(&app, session.read_headers(), svg_id).await;
    assert_eq!(svg_preview.status, StatusCode::OK, "{}", svg_preview.text);
    assert_preview_headers(&svg_preview, "image/svg+xml; charset=utf-8");
    assert_eq!(
        svg_preview.header("x-atrium-preview-state"),
        Some("available")
    );
    let svg_lower = svg_preview.text.to_lowercase();
    assert!(svg_lower.contains("<circle"));
    assert!(svg_lower.contains("fill=\"red\""));
    for forbidden in [
        "<script",
        "<foreignobject",
        "javascript:",
        "https://evil.test",
        "onload",
        "<iframe",
    ] {
        assert!(
            !svg_lower.contains(forbidden),
            "forbidden {forbidden} in svg preview: {}",
            svg_preview.text
        );
    }

    // Screenshot preview serves verified image bytes with the same restrictive contract.
    let shot = fetch_artifact_preview(
        &app,
        session.read_headers(),
        rendered.screenshot_artifact_id,
    )
    .await;
    assert_eq!(shot.status, StatusCode::OK, "{}", shot.text);
    assert_preview_headers(&shot, "image/png");
    assert_eq!(shot.header("x-atrium-preview-state"), Some("available"));
    assert!(shot.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(shot.bytes == rendered.screenshot_png);

    // Artifact descriptor reports available + fixed headers and an artifact preview URL.
    let css_descriptor = send_json(
        &app,
        Method::GET,
        &artifact_descriptor_url(css_id),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        css_descriptor.status,
        StatusCode::OK,
        "{}",
        css_descriptor.text
    );
    assert_eq!(css_descriptor.body["state"], "available");
    assert_eq!(css_descriptor.body["csp"]["policy"], RENDER_PREVIEW_CSP);
    assert_eq!(
        css_descriptor.body["preview_url"],
        Value::String(artifact_preview_url(css_id))
    );
    assert_no_paths_or_storage_keys(
        &css_descriptor.text,
        &p407::artifact_storage_key(&app, css_id).await,
        p406::host_path_sentinel(),
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn preview_auth_matrix_pat_scopes_readonly_agent_archived_and_missing_placeholder() {
    let Some(db) = migrated_test_db_or_skip(
        "preview_auth_matrix_pat_scopes_readonly_agent_archived_and_missing_placeholder",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (
        _owner,
        manager,
        member,
        _viewer,
        _tester,
        _outsider,
        project,
        project_b,
        _owner_session,
        _manager_session,
        member_session,
        viewer_session,
        tester_session,
    ) = p406::seed_design_project(&app).await;
    let outsider_session = login(&app, "p406-outsider@example.test").await;
    let token = worker_token(&app, manager, project).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member_session,
        project,
        b"<!doctype html><html><body><h1>Original preview</h1></body></html>",
    )
    .await;
    let unknown_variant = Uuid::now_v7();
    let unknown_artifact = Uuid::now_v7();

    // Unauthenticated -> 401; agent token -> 403 insufficient_scope on every preview route.
    let unauth = fetch_preview(&app, HeaderMap::new(), rendered.variant_id).await;
    unauth.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    let unauth_desc = send(
        &app,
        Method::GET,
        &preview_descriptor_url(rendered.variant_id),
        HeaderMap::new(),
        None,
    )
    .await;
    unauth_desc.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    let agent_headers = bearer_headers(&token);
    fetch_preview(&app, agent_headers.clone(), rendered.variant_id)
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    fetch_artifact_preview(&app, agent_headers.clone(), rendered.preview_artifact_id)
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    send(
        &app,
        Method::GET,
        &preview_descriptor_url(rendered.variant_id),
        agent_headers,
        None,
    )
    .await
    .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Non-member / unknown / cross-project -> 404 without existence leak.
    fetch_preview(&app, outsider_session.read_headers(), rendered.variant_id)
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    fetch_artifact_preview(
        &app,
        outsider_session.read_headers(),
        rendered.preview_artifact_id,
    )
    .await
    .assert_error(StatusCode::NOT_FOUND, "not_found");
    send(
        &app,
        Method::GET,
        &preview_descriptor_url(rendered.variant_id),
        outsider_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::NOT_FOUND, "not_found");
    fetch_preview(&app, member_session.read_headers(), unknown_variant)
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    fetch_artifact_preview(&app, member_session.read_headers(), unknown_artifact)
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");

    // All member roles can read previews (viewer/tester included) without CSRF on safe GET.
    for headers in [
        viewer_session.read_headers(),
        tester_session.read_headers(),
        member_session.read_headers(),
    ] {
        let response = fetch_preview(&app, headers, rendered.variant_id).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_preview_headers(&response, "text/html; charset=utf-8");
        assert!(response.text.contains("Original preview"));
    }

    // PAT scopes/allowlist/read-only matrix.
    let design_read_pat = create_pat(
        &app.pool,
        member,
        &[project],
        &["design:read"],
        false,
        "p407-design-read",
    )
    .await;
    let artifact_read_pat = create_pat(
        &app.pool,
        member,
        &[project],
        &["artifact:read"],
        false,
        "p407-artifact-read",
    )
    .await;
    let insufficient_pat = create_pat(
        &app.pool,
        member,
        &[project],
        &["project:read"],
        false,
        "p407-project-read",
    )
    .await;
    let read_only_pat = create_pat(
        &app.pool,
        member,
        &[project],
        &["design:read", "artifact:read"],
        true,
        "p407-read-only",
    )
    .await;
    let wrong_project_pat = create_pat(
        &app.pool,
        member,
        &[project_b],
        &["design:read", "artifact:read"],
        false,
        "p407-wrong-project",
    )
    .await;

    for headers in [
        bearer_headers(&design_read_pat),
        bearer_headers(&artifact_read_pat),
        bearer_headers(&read_only_pat),
    ] {
        let variant = fetch_preview(&app, headers.clone(), rendered.variant_id).await;
        assert_eq!(variant.status, StatusCode::OK, "{}", variant.text);
        let artifact =
            fetch_artifact_preview(&app, headers.clone(), rendered.preview_artifact_id).await;
        assert_eq!(artifact.status, StatusCode::OK, "{}", artifact.text);
        let desc = send(
            &app,
            Method::GET,
            &preview_descriptor_url(rendered.variant_id),
            headers,
            None,
        )
        .await;
        assert_eq!(desc.status, StatusCode::OK, "{}", desc.text);
    }
    for uri in [
        preview_url(rendered.variant_id),
        artifact_preview_url(rendered.preview_artifact_id),
        preview_descriptor_url(rendered.variant_id),
    ] {
        send(
            &app,
            Method::GET,
            &uri,
            bearer_headers(&insufficient_pat),
            None,
        )
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
        send(
            &app,
            Method::GET,
            &uri,
            bearer_headers(&wrong_project_pat),
            None,
        )
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    }

    // Archived projects remain readable for previews.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("archive project");
    let archived_preview =
        fetch_preview(&app, member_session.read_headers(), rendered.variant_id).await;
    assert_eq!(
        archived_preview.status,
        StatusCode::OK,
        "{}",
        archived_preview.text
    );
    assert_preview_headers(&archived_preview, "text/html; charset=utf-8");
    let archived_descriptor = send(
        &app,
        Method::GET,
        &preview_descriptor_url(rendered.variant_id),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        archived_descriptor.status,
        StatusCode::OK,
        "{}",
        archived_descriptor.text
    );
    let archived_artifact = fetch_artifact_preview(
        &app,
        member_session.read_headers(),
        rendered.preview_artifact_id,
    )
    .await;
    assert_eq!(
        archived_artifact.status,
        StatusCode::OK,
        "{}",
        archived_artifact.text
    );

    let storage_key = p407::artifact_storage_key(&app, rendered.preview_artifact_id).await;

    // Soft-deleted artifact -> safe placeholder HTML with typed state, never stale content.
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let deleted = fetch_preview(&app, member_session.read_headers(), rendered.variant_id).await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    assert_preview_headers(&deleted, "text/html; charset=utf-8");
    assert_eq!(deleted.header("x-atrium-preview-state"), Some("deleted"));
    assert!(deleted.text.contains("Preview unavailable"));
    assert!(!deleted.text.contains("Original preview"));
    assert_no_paths_or_storage_keys(&deleted.text, &storage_key, p406::host_path_sentinel());
    let deleted_desc = send(
        &app,
        Method::GET,
        &preview_descriptor_url(rendered.variant_id),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(deleted_desc.status, StatusCode::OK, "{}", deleted_desc.text);
    assert_eq!(deleted_desc.body["state"], "deleted");

    // Blob absent -> state missing and safe placeholder.
    sqlx::query("UPDATE artifacts SET deleted_at = NULL WHERE id = $1")
        .bind(rendered.preview_artifact_id)
        .execute(&app.pool)
        .await
        .expect("restore deleted_at");
    let blob_file = blob_path(&app, &storage_key);
    std::fs::remove_file(&blob_file).expect("remove blob");
    let missing = fetch_preview(&app, member_session.read_headers(), rendered.variant_id).await;
    assert_eq!(missing.status, StatusCode::OK, "{}", missing.text);
    assert_preview_headers(&missing, "text/html; charset=utf-8");
    assert_eq!(missing.header("x-atrium-preview-state"), Some("missing"));
    assert!(missing.text.contains("Preview unavailable"));
    assert!(!missing.text.contains("Original preview"));
    assert_no_paths_or_storage_keys(&missing.text, &storage_key, p406::host_path_sentinel());
    let missing_desc = send(
        &app,
        Method::GET,
        &preview_descriptor_url(rendered.variant_id),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(missing_desc.body["state"], "missing");

    // Hash/size mismatch -> state corrupt, never streams tampered bytes.
    std::fs::write(&blob_file, b"tampered preview bytes").expect("write tampered blob");
    let corrupt = fetch_preview(&app, member_session.read_headers(), rendered.variant_id).await;
    assert_eq!(corrupt.status, StatusCode::OK, "{}", corrupt.text);
    assert_preview_headers(&corrupt, "text/html; charset=utf-8");
    assert_eq!(corrupt.header("x-atrium-preview-state"), Some("corrupt"));
    assert!(corrupt.text.contains("Preview unavailable"));
    assert!(!corrupt.text.contains("tampered preview bytes"));
    let corrupt_desc = send(
        &app,
        Method::GET,
        &preview_descriptor_url(rendered.variant_id),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(corrupt_desc.body["state"], "corrupt");

    // Live preview stub is authenticated and disabled by default with a typed detail.
    send(
        &app,
        Method::GET,
        "/api/v1/preview/live",
        HeaderMap::new(),
        None,
    )
    .await
    .assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    send(
        &app,
        Method::GET,
        "/api/v1/preview/live",
        bearer_headers(&token),
        None,
    )
    .await
    .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let live = send(
        &app,
        Method::GET,
        "/api/v1/preview/live",
        member_session.read_headers(),
        None,
    )
    .await;
    live.assert_error(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(
        live.body["error"]["details"]["reason"],
        "live_preview_disabled"
    );
    assert_eq!(live.body["error"]["details"]["enabled"], false);

    db.cleanup().await.expect("cleanup");
}

#[cfg(unix)]
#[tokio::test]
async fn preview_rejects_symlinked_blob_escaping_artifact_root() {
    let Some(db) =
        migrated_test_db_or_skip("preview_rejects_symlinked_blob_escaping_artifact_root").await
    else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _os,
        _ms,
        member_session,
        _vs,
        _ts,
    ) = p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member_session,
        project,
        b"<!doctype html><html><body><h1>Symlink original</h1></body></html>",
    )
    .await;
    let storage_key = p407::artifact_storage_key(&app, rendered.preview_artifact_id).await;
    let blob_file = blob_path(&app, &storage_key);
    std::fs::remove_file(&blob_file).expect("remove blob");
    let canary_dir = std::env::temp_dir().join(format!("atrium-p407-canary-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&canary_dir).expect("canary dir");
    let canary = canary_dir.join("escape.html");
    std::fs::write(
        &canary,
        b"<!doctype html><html><body><script>alert('canary')</script>CANARY_ESCAPED</body></html>",
    )
    .expect("write canary");
    std::os::unix::fs::symlink(&canary, &blob_file).expect("symlink blob");
    let preview = fetch_preview(&app, member_session.read_headers(), rendered.variant_id).await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    assert_preview_headers(&preview, "text/html; charset=utf-8");
    assert_eq!(preview.header("x-atrium-preview-state"), Some("corrupt"));
    assert!(!preview.text.contains("CANARY_ESCAPED"));
    assert!(!preview.text.contains("alert("));
    assert!(preview.text.contains("Preview unavailable"));
    let _ = std::fs::remove_file(&blob_file);
    let _ = std::fs::remove_dir_all(&canary_dir);
    db.cleanup().await.expect("cleanup");
}
