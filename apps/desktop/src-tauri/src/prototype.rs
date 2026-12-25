//! Isolated preview protocol for Brief static prototypes.
//!
//! The Brief prototype is arbitrary self-contained HTML/CSS/JS authored in the brief workspace.
//! Rendering it through `iframe srcdoc` inherits the Tauri document's CSP, whose injected script
//! hash overrides `'unsafe-inline'` and blocks the prototype's inline scripts. Instead the WebView
//! loads the prototype from a dedicated read-only `atriumproto:` scheme. Every response carries
//! its own strict CSP and `nosniff` headers, and the iframe stays `sandbox="allow-scripts"` without
//! same-origin access, so the document cannot reach the app origin, Tauri IPC, storage or network.

use base64::Engine as _;
use tauri::http::{header, Request, Response, StatusCode};

/// Custom URI scheme registered by the Tauri shell.
pub const PROTOTYPE_SCHEME: &str = "atriumproto";
/// Maximum decoded prototype document size accepted by the preview protocol (45 KiB).
pub const MAX_PROTOTYPE_BYTES: usize = 45 * 1024;
/// Restrictive CSP sent with every prototype preview response.
pub const PROTOTYPE_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data: blob:; font-src data:; connect-src 'none'";

fn error_response(status: StatusCode, message: &'static str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .body(message.as_bytes().to_vec())
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

/// Handles `GET /preview?p=<base64url(html)>` for the `atriumproto:` scheme.
#[must_use]
pub fn handle_prototype_request(request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    if request.method() != "GET" {
        let mut response = error_response(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.");
        response
            .headers_mut()
            .insert(header::ALLOW, header::HeaderValue::from_static("GET"));
        return response;
    }
    if request.uri().path() != "/preview" {
        return error_response(StatusCode::NOT_FOUND, "Not found.");
    }
    let Some(query) = request.uri().query() else {
        return error_response(StatusCode::BAD_REQUEST, "Missing prototype payload.");
    };
    let Some((_, encoded)) =
        url::form_urlencoded::parse(query.as_bytes()).find(|(key, _)| key == "p")
    else {
        return error_response(StatusCode::BAD_REQUEST, "Missing prototype payload.");
    };
    if encoded.len() > MAX_PROTOTYPE_BYTES.div_ceil(3) * 4 {
        return error_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Prototype payload is too large.",
        );
    }
    let Ok(bytes) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(encoded.as_ref())
    else {
        return error_response(StatusCode::BAD_REQUEST, "Invalid prototype payload.");
    };
    if bytes.len() > MAX_PROTOTYPE_BYTES {
        return error_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Prototype payload is too large.",
        );
    }
    if std::str::from_utf8(&bytes).is_err() {
        return error_response(StatusCode::BAD_REQUEST, "Invalid prototype payload.");
    }
    let built = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CONTENT_SECURITY_POLICY, PROTOTYPE_CSP)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::REFERRER_POLICY, "no-referrer")
        .body(bytes);
    built.unwrap_or_else(|_| error_response(StatusCode::INTERNAL_SERVER_ERROR, "Preview failed."))
}

#[cfg(test)]
mod tests {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;
    use tauri::http::Request;

    use super::{handle_prototype_request, PROTOTYPE_CSP};

    fn request(method: &str, uri: &str) -> Request<Vec<u8>> {
        Request::builder()
            .method(method)
            .uri(uri)
            .body(Vec::new())
            .expect("request")
    }

    fn encoded(html: &str) -> String {
        URL_SAFE_NO_PAD.encode(html.as_bytes())
    }

    #[test]
    fn serves_html_with_strict_headers() {
        let html = "<!doctype html><html><body><script>document.title='ok'</script></body></html>";
        let response = handle_prototype_request(&request(
            "GET",
            &format!("atriumproto://localhost/preview?p={}", encoded(html)),
        ));
        assert_eq!(response.status(), 200);
        assert_eq!(
            response
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok()),
            Some("text/html; charset=utf-8")
        );
        assert_eq!(
            response
                .headers()
                .get("content-security-policy")
                .and_then(|v| v.to_str().ok()),
            Some(PROTOTYPE_CSP)
        );
        assert_eq!(
            response
                .headers()
                .get("x-content-type-options")
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(response.body().as_slice(), html.as_bytes());
    }

    #[test]
    fn rejects_bad_methods_paths_and_payloads() {
        assert_eq!(
            handle_prototype_request(&request("POST", "atriumproto://localhost/preview?p=x"))
                .status(),
            405
        );
        assert_eq!(
            handle_prototype_request(&request("GET", "atriumproto://localhost/other")).status(),
            404
        );
        assert_eq!(
            handle_prototype_request(&request("GET", "atriumproto://localhost/preview")).status(),
            400
        );
        assert_eq!(
            handle_prototype_request(&request("GET", "atriumproto://localhost/preview?p=***"))
                .status(),
            400
        );
        let oversized = "x".repeat(super::MAX_PROTOTYPE_BYTES + 1);
        assert_eq!(
            handle_prototype_request(&request(
                "GET",
                &format!("atriumproto://localhost/preview?p={}", encoded(&oversized)),
            ))
            .status(),
            413
        );
    }
}
