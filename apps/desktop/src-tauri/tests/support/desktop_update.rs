//! Test-only process and IPC harness for the updater module, with loopback TLS.
//! A signed text payload reaches the plugin's invalid-format guard, never a Windows installer.
use super::*;
use crate::auth::MemoryCredentialBackend;
use crate::capture::CaptureState;
use crate::updater::native::Channel;
use crate::BackendState;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Arc};
use tauri::test::{
    get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY,
};
use tauri::{
    ipc::CallbackFn, webview::InvokeRequest, Listener, Manager, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_updater::UpdaterExt;

struct TestServer(Child);

impl Drop for TestServer {
    fn drop(&mut self) {
        // Closing the pipe releases the fixture's listener and its private staging directory.
        self.0.stdin.take();
        let _ = self.0.wait();
    }
}

fn invoke(window: &WebviewWindow<MockRuntime>, command: &str, body: Value) -> Result<Value, Value> {
    get_ipc_response(
        window,
        InvokeRequest {
            cmd: command.to_owned(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: window.url().expect("local updater window URL"),
            body: tauri::ipc::InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_owned(),
        },
    )
    .map(|body| body.deserialize().unwrap())
}

#[test]
fn ipc_verifies_https_release_requires_hidden_window_consent_and_recovers_if_nsis_cannot_start() {
    let mut server = TestServer(
        Command::new("node")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../scripts/desktop-release/tests/updater-server.mjs"
            ))
            .stdout(Stdio::piped())
            .stdin(Stdio::piped())
            .spawn()
            .expect("Node 24 and OpenSSL for HTTPS fixture"),
    );
    let mut line = String::new();
    BufReader::new(server.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let info: Value = serde_json::from_str(&line).expect("loopback HTTPS fixture started");
    let mut cfg = config();
    cfg["pubkey"] = info["pubkey"].clone();
    cfg["endpoints"] = json!([info["endpoint"]]);
    let mut source = Source::from_config(&cfg, UpdateChannel::Dev, info["base"].as_str()).unwrap();
    assert_eq!(source.endpoint.host_str(), Some("127.0.0.1"));
    let cert = reqwest::Certificate::from_pem(info["cert"].as_str().unwrap().as_bytes()).unwrap();
    let client = client_builder()
        .no_proxy()
        .tls_certs_only([cert])
        .build()
        .unwrap();
    let origin = source.endpoint.clone();
    source.client = client.clone();
    let block = tauri::async_runtime::block_on;
    let release = block(source.check("0.1.0")).unwrap().unwrap();
    assert!(block(source.check(&release.version)).unwrap().is_none());
    assert_eq!(
        block(source.check("1001.0.0")).unwrap_err(),
        Reject::NotNewer
    );
    let fetch = |path, limit| {
        tauri::async_runtime::block_on(get(
            &client,
            &origin.join(path).unwrap(),
            limit,
            Duration::from_secs(3),
        ))
    };
    assert_eq!(fetch("/redirect", 100), Err(Reject::InsecureEndpoint));
    assert_eq!(fetch("/missing", 100), Err(Reject::Network));
    assert_eq!(fetch("/large", 5), Err(Reject::HashMismatch));
    let requests =
        || serde_json::from_slice::<Vec<String>>(&fetch("/requests", 2048).unwrap()).unwrap();
    let mut context = mock_context(noop_assets());
    context.config_mut().plugins.0.insert("updater".into(), cfg);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(uuid::Uuid::new_v4().to_string());
    let app = mock_builder()
        .manage(Channel(Ok(source)))
        .manage(BackendState::new(
            path.clone(),
            Arc::new(MemoryCredentialBackend::new()),
        ))
        .manage(CaptureState::new(path))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            crate::updater::native::updater_check,
            crate::updater::native::updater_install,
            crate::updater::native::updater_ready,
        ])
        .build(context)
        .unwrap();
    let hub = WebviewWindowBuilder::new(&app, "hub", Default::default())
        .build()
        .unwrap();
    let brief = WebviewWindowBuilder::new(&app, "brief", Default::default())
        .visible(false)
        .build()
        .unwrap();
    let update = app
        .updater_builder()
        .target(PLATFORM_WINDOWS_NSIS)
        .build()
        .unwrap()
        .restore_update(serde_json::to_value(&release).unwrap())
        .unwrap()
        .unwrap();
    update
        .verify(PAYLOAD)
        .expect("pinned plugin verifies the signed non-executable test bytes");
    assert!(update.verify(b"changed").is_err());
    let (tx, rx) = mpsc::channel();
    app.listen("atrium://prepare-update", move |event| {
        tx.send(serde_json::from_str::<String>(event.payload()).unwrap())
            .unwrap();
    });
    for (reply, reason) in [
        (None, "update_work_pending"),
        (Some(false), "update_work_pending"),
        (Some(true), "update_install_failed"),
    ] {
        let before = requests().len();
        let status = invoke(&hub, "updater_check", json!({})).unwrap();
        assert_eq!(status["status"], "update_available");
        assert_eq!(status["offer"]["version"], release.version);
        assert_eq!(status["offer"]["size_bytes"], PAYLOAD.len());
        assert!(!status.to_string().contains("https://"));
        assert!(!status
            .to_string()
            .contains(info["pubkey"].as_str().unwrap()));
        assert_eq!(
            requests().len(),
            before + 2,
            "check only fetches the two metadata files"
        );
        let install = json!({"offerId":status["offer"]["id"]});
        assert_eq!(
            invoke(&brief, "updater_install", install.clone()).unwrap_err()["code"],
            "update_expired"
        );
        std::thread::scope(|scope| {
            let result = scope.spawn(|| invoke(&hub, "updater_install", install.clone()));
            let id = rx
                .recv_timeout(Duration::from_secs(5))
                .expect("native preparation");
            assert_eq!(
                invoke(&hub, "updater_check", json!({})).unwrap_err()["code"],
                "update_busy"
            );
            assert_eq!(
                invoke(
                    &brief,
                    "updater_ready",
                    json!({"requestId":"wrong", "ready":true})
                )
                .unwrap_err()["code"],
                "update_expired"
            );
            invoke(&hub, "updater_ready", json!({"requestId":id, "ready":true})).unwrap();
            if let Some(saved) = reply {
                invoke(
                    &brief,
                    "updater_ready",
                    json!({"requestId":id, "ready":saved}),
                )
                .unwrap();
            }
            assert_eq!(result.join().unwrap().unwrap_err()["code"], reason);
            assert_eq!(
                invoke(&hub, "updater_ready", json!({"requestId":id, "ready":true})).unwrap_err()
                    ["code"],
                "update_expired"
            );
        });
        assert_eq!(
            invoke(&hub, "updater_install", install).unwrap_err()["code"],
            "update_expired"
        );
        let files = requests();
        assert_eq!(
            files.len(),
            before + 3,
            "no second fetch of latest or repeat download"
        );
        assert_eq!(files.last().unwrap(), "Atrium_1000.0.0-dev.1_x64-setup.exe");
        let state = app.state::<BackendState>();
        assert!(!state.is_exit_requested());
        assert!(state.updates.begin_work().is_ok());
    }
}
