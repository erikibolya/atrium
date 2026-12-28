//! Test-only process and IPC harness for the updater module, with loopback TLS.
//! Windows rejects a signed text file. Linux replaces a disposable copy of the test process.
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
#[cfg(windows)]
fn ipc_verifies_https_release_requires_hidden_window_consent_and_recovers_if_nsis_cannot_start() {
    exercise_ipc(WINDOWS);
}

#[test]
#[cfg(target_os = "linux")]
fn ipc_verifies_https_release_requires_hidden_window_consent_and_restarts_the_signed_elf() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::path::Path;

    let exe = std::env::current_exe().unwrap();
    let relative = ".local/opt/atrium/atrium-desktop";
    if let Some(home) = std::env::var_os("ATRIUM_UPDATER_TEST_HOME") {
        assert_eq!(Path::new(&home).join(relative), exe);
        assert_eq!(std::env::var_os("HOME").unwrap(), home);
        assert!(Path::new(&home).starts_with(std::env::temp_dir()));
        exercise_ipc(LINUX);
        panic!("a successful Linux update must replace the process");
    }
    let home = tempfile::tempdir().unwrap();
    let copy = home.path().join(relative);
    let dir = copy.parent().unwrap();
    fs::create_dir_all(dir).unwrap();
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    fs::copy(&exe, &copy).unwrap();
    fs::set_permissions(&copy, fs::Permissions::from_mode(0o700)).unwrap();
    let old_inode = copy.metadata().unwrap().ino();
    let rust = Command::new("rustc")
        .args(["--print", "sysroot"])
        .output()
        .unwrap();
    assert!(rust.status.success());
    let rustc = Path::new(std::str::from_utf8(&rust.stdout).unwrap().trim()).join("bin/rustc");
    let child = Command::new(&copy)
        .args([
            "--exact",
            std::thread::current().name().unwrap(),
            "--nocapture",
        ])
        .env("HOME", home.path())
        .env("ATRIUM_UPDATER_TEST_HOME", home.path())
        .env("ATRIUM_UPDATER_TEST_RUSTC", rustc)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let result = child.wait_with_output().unwrap();
    let output = String::from_utf8(result.stdout).unwrap();
    assert!(
        result.status.success() && output.contains(&format!("Updated Atrium fixture PID {pid}")),
        "{output}"
    );
    assert_eq!(
        copy.with_extension("previous").metadata().unwrap().ino(),
        old_inode
    );
    assert_ne!(copy.metadata().unwrap().ino(), old_inode);
    assert_eq!(copy.metadata().unwrap().mode() & 0o7777, 0o700);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
    let version = Command::new(copy).arg("--version").output().unwrap();
    assert!(version.status.success());
    let version: Value = serde_json::from_slice(&version.stdout).unwrap();
    assert_eq!(version["version"], "1000.0.0-dev.1");
    assert_eq!(version["build_commit"], "a".repeat(40));
}

fn exercise_ipc(target: DesktopTarget) {
    let mut server = TestServer(
        Command::new("node")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../scripts/desktop-release/tests/updater-server.mjs"
            ))
            .arg(target.key())
            .args(std::env::var_os("ATRIUM_UPDATER_TEST_RUSTC"))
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
    let mut source =
        Source::from_config(&cfg, UpdateChannel::Dev, info["base"].as_str(), target).unwrap();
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
    let name = target.filename(&release.version);
    let directory = std::path::Path::new(info["outDir"].as_str().unwrap());
    let payload = fs::read(directory.join(&name)).unwrap();
    if target == WINDOWS {
        assert_eq!(payload, PAYLOAD);
    } else {
        let expected = crate::updater::ChannelUpdateExpectation {
            channel: UpdateChannel::Dev,
            current_version: "0.1.0",
            expected_version: Some(&release.version),
            expected_commit: Some(&release.commit),
            target: target.key(),
        };
        let verified = crate::updater::verify_channel_manifest(
            &serde_json::to_string(&release).unwrap(),
            &expected,
            &source.key,
            &payload,
        )
        .unwrap();
        assert_eq!(verified.commit, release.commit);
        assert_eq!(verified.target, LINUX.key());
    }
    let verify = |commit: &str| {
        verify_staged_release(
            directory,
            UpdateChannel::Dev,
            &release.version,
            commit,
            source.base.as_str(),
            &source.key,
            target,
        )
    };
    assert_eq!(verify(&"a".repeat(40)), Ok(()));
    assert_eq!(verify(&"b".repeat(40)), Err(Reject::CommitMismatch));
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
        .target(target.key())
        .build()
        .unwrap()
        .restore_update(serde_json::to_value(&release).unwrap())
        .unwrap()
        .unwrap();
    update
        .verify(&payload)
        .expect("pinned plugin verifies the exact signed test bytes");
    assert!(update.verify(b"changed").is_err());
    let startup = json!({"startup":true});
    assert_eq!(
        invoke(&brief, "updater_check", startup.clone()).unwrap_err()["code"],
        "update_busy"
    );
    let status = invoke(&hub, "updater_check", json!({"startup":target == LINUX})).unwrap();
    assert_eq!(status["check_on_startup"], target == LINUX);
    assert_eq!(
        invoke(&hub, "updater_check", startup).unwrap_err()["code"],
        "update_busy"
    );
    assert_eq!(fetch("/corrupt-next", 10).unwrap(), b"OK");
    let corrupt = json!({"offerId":status["offer"]["id"]});
    assert_eq!(
        invoke(&hub, "updater_install", corrupt).unwrap_err()["code"],
        "update_hash_mismatch"
    );
    assert!(app.state::<BackendState>().updates.begin_work().is_ok());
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
        assert_eq!(status["offer"]["size_bytes"], payload.len());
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
        assert_eq!(files.last().unwrap(), &name);
        let state = app.state::<BackendState>();
        assert!(!state.is_exit_requested());
        assert!(state.updates.begin_work().is_ok());
    }
}
