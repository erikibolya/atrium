//! Test-only routes on a dedicated loopback address, separate from local development cookies.
use axum::{Router, http::StatusCode};
use std::{fs, path::Path, sync::Arc};
use tokio::{net::TcpListener, sync::Notify};

pub async fn bind(router: Router, cookie: &str) -> (TcpListener, Router, Arc<Notify>) {
    use axum::http::{HeaderMap, header};
    use axum::response::Html;
    use axum::routing::{get, post};
    let mut headers = HeaderMap::new();
    for pair in cookie.split("; ") {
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
    let done = Arc::new(Notify::new());
    let notify = Arc::clone(&done);
    let router = router
        .route("/", get(async move || (headers, Html(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Atrium Studio test</title>\
             <link rel=\"stylesheet\" href=\"/studio.css\"></head><body><div id=\"root\"></div>\
             <script type=\"module\" src=\"/studio.js\"></script></body></html>"
        ))))
        .route("/studio.js", get(async move || ([(header::CONTENT_TYPE, "text/javascript")], js)))
        .route("/studio.css", get(async move || ([(header::CONTENT_TYPE, "text/css")], css)))
        .route("/finish", post(async move |headers: HeaderMap| {
            if headers.get("x-studio-fixture").is_none_or(|value| value != "1") {
                return StatusCode::FORBIDDEN;
            }
            notify.notify_one();
            StatusCode::NO_CONTENT
        }));
    let listener = TcpListener::bind("127.0.0.87:0").await.unwrap();
    (listener, router, done)
}
