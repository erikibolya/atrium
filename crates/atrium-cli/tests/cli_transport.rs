//! CLI transport regression tests against one-shot loopback listeners.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output};
use std::time::Duration;

const MARKER: &str = "transport-test-marker";

fn health(server: &str) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_atrium-cli"))
        .env_remove("ATRIUM_TOKEN_FILE")
        .env("ATRIUM_TOKEN", MARKER)
        .args(["--server", server, "--json", "health"])
        .output()
        .unwrap();
    for bytes in [&output.stdout, &output.stderr] {
        assert!(!String::from_utf8_lossy(bytes).contains(MARKER));
    }
    output
}

#[test]
fn rejects_invalid_bases_without_echoing_credentials() {
    for base in [
        "http://transport-test-marker:password@127.0.0.1:0",
        "https://transport-test-marker@example.invalid",
        "https://@example.invalid",
        "http://127.0.0.1:0/?token=transport-test-marker",
        "http://127.0.0.1:0/#transport-test-marker",
        "http://192.0.2.1:0",
        "ftp://localhost",
        "https:///missing-authority",
    ] {
        assert_eq!(health(base).status.code(), Some(3));
    }
}

fn serve(scheme: &str, handler: impl FnOnce(std::net::TcpStream) + Send + 'static) -> Output {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("{scheme}://{}/atrium/", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        handler(stream);
    });
    let output = health(&base);
    assert_ne!(output.status.code(), Some(3), "valid base rejected");
    worker.join().unwrap();
    output
}

#[test]
fn https_starts_tls_and_fails_closed_on_handshake_failure() {
    let output = serve("https", |mut stream| {
        let mut prefix = [0; 2];
        stream.read_exact(&mut prefix).unwrap();
        assert_eq!(prefix, [0x16, 0x03]);
    });
    assert_eq!(output.status.code(), Some(5));
}

fn http(response: &str) -> Output {
    let response = response.to_owned();
    serve("http", move |mut stream| {
        let mut lines = BufReader::new(&stream).lines().map(Result::unwrap);
        assert_eq!(lines.next().unwrap(), "GET /atrium/health/ready HTTP/1.1");
        let mut authenticated = false;
        for line in lines.take_while(|line| !line.is_empty()) {
            authenticated |= line.eq_ignore_ascii_case(&format!("Authorization: Bearer {MARKER}"));
        }
        assert!(authenticated);
        stream.write_all(response.as_bytes()).unwrap();
    })
}

#[test]
fn loopback_preserves_prefix_and_bearer_and_decodes_chunks() {
    let output = http("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n0\r\n\r\n");
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), "{}");
}

#[test]
fn redirect_is_an_api_error_without_following_or_printing_location() {
    let output = http(
        "HTTP/1.1 307 Temporary Redirect\r\nLocation: /transport-test-marker\r\nContent-Length: 0\r\n\r\n",
    );
    assert_eq!(output.status.code(), Some(4));
    assert!(String::from_utf8_lossy(&output.stderr).contains("307"));
}

#[test]
fn oversized_response_is_rejected_before_reading_body() {
    let output = http("HTTP/1.1 200 OK\r\nContent-Length: 16777217\r\n\r\n");
    assert_eq!(output.status.code(), Some(5));
    assert!(String::from_utf8_lossy(&output.stderr).contains("too large"));
}

#[test]
fn chunked_error_is_bounded_without_content_length() {
    let output = http(&format!(
        "HTTP/1.1 400 Bad Request\r\nTransfer-Encoding: chunked\r\n\r\n10001\r\n{}\r\n0\r\n\r\n",
        "x".repeat(65537)
    ));
    assert_eq!(output.status.code(), Some(5));
    assert!(String::from_utf8_lossy(&output.stderr).contains("too large"));
    assert!(output.stderr.len() < 256);
}
