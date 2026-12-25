//! Only explicit opencode-go selectors on V2 use the documented Go percentage meters.
use super::OpenCodeRuntime;
use crate::protocol::timestamp_now;
use atrium_contracts::quota::{Reading, Status, Window};
use serde_json::Value;
use std::time::Duration;

pub(super) fn parse(value: &Value) -> Option<Vec<Reading>> {
    let go = value.pointer("/data/go")?;
    let observed_ms = timestamp_now().unix_millis();
    [
        ("rolling", Window::Rolling),
        ("weekly", Window::Weekly),
        ("monthly", Window::Monthly),
    ]
    .into_iter()
    .map(|(key, window)| {
        let meter = go.get(key)?;
        let pct = meter.get("percent")?.as_f64()?;
        meter.get("limited")?.as_bool()?;
        if !(0.0..=100.0).contains(&pct) {
            return None;
        }
        // Preserve up to two displayed decimal places; never infer consumption from money.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let used_bp = (pct * 100.0).round() as u16;
        // V2 UsageLimits.Meter.percent is a number with no declared increment.
        // Use the fixed wire resolution for every meter, including integral values.
        let reading = Reading {
            window,
            observed_ms,
            used_bp,
            step_bp: 1,
            reset_ms: Some(meter.get("resetsAt")?.as_i64()?),
        };
        reading.valid(observed_ms).then_some(reading)
    })
    .collect()
}

pub(crate) async fn collect(
    runtime: &dyn OpenCodeRuntime,
    directory: &std::path::Path,
    version: &str,
    model: Option<&str>,
) -> (Status, Vec<Reading>) {
    if model.is_none_or(|m| !m.starts_with("opencode-go/")) {
        return (Status::UnsupportedProvider, vec![]);
    }
    if !version.trim_start_matches('v').starts_with("2.") {
        return (Status::UnsupportedVersion, vec![]);
    }
    match tokio::time::timeout(Duration::from_millis(750), runtime.go_meters(directory)).await {
        Ok(Some(meters)) => (Status::Available, meters),
        Ok(None) => (Status::Unavailable, vec![]),
        Err(_) => (Status::Timeout, vec![]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opencode::{OpenCodeClient, OpenCodeConfig};
    use serde_json::json;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    #[tokio::test]
    async fn v2_uses_only_go_meters_and_bounds_failures() {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = OpenCodeClient::new(OpenCodeConfig::new(format!(
            "http://{}",
            server.local_addr().unwrap()
        )))
        .unwrap();
        let fixture = tokio::spawn(async move {
            let meter = json!({"percent":12.5,"limited":false,"resetsAt":timestamp_now().unix_millis()+50000});
            for value in [
                json!({"data":{"workspace":{"name":"private"},"go":{"rolling":meter,"weekly":meter,"monthly":meter},"budgets":[{"spent":99}]}}),
                json!({"data":null}),
                json!({"data":{"go":{"rolling":{"percent":101}}}}),
            ] {
                let (mut sock, _) = server.accept().await.unwrap();
                let mut buf = [0; 4096];
                let n = sock.read(&mut buf).await.unwrap();
                assert!(std::str::from_utf8(&buf[..n]).unwrap().starts_with(
                    "GET /api/experimental/usage/limits?location%5Bdirectory%5D=%2Fa%20b "
                ));
                let body = value.to_string();
                sock.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
            }
            let (_sock, _) = server.accept().await.unwrap();
            std::future::pending::<()>().await;
        });
        let read =
            |version, model| collect(&client, std::path::Path::new("/a b"), version, Some(model));
        assert_eq!(
            read("0.15.0", "opencode-go/x").await.0,
            Status::UnsupportedVersion
        );
        assert_eq!(
            read("2.0.1", "openai/x").await.0,
            Status::UnsupportedProvider
        );
        let (status, meters) = read("2.0.1", "opencode-go/x").await;
        assert_eq!(status, Status::Available);
        assert_eq!(meters.len(), 3);
        assert_eq!(meters[0].used_bp, 1250);
        assert!(!serde_json::to_string(&meters).unwrap().contains("private"));
        for expected in [Status::Unavailable, Status::Unavailable, Status::Timeout] {
            assert_eq!(read("2.0.1", "opencode-go/x").await.0, expected);
        }
        fixture.abort();
    }
}
