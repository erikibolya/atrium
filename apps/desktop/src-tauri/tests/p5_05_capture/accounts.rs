//! Real desktop IPC and HTTP on loopback. No local keyring, desktop or external server.
use super::*;
use atrium_desktop_lib::auth::CredentialError;
use atrium_desktop_lib::capture::commands as capture;
use atrium_desktop_lib::capture::upload::perform_upload;
use atrium_desktop_lib::commands;
use atrium_desktop_lib::events;
use atrium_desktop_lib::identity::AccountScope;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

struct Loopback {
    address: SocketAddr,
    handle: Option<thread::JoinHandle<()>>,
}

impl Loopback {
    fn new(mut respond: impl FnMut(&str, &[u8]) -> (u16, String, Value) + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for connection in listener.incoming() {
                let mut stream = connection.unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(&stream);
                let mut headers = String::new();
                loop {
                    if reader.read_line(&mut headers).unwrap() == 0 {
                        return;
                    }
                    if headers.ends_with("\r\n\r\n") {
                        break;
                    }
                    assert!(headers.len() < 16384);
                }
                let length = headers
                    .lines()
                    .find_map(|line| {
                        line.split_once(':')
                            .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                    })
                    .map_or(0, |(_, value)| value.trim().parse::<usize>().unwrap());
                assert!(length < 65536);
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let (code, extra, response) = respond(&headers, &body);
                let json = response.to_string();
                write!(stream, "HTTP/1.1 {code} Test\r\n{extra}Content-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{json}", json.len()).unwrap();
            }
        });
        Self {
            address,
            handle: Some(handle),
        }
    }

    fn profile(&self) -> Profile {
        Profile::with_id(Some("local"), "Local", &format!("http://{}", self.address)).unwrap()
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        let _ = TcpStream::connect(self.address);
        if let Some(handle) = self.handle.take() {
            let result = handle.join();
            if !thread::panicking() {
                result.unwrap();
            }
        }
    }
}

fn desktop(
    profile: &Profile,
    keys: Arc<dyn CredentialBackend>,
) -> (tauri::App<MockRuntime>, WebviewWindow<MockRuntime>) {
    let dir = temp_dir("account-ipc");
    let state = BackendState::new(dir.clone(), keys);
    state
        .update_settings(|s| {
            s.upsert_profile(profile.clone())?;
            s.active_profile_id = Some(profile.id.clone());
            Ok(())
        })
        .unwrap();
    let app = mock_builder()
        .manage(state)
        .manage(CaptureState::new(dir))
        .invoke_handler(tauri::generate_handler![
            commands::auth_login_password,
            commands::auth_login_pat,
            commands::auth_password_forgot,
            commands::auth_password_reset,
            commands::auth_invite_accept,
            commands::auth_logout,
            commands::api_request,
            events::events_open,
            events::events_close,
            events::events_close_all,
            capture::capture_draft_list,
            capture::capture_draft_save,
            capture::capture_draft_load,
            capture::capture_draft_study,
            capture::capture_draft_delete,
            capture::capture_upload,
        ])
        .build(mock_context(noop_assets()))
        .unwrap();
    let window = WebviewWindowBuilder::new(&app, "capture", Default::default())
        .build()
        .unwrap();
    (app, window)
}

const ROUND_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31";
const SUBMITTED_AT: &str = "2026-12-16T10:00:05.000Z";

fn uploaded(account: &str) -> Value {
    let actor = json!({"kind":"user", "id":account});
    let png = tiny_png();
    json!({
        "capture": {
            "id": CAPTURE_ID, "round_id": ROUND_ID, "round_number":1, "project_id": PROJECT_ID, "task_id":null,
            "source":"desktop", "kind":"screenshot", "created_by":actor, "status":"submitted",
            "media": {"mime":"image/png", "size_bytes":png.len(),
                "sha256":format!("sha256:{}",atrium_desktop_lib::updater::sha256_hex(&png))},
        },
        "round": {
            "id": ROUND_ID, "capture_id": CAPTURE_ID, "project_id": PROJECT_ID, "task_id":null,
            "status":"submitted", "round_number":1, "submitted_at":SUBMITTED_AT, "created_by":actor,
        },
    })
}

#[test]
fn mismatched_http_success_cannot_be_used_as_an_upload_receipt() {
    let id = new_draft_id();
    let view = session(&id, "session");
    let mut replies = Vec::new();
    for (field, value) in [
        ("/capture/created_by/id", json!(new_draft_id())),
        ("/round/created_by/id", json!(new_draft_id())),
        (
            "/capture/media/sha256",
            json!(format!("sha256:{}", "a".repeat(64))),
        ),
        ("/capture/media/size_bytes", json!(1)),
        ("/capture/media/mime", json!("image/webp")),
        ("/capture/project_id", json!(new_draft_id())),
        ("/round/project_id", json!(new_draft_id())),
        ("/round/task_id", json!(TASK_ID)),
        ("/capture/task_id", json!(TASK_ID)),
        ("/capture/round_id", json!(new_draft_id())),
        ("/round/capture_id", json!(new_draft_id())),
        ("/round/status", json!("pending")),
        ("/capture/status", json!("pending")),
        ("/round/round_number", json!(2)),
        ("/capture/kind", json!("video")),
        ("/capture/source", json!("extension")),
        ("/round/submitted_at", json!("2026-02-31T12:23:34.000Z")),
        ("/round/submitted_at", Value::Null),
    ] {
        let mut reply = uploaded(&id);
        *reply.pointer_mut(field).unwrap() = value;
        replies.push(reply);
    }
    replies.push(json!({"ok":true}));
    let mut invalid_pair = uploaded(&id);
    invalid_pair["round"]["id"] = json!("invalid");
    invalid_pair["capture"]["round_id"] = json!("invalid");
    replies.push(invalid_pair);
    let mut contradictory = uploaded(&id);
    contradictory["capture_id"] = json!(new_draft_id());
    replies.push(contradictory);
    let invalid = replies.len();
    replies.push(uploaded(&id));
    let mut replies = replies.into_iter();
    let server = Loopback::new(move |headers, _| {
        if headers.starts_with("POST /api/v1/auth/login ") {
            return (200, cookies("local"), view.clone());
        }
        (200, String::new(), replies.next().unwrap())
    });
    let profile = server.profile();
    let (app, window) = desktop(&profile, Arc::new(MemoryCredentialBackend::new()));
    login(&window).unwrap();
    let scope: AccountScope = serde_json::from_value(owner(&profile, &id)).unwrap();
    let state = app.state::<BackendState>();
    let upload = || {
        tauri::async_runtime::block_on(perform_upload(None, &state, &scope, valid_upload_request()))
    };
    for _ in 0..invalid {
        assert_eq!(upload().unwrap_err().code, "invalid_server_response");
    }
    assert_eq!(upload().unwrap(), uploaded(&id));
}

#[test]
fn upload_requires_a_current_once_only_reservation_in_the_originating_window() {
    let id = new_draft_id();
    let view = session(&id, "session");
    let response = uploaded(&id);
    let sends = Arc::new(AtomicU64::default());
    let seen = sends.clone();
    let server = Loopback::new(move |headers, _| {
        if headers.starts_with("POST /api/v1/auth/login ") {
            return (200, cookies("local"), view.clone());
        }
        seen.fetch_add(1, Ordering::SeqCst);
        (200, String::new(), response.clone())
    });
    let profile = server.profile();
    let (app, first) = desktop(&profile, Arc::new(MemoryCredentialBackend::new()));
    let other = WebviewWindowBuilder::new(&app, "hub", Default::default())
        .build()
        .unwrap();
    login(&first).unwrap();
    let identity = owner(&profile, &id);
    let draft_id = new_draft_id();
    let mut draft = draft_value(&draft_id, &tiny_png());
    let metadata = valid_metadata();
    draft["url"] = json!("");
    for field in ["annotations", "summary", "page_title"] {
        draft[field] = metadata[field].clone();
    }
    let trace = draft["trace_json"].as_str().unwrap().as_bytes().to_vec();
    let save = |value: &Value, revision: &Value| {
        invoke(
            &first,
            "capture_draft_save",
            json!({
                "owner":identity, "draft":value, "expectedRevision":revision,
            }),
        )
        .unwrap()
    };
    let queued = save(&draft, &Value::Null);
    draft["upload_state"] = json!("uploading");
    let uploading = save(&draft, &queued["revision"]);
    let send = |window: &WebviewWindow<MockRuntime>, revision: &Value, request: &Value| {
        invoke(
            window,
            "capture_upload",
            json!({
                "owner":identity, "draftId":draft_id, "expectedRevision":revision, "request":request,
            }),
        )
    };
    let request = json!({
        "project_id":PROJECT_ID, "task_id":null, "idempotency_key":draft["idempotency_key"],
        "media_mime":"image/png", "media_base64":base64::encode(&tiny_png()),
        "metadata":metadata, "trace_base64":base64::encode(&trace),
    });
    let revision = &uploading["revision"];
    let mut completed = draft.clone();
    completed["upload_state"] = json!("uploaded");
    completed["receipt"] = json!({
        "capture_id":CAPTURE_ID, "round_id":ROUND_ID, "round_number":1, "submitted_at":SUBMITTED_AT
    });
    let complete = |candidate: &Value| {
        invoke(
            &first,
            "capture_draft_save",
            json!({
                "owner": identity, "draft": candidate, "expectedRevision": revision,
            }),
        )
    };
    assert_eq!(complete(&completed).unwrap_err()["code"], "draft_changed");
    assert_eq!(
        send(&other, revision, &request).unwrap_err()["code"],
        "draft_busy"
    );
    assert_eq!(
        send(&first, &queued["revision"], &request).unwrap_err()["code"],
        "draft_changed"
    );
    for (field, value) in [
        ("project_id", json!(new_draft_id())),
        (
            "idempotency_key",
            json!(format!("desktop-capture:{}", new_draft_id())),
        ),
        (
            "media_base64",
            json!(base64::encode(&[tiny_png(), vec![1]].concat())),
        ),
        ("trace_base64", json!(base64::encode(b"{}"))),
        ("trace_base64", Value::Null),
    ] {
        let mut bad = request.clone();
        bad[field] = value;
        assert_eq!(
            send(&first, revision, &bad).unwrap_err()["code"],
            "draft_changed"
        );
    }
    for (field, value) in [
        ("summary", json!("A different note")),
        ("url", json!("https://example.test/unrelated")),
        ("annotations", json!([{"note":"unrelated"}])),
        ("media", json!({"width":1,"height":1})),
        ("run_id", json!(new_draft_id())),
    ] {
        let mut bad = request.clone();
        bad["metadata"][field] = value;
        assert_eq!(
            send(&first, revision, &bad).unwrap_err()["code"],
            "draft_changed"
        );
    }
    assert_eq!(sends.load(Ordering::SeqCst), 0);
    assert_eq!(
        send(&first, revision, &request).unwrap()["capture"]["id"],
        CAPTURE_ID
    );
    assert_eq!(
        send(&first, revision, &request).unwrap_err()["code"],
        "draft_busy"
    );
    let mut replay = draft.clone();
    replay["upload_state"] = json!("queued");
    assert_eq!(complete(&replay).unwrap_err()["code"], "draft_changed");
    for (field, value) in [
        ("capture_id", json!(new_draft_id())),
        ("round_id", json!(new_draft_id())),
        ("round_number", json!(2)),
        ("submitted_at", Value::Null),
    ] {
        let mut wrong = completed.clone();
        wrong["receipt"][field] = value;
        assert_eq!(complete(&wrong).unwrap_err()["code"], "draft_changed");
    }
    let saved = complete(&completed).unwrap();
    let persisted = invoke(
        &other,
        "capture_draft_load",
        json!({"owner":identity, "draftId":draft_id}),
    )
    .unwrap();
    assert_eq!(persisted["draft"]["receipt"], completed["receipt"]);
    assert_eq!(persisted["revision"], saved["revision"]);
    assert_eq!(persisted["upload_active"], false);
    // The creation request survives an ambiguous response. Its private
    // metadata cannot be edited through the draft schema or copied to exports.
    let study = |owner: &Value, capture: &str, rev: &Value, operation: Value| {
        invoke(
            &other,
            "capture_draft_study",
            json!({
                "owner":owner, "draftId":draft_id, "captureId":capture,
                "expectedRevision":rev, "operation":operation,
            }),
        )
    };
    let begin = || json!({"kind":"begin"});
    let initial = &saved["revision"];
    let wrong = owner(&profile, &new_draft_id());
    assert_eq!(
        study(&wrong, CAPTURE_ID, initial, begin()).unwrap_err()["code"],
        "account_changed"
    );
    assert_eq!(
        study(&identity, &new_draft_id(), initial, begin()).unwrap_err()["code"],
        "draft_changed"
    );
    let started = study(&identity, CAPTURE_ID, initial, begin()).unwrap();
    assert_ne!(started["revision"], *initial);
    let pending = &started["revision"];
    assert_eq!(
        study(&identity, CAPTURE_ID, initial, begin()).unwrap_err()["code"],
        "draft_changed"
    );
    assert_eq!(
        study(&identity, CAPTURE_ID, pending, begin()).unwrap(),
        started
    );
    for operation in [
        json!({"kind":"replace_expired"}),
        json!({"kind":"confirm","request_id":new_draft_id()}),
    ] {
        assert_eq!(
            study(&identity, CAPTURE_ID, pending, operation).unwrap_err()["code"],
            "draft_changed"
        );
    }
    let reload = || {
        invoke(
            &first,
            "capture_draft_load",
            json!({"owner":identity,"draftId":draft_id}),
        )
        .unwrap()
    };
    let outstanding = reload();
    assert_eq!(outstanding["revision"], *pending);
    assert_eq!(outstanding["draft"], persisted["draft"]);
    assert!(!outstanding
        .to_string()
        .contains(started["request_id"].as_str().unwrap()));
    let confirmed = study(
        &identity,
        CAPTURE_ID,
        pending,
        json!({"kind":"confirm","request_id":started["request_id"]}),
    )
    .unwrap();
    assert_ne!(confirmed["revision"], *pending);
    let next = study(&identity, CAPTURE_ID, &confirmed["revision"], begin()).unwrap();
    assert_ne!(next["request_id"], started["request_id"]);
    assert_eq!(reload()["draft"], persisted["draft"]);
    invoke(
        &first,
        "capture_draft_delete",
        json!({
            "owner":identity, "draftId":draft_id, "expectedRevision":next["revision"],
        }),
    )
    .unwrap();
    assert_eq!(
        send(&first, revision, &request).unwrap_err()["code"],
        "draft_changed"
    );
    assert_eq!(sends.load(Ordering::SeqCst), 1);
}

#[test]
fn draft_mutations_require_the_saved_revision_even_with_identical_timestamps() {
    let id = new_draft_id();
    let view = session(&id, "session");
    let server = Loopback::new(move |_, _| (200, cookies("local"), view.clone()));
    let profile = server.profile();
    let (app, first) = desktop(&profile, Arc::new(MemoryCredentialBackend::new()));
    let other = WebviewWindowBuilder::new(&app, "hub", Default::default())
        .build()
        .unwrap();
    login(&first).unwrap();
    let identity = owner(&profile, &id);
    let draft_id = new_draft_id();
    let original = draft_value(&draft_id, &tiny_png());
    let save = |window: &WebviewWindow<MockRuntime>, draft: &Value, revision: &Value| {
        invoke(
            window,
            "capture_draft_save",
            json!({
                "owner":identity, "draft":draft, "expectedRevision":revision,
            }),
        )
    };
    let load = |window: &WebviewWindow<MockRuntime>| {
        invoke(
            window,
            "capture_draft_load",
            json!({"owner":identity,"draftId":draft_id}),
        )
        .unwrap()
    };
    let delete = |window: &WebviewWindow<MockRuntime>, revision: &Value| {
        invoke(
            window,
            "capture_draft_delete",
            json!({
                "owner":identity, "draftId":draft_id, "expectedRevision":revision,
            }),
        )
    };
    let saved = save(&first, &original, &Value::Null).unwrap();
    let study = invoke(
        &first,
        "capture_draft_study",
        json!({
            "owner":identity, "draftId":draft_id, "captureId":CAPTURE_ID,
            "expectedRevision":saved["revision"], "operation":{"kind":"begin"},
        }),
    );
    assert_eq!(study.unwrap_err()["code"], "draft_changed");
    let mut next = original.clone();
    next["summary"] = json!("Second window");
    assert_eq!(
        save(&other, &next, &Value::Null).unwrap_err()["code"],
        "draft_changed"
    );
    let before = load(&other);
    assert!(saved["revision"].is_string());
    assert_eq!(saved["revision"], before["revision"]);
    assert_eq!(before["draft"]["draft_id"], draft_id);
    next.as_object_mut().unwrap().remove("media_data_url");
    let updated = save(&other, &next, &before["revision"]).unwrap();
    assert_ne!(saved["revision"], updated["revision"]);
    assert_eq!(
        save(&first, &original, &saved["revision"]).unwrap_err()["code"],
        "draft_changed"
    );
    assert_eq!(
        delete(&first, &saved["revision"]).unwrap_err()["code"],
        "draft_changed"
    );
    let persisted = load(&first);
    assert_eq!(persisted["draft"]["summary"], "Second window");
    assert_eq!(
        persisted["draft"]["media_data_url"],
        original["media_data_url"]
    );
    assert_eq!(persisted["draft"]["updated_at"], original["updated_at"]);
    let mut replacement = original.clone();
    let mut bytes = tiny_png();
    bytes[10] ^= 1;
    replacement["media_data_url"] = json!(png_data_url(&bytes));
    assert_eq!(
        save(&first, &replacement, &updated["revision"]).unwrap_err()["code"],
        "draft_media_changed"
    );
    assert_eq!(load(&other), persisted);
    delete(&other, &updated["revision"]).unwrap();
    assert!(load(&first).is_null());
    assert_eq!(
        save(&first, &original, &updated["revision"]).unwrap_err()["code"],
        "draft_changed"
    );
    let recreated = save(&first, &original, &Value::Null).unwrap();
    assert_ne!(recreated["revision"], saved["revision"]);
    assert_eq!(
        delete(&first, &saved["revision"]).unwrap_err()["code"],
        "draft_changed"
    );
}

#[test]
fn a_second_window_cannot_reclaim_an_active_capture_upload() {
    let id = new_draft_id();
    let view = session(&id, "session");
    let server = Loopback::new(move |_, _| (200, cookies("local"), view.clone()));
    let profile = server.profile();
    let (app, first) = desktop(&profile, Arc::new(MemoryCredentialBackend::new()));
    let other = WebviewWindowBuilder::new(&app, "hub", Default::default())
        .build()
        .unwrap();
    login(&first).unwrap();
    let identity = owner(&profile, &id);
    let draft_id = new_draft_id();
    let mut draft = draft_value(&draft_id, &tiny_png());
    let save = |window: &WebviewWindow<MockRuntime>, draft: &Value, revision: &Value| {
        invoke(
            window,
            "capture_draft_save",
            json!({
                "owner":identity, "draft":draft, "expectedRevision":revision,
            }),
        )
    };
    let queued = save(&first, &draft, &Value::Null).unwrap();
    draft["upload_state"] = json!("uploading");
    let upload = save(&first, &draft, &queued["revision"]).unwrap();
    let load = || {
        invoke(
            &other,
            "capture_draft_load",
            json!({"owner":identity,"draftId":draft_id}),
        )
        .unwrap()
    };
    let active = load();
    assert_eq!(active["upload_active"], true);
    assert_eq!(active["draft"]["upload_state"], "uploading");
    let items = invoke(&other, "capture_draft_list", json!({"owner":identity})).unwrap();
    assert_eq!(items[0]["project_id"], PROJECT_ID);
    assert_eq!(items[0]["upload_active"], true);
    assert_eq!(items[0]["revision"], upload["revision"]);
    assert!(!items.to_string().contains("media_data_url"));
    draft["upload_state"] = json!("queued");
    assert_eq!(
        save(&other, &draft, &upload["revision"]).unwrap_err()["code"],
        "draft_busy"
    );
    assert_eq!(load(), active);
    save(&first, &draft, &upload["revision"]).unwrap();
    assert_eq!(load()["upload_active"], false);
    assert_eq!(load()["draft"]["upload_state"], "queued");
}

fn session(account: &str, kind: &str) -> Value {
    json!({
        "account":{"id":account, "status":"active"},
        "principal":{"kind":kind, "account_id":account},
    })
}

fn owner(profile: &Profile, account: &str) -> Value {
    json!({"profileId":profile.id, "serverUrl":profile.server_url, "accountId":account})
}

fn cookies(value: &str) -> String {
    format!("Set-Cookie: atrium_session=test-{value}; HttpOnly\r\nSet-Cookie: atrium_csrf=test-{value}-csrf\r\n")
}

fn login(window: &WebviewWindow<MockRuntime>) -> Result<Value, Value> {
    let profile = window
        .state::<BackendState>()
        .settings()
        .profile("local")
        .unwrap()
        .clone();
    invoke(
        window,
        "auth_login_password",
        json!({
            "profileId":"local", "serverUrl":profile.server_url, "email":"account@example.test", "password":"fixture",
        }),
    )
}

#[test]
fn pending_login_cannot_override_a_new_login_logout_or_profile_edit() {
    use std::sync::mpsc::channel;
    for action in ["login", "logout", "edit"] {
        let (seen, arrived) = channel();
        let (release, resume) = channel();
        let first_view = session(&new_draft_id(), "session");
        let first = Loopback::new(move |headers, _| {
            assert!(headers.starts_with("POST /api/v1/auth/login "));
            seen.send(()).unwrap();
            resume.recv_timeout(Duration::from_secs(8)).unwrap();
            (200, cookies("old"), first_view.clone())
        });
        let second_view = session(&new_draft_id(), "pat");
        let second = Loopback::new(move |headers, _| {
            assert!(headers.starts_with("GET /api/v1/auth/me "));
            (200, String::new(), second_view.clone())
        });
        let keys = Arc::new(MemoryCredentialBackend::new());
        let (app, window) = desktop(&first.profile(), keys.clone());
        let other = WebviewWindowBuilder::new(&app, "hub", Default::default())
            .build()
            .unwrap();
        let state = app.state::<BackendState>();
        let second_url = second.profile().server_url;
        let pending = thread::spawn(move || login(&other));
        arrived.recv_timeout(Duration::from_secs(8)).unwrap();
        match action {
            "login" => {
                state
                    .update_settings(|s| {
                        s.upsert_profile(
                            Profile::with_id(Some("next"), "Next", &second_url).unwrap(),
                        )
                    })
                    .unwrap();
                let result = invoke(&window, "auth_login_pat", json!({
                    "profileId":"next","serverUrl":second_url,"token":format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
                })).unwrap();
                assert_eq!(result["status"], "authenticated");
            }
            "logout" => {
                invoke(
                    &window,
                    "auth_logout",
                    json!({"profileId":"local","revoke":false}),
                )
                .unwrap();
            }
            _ => {
                commands::save_profile(
                    &state,
                    commands::ProfileInput {
                        id: Some("local".into()),
                        name: "Changed".into(),
                        server_url: second_url,
                    },
                )
                .unwrap();
            }
        }
        release.send(()).unwrap();
        let result = pending.join().unwrap();
        assert!(result.is_err(), "stale login after {action}");
        assert_eq!(result.unwrap_err()["code"], "account_changed");
        assert!(keys.get("local").unwrap().is_none());
        assert_eq!(keys.get("next").unwrap().is_some(), action == "login");
        assert_eq!(
            state.settings().active_profile_id.as_deref(),
            Some(if action == "login" { "next" } else { "local" })
        );
    }
}

#[test]
fn sign_in_and_recovery_only_submit_to_the_origin_shown_to_the_user() {
    let requests = Arc::new(AtomicU64::default());
    let count = requests.clone();
    let server = Loopback::new(move |_, _| {
        count.fetch_add(1, Ordering::SeqCst);
        (401, String::new(), json!({}))
    });
    let (_app, window) = desktop(&server.profile(), Arc::new(MemoryCredentialBackend::new()));
    for command in [
        "auth_login_pat",
        "auth_login_password",
        "auth_password_forgot",
        "auth_password_reset",
        "auth_invite_accept",
    ] {
        let result = invoke(
            &window,
            command,
            json!({
                "profileId":"local","serverUrl":"https://previous.example.test",
                "email":"account@example.test","password":"fixture", "displayName":"Fixture",
                "newPassword":"fixture", "token":format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
            }),
        );
        assert_eq!(result.unwrap_err()["code"], "account_changed", "{command}");
    }
    assert_eq!(requests.load(Ordering::SeqCst), 0);
}

#[test]
fn stale_logout_cannot_revoke_another_account_in_the_same_profile() {
    let active = new_draft_id();
    let view = session(&active, "session");
    let requests = Arc::new(AtomicU64::default());
    let count = requests.clone();
    let server = Loopback::new(move |_, _| {
        count.fetch_add(1, Ordering::SeqCst);
        (200, cookies("current"), view.clone())
    });
    let profile = server.profile();
    let keys = Arc::new(MemoryCredentialBackend::new());
    let (_app, window) = desktop(&profile, keys.clone());
    login(&window).unwrap();
    let result = invoke(
        &window,
        "auth_logout",
        json!({
            "profileId":"local","owner":owner(&profile, &new_draft_id()), "revoke":true
        }),
    );
    assert_eq!(result.unwrap_err()["code"], "account_changed");
    assert_eq!(requests.load(Ordering::SeqCst), 1);
    assert!(keys.get("local").unwrap().is_some());
    assert_eq!(
        invoke(
            &window,
            "capture_draft_list",
            json!({"owner":owner(&profile,&active)})
        )
        .unwrap(),
        json!([])
    );
}

#[test]
fn sse_checks_ownership_before_connecting_and_again_on_receiving_headers() {
    for status in [200, 401, 403] {
        let id = new_draft_id();
        let view = session(&id, "session");
        let keys = Arc::new(MemoryCredentialBackend::new());
        let keystore = keys.clone();
        let replacement = StoredCredential::Pat {
            token: format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
        };
        let next = replacement.clone();
        let streams = Arc::new(AtomicU64::default());
        let count = streams.clone();
        let server = Loopback::new(move |headers, _| {
            if headers.starts_with("POST /api/v1/auth/login ") {
                return (200, cookies("login"), view.clone());
            }
            assert!(headers.starts_with("GET /api/v1/me/events "));
            assert!(headers.to_ascii_lowercase().contains("last-event-id: 7"));
            count.fetch_add(1, Ordering::SeqCst);
            keystore.set("local", &next).unwrap();
            (status, String::new(), json!({}))
        });
        let profile = server.profile();
        let (app, window) = desktop(&profile, keys.clone());
        login(&window).unwrap();
        let open = |account: &str| {
            invoke(
                &window,
                "events_open",
                json!({
                    "onEvent":"__CHANNEL__:17", "owner":owner(&profile,account),
                    "request":{"profile_id":"local","stream_id":"test:account","path":"/api/v1/me/events","last_event_id":7}
                }),
            )
        };
        assert_eq!(
            open(&new_draft_id()).unwrap_err()["code"],
            "account_changed"
        );
        assert_eq!(streams.load(Ordering::SeqCst), 0);
        assert_eq!(
            open(&id).unwrap_err()["code"],
            "account_changed",
            "late status {status}"
        );
        assert!(app.state::<BackendState>().streams().is_empty());
        assert_eq!(keys.get("local").unwrap(), Some(replacement));
        assert_eq!(streams.load(Ordering::SeqCst), 1);
    }
}

fn pending_stream() -> tokio::task::AbortHandle {
    tauri::async_runtime::block_on(async {
        tokio::spawn(std::future::pending::<()>()).abort_handle()
    })
}

#[derive(Default)]
struct LockedRemoval {
    keys: MemoryCredentialBackend,
    locked: AtomicBool,
    unreadable: AtomicBool,
}

impl CredentialBackend for LockedRemoval {
    fn kind(&self) -> &'static str {
        "memory"
    }

    fn get(&self, id: &str) -> Result<Option<StoredCredential>, CredentialError> {
        if self.unreadable.load(Ordering::SeqCst) {
            return Err(CredentialError {
                code: "keyring_unavailable",
                message: "Cannot read the test keyring.",
            });
        }
        self.keys.get(id)
    }

    fn set(&self, id: &str, credential: &StoredCredential) -> Result<(), CredentialError> {
        self.keys.set(id, credential)
    }

    fn delete(&self, id: &str) -> Result<(), CredentialError> {
        if self.locked.load(Ordering::SeqCst) {
            return Err(CredentialError {
                code: "keyring_unavailable",
                message: "Locked for test.",
            });
        }
        self.keys.delete(id)
    }
}

#[test]
fn unreadable_keyring_cannot_restore_an_account_during_logout_or_revocation() {
    for stage in ["before", "after", "revoked"] {
        let keys = Arc::new(LockedRemoval::default());
        let keyring = keys.clone();
        let id = new_draft_id();
        let view = session(&id, "session");
        let calls = Arc::new(AtomicU64::default());
        let count = calls.clone();
        let server = Loopback::new(move |headers, _| {
            count.fetch_add(1, Ordering::SeqCst);
            if headers.starts_with("POST /api/v1/auth/logout ") {
                keyring.unreadable.store(true, Ordering::SeqCst);
                return (200, String::new(), json!({"logged_out":true}));
            }
            if headers.starts_with("GET /api/v1/projects ") {
                keyring.unreadable.store(true, Ordering::SeqCst);
                return (401, String::new(), json!({}));
            }
            (200, cookies("local"), view.clone())
        });
        let profile = server.profile();
        let (app, window) = desktop(&profile, keys.clone());
        login(&window).unwrap();
        let state = app.state::<BackendState>();
        state
            .streams()
            .insert("test", &profile.id, pending_stream())
            .unwrap();
        let owner = owner(&profile, &id);
        if stage == "revoked" {
            let result = invoke(&window, "api_request", json!({
                "owner":owner, "profileId":"local", "request":{"method":"GET","path":"/api/v1/projects"},
            })).unwrap();
            assert_eq!(result["status"], 401);
        } else {
            keys.unreadable.store(stage == "before", Ordering::SeqCst);
            let result = invoke(
                &window,
                "auth_logout",
                json!({"profileId":"local","owner":owner,"revoke":false}),
            );
            assert_eq!(result.unwrap_err()["code"], "keyring_unavailable");
        }
        keys.unreadable.store(false, Ordering::SeqCst);
        assert!(state.streams().is_empty(), "{stage}: stale subscriptions");
        let status =
            tauri::async_runtime::block_on(commands::compute_auth_status(None, &state, &profile));
        assert_eq!(status.status, "keyring_unavailable", "{stage}");
        assert_eq!(status.error.unwrap().code, "logout_failed");
        assert!(invoke(&window, "capture_draft_list", json!({"owner":owner})).is_err());
        let retry = invoke(
            &window,
            "auth_logout",
            json!({
                "profileId":"local","logoutTicket":status.logout_ticket.unwrap(),"revoke":false,
            }),
        )
        .unwrap();
        assert_eq!(retry["status"], "signed_out");
        assert!(keys.get("local").unwrap().is_none());
        assert_eq!(
            calls.load(Ordering::SeqCst),
            if stage == "before" { 1 } else { 2 }
        );
    }
}

#[test]
fn logout_stops_local_access_before_the_server_responds() {
    let (seen, arrived) = std::sync::mpsc::channel();
    let (release, resume) = std::sync::mpsc::channel();
    let id = new_draft_id();
    let view = session(&id, "session");
    let server = Loopback::new(move |headers, _| {
        if headers.starts_with("POST /api/v1/auth/logout ") {
            seen.send(()).unwrap();
            let _ = resume.recv_timeout(Duration::from_secs(8));
            return (200, String::new(), json!({"logged_out":true}));
        }
        (200, cookies("local"), view.clone())
    });
    let profile = server.profile();
    let keys = Arc::new(MemoryCredentialBackend::new());
    let (app, window) = desktop(&profile, keys.clone());
    let other = WebviewWindowBuilder::new(&app, "hub", Default::default())
        .build()
        .unwrap();
    login(&window).unwrap();
    let identity = owner(&profile, &id);
    let args = json!({"owner":identity,"profileId":"local","revoke":true});
    let pending = thread::spawn(move || invoke(&other, "auth_logout", args));
    arrived.recv_timeout(Duration::from_secs(8)).unwrap();
    let list = invoke(&window, "capture_draft_list", json!({"owner":identity}));
    release.send(()).unwrap();
    assert_eq!(pending.join().unwrap().unwrap()["status"], "signed_out");
    assert!(
        list.is_err(),
        "another window could read drafts during logout"
    );
    assert!(keys.get("local").unwrap().is_none());
}

#[test]
fn a_late_auth_status_never_describes_a_replaced_or_inactive_profile() {
    for (code, switched) in [(200, false), (503, false), (200, true), (503, true)] {
        let keys = Arc::new(MemoryCredentialBackend::new());
        let view = session(&new_draft_id(), "pat");
        let (seen, arrived) = std::sync::mpsc::channel();
        let (release, resume) = std::sync::mpsc::channel();
        let server = Loopback::new(move |headers, _| {
            assert!(headers.starts_with("GET /api/v1/auth/me "));
            seen.send(()).unwrap();
            resume.recv_timeout(Duration::from_secs(8)).unwrap();
            (code, String::new(), view.clone())
        });
        let profile = server.profile();
        let (app, window) = desktop(&profile, keys.clone());
        let next = || StoredCredential::Pat {
            token: format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
        };
        keys.set("local", &next()).unwrap();
        let refresh = thread::spawn(move || {
            tauri::async_runtime::block_on(commands::compute_auth_status(
                None,
                &window.state::<BackendState>(),
                &profile,
            ))
        });
        arrived.recv_timeout(Duration::from_secs(8)).unwrap();
        if switched {
            app.state::<BackendState>()
                .update_settings(|s| {
                    s.upsert_profile(
                        Profile::with_id(Some("next"), "Other", "https://other.example.test")
                            .unwrap(),
                    )?;
                    s.active_profile_id = Some("next".into());
                    Ok(())
                })
                .unwrap();
        } else {
            keys.set("local", &next()).unwrap();
        }
        release.send(()).unwrap();
        let result = refresh.join().unwrap();
        assert!(result.logout_ticket.is_none() && result.session.is_none());
        assert_eq!(
            result.error.unwrap().code,
            "account_changed",
            "{code}, switched={switched}"
        );
    }
}

#[test]
fn logout_requires_confirmation_of_the_exact_revoked_pat() {
    for case in ["forbidden", "proxy", "another", "no_time", "confirmed"] {
        let id = new_draft_id();
        let token_id = new_draft_id();
        let mut view = session(&id, "pat");
        view["principal"]["token_id"] = json!(token_id);
        let requests = Arc::new(AtomicU64::default());
        let count = requests.clone();
        let server = Loopback::new(move |headers, _| {
            count.fetch_add(1, Ordering::SeqCst);
            if headers.starts_with("GET /api/v1/auth/me ") {
                return (200, String::new(), view.clone());
            }
            assert!(headers.starts_with(&format!("DELETE /api/v1/me/tokens/{token_id} ")));
            let mut pat = json!({"id":token_id,"account_id":view["account"]["id"],"revoked_at":"2026-12-01T01:02:03Z"});
            match case {
                "forbidden" => return (403, String::new(), json!({})),
                "proxy" => return (404, String::new(), json!({})),
                "another" => pat["id"] = json!(new_draft_id()),
                "no_time" => pat["revoked_at"] = Value::Null,
                _ => {}
            }
            (200, String::new(), json!({"pat":pat}))
        });
        let profile = server.profile();
        let keys = Arc::new(MemoryCredentialBackend::new());
        let (_app, window) = desktop(&profile, keys.clone());
        invoke(&window,"auth_login_pat",json!({"profileId":"local","serverUrl":profile.server_url,"token":format!("atr_pat_TEST_{}", Uuid::new_v4().simple())})).unwrap();
        let logout = invoke(
            &window,
            "auth_logout",
            json!({
                "profileId":"local","owner":owner(&profile, &id),"revoke":true,
            }),
        )
        .unwrap();
        assert_eq!(logout["status"], "signed_out");
        assert!(keys.get("local").unwrap().is_none());
        if case == "confirmed" {
            assert!(logout.get("error").is_none());
        } else {
            assert_eq!(logout["error"]["code"], "revocation_unconfirmed", "{case}");
        }
        assert_eq!(requests.load(Ordering::SeqCst), 2);
    }
}

#[test]
fn failed_removal_does_not_prevent_a_different_verified_account_from_signing_out() {
    let first = session(&new_draft_id(), "session");
    let id = new_draft_id();
    let other = session(&id, "pat");
    let server = Loopback::new(move |headers, _| {
        if headers.starts_with("GET /api/v1/auth/me ") {
            return (200, String::new(), other.clone());
        }
        (200, cookies("local"), first.clone())
    });
    let profile = server.profile();
    let keys = Arc::new(LockedRemoval::default());
    let (app, window) = desktop(&profile, keys.clone());
    let logged_in = login(&window).unwrap();
    let previous = owner(
        &profile,
        logged_in["session"]["account"]["id"].as_str().unwrap(),
    );
    let logout = |identity: &Value| {
        invoke(
            &window,
            "auth_logout",
            json!({
                "owner":identity,"profileId":"local","revoke":false,
            }),
        )
    };
    keys.locked.store(true, Ordering::SeqCst);
    assert_eq!(
        logout(&previous).unwrap_err()["code"],
        "keyring_unavailable"
    );
    keys.locked.store(false, Ordering::SeqCst);
    keys.set(
        "local",
        &StoredCredential::Pat {
            token: format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
        },
    )
    .unwrap();
    let state = app.state::<BackendState>();
    let status =
        tauri::async_runtime::block_on(commands::compute_auth_status(None, &state, &profile));
    assert_eq!(status.status, "authenticated");
    assert_eq!(logout(&previous).unwrap_err()["code"], "account_changed");
    assert_eq!(
        logout(&owner(&profile, &id)).unwrap()["status"],
        "signed_out"
    );
    assert!(keys.get("local").unwrap().is_none());
}

#[test]
fn retrying_local_removal_preserves_an_unconfirmed_server_logout() {
    let id = new_draft_id();
    let view = session(&id, "session");
    let calls = Arc::new(AtomicU64::default());
    let count = calls.clone();
    let server = Loopback::new(move |headers, _| {
        count.fetch_add(1, Ordering::SeqCst);
        if headers.starts_with("POST /api/v1/auth/logout ") {
            return (503, String::new(), json!({}));
        }
        (200, cookies("local"), view.clone())
    });
    let profile = server.profile();
    let keys = Arc::new(LockedRemoval::default());
    let (app, window) = desktop(&profile, keys.clone());
    login(&window).unwrap();
    keys.locked.store(true, Ordering::SeqCst);
    let failed = invoke(
        &window,
        "auth_logout",
        json!({
            "owner":owner(&profile, &id),"profileId":"local","revoke":false,
        }),
    );
    assert_eq!(failed.unwrap_err()["code"], "keyring_unavailable");
    keys.locked.store(false, Ordering::SeqCst);
    let state = app.state::<BackendState>();
    let status =
        tauri::async_runtime::block_on(commands::compute_auth_status(None, &state, &profile));
    let retry = invoke(
        &window,
        "auth_logout",
        json!({
            "logoutTicket":status.logout_ticket.unwrap(),"profileId":"local","revoke":false,
        }),
    )
    .unwrap();
    assert_eq!(retry["status"], "signed_out");
    assert_eq!(retry["error"]["code"], "revocation_unconfirmed");
    assert!(keys.get("local").unwrap().is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn failed_removal_locks_out_the_credential_and_can_be_retried_without_more_http() {
    for revoked in [false, true] {
        let id = new_draft_id();
        let view = session(&id, "session");
        let requests = Arc::new(AtomicU64::default());
        let count = requests.clone();
        let server = Loopback::new(move |headers, _| {
            count.fetch_add(1, Ordering::SeqCst);
            if headers.starts_with("POST /api/v1/auth/logout ") {
                return (200, String::new(), json!({}));
            }
            if revoked && headers.starts_with("GET ") {
                return (401, String::new(), json!({}));
            }
            (200, cookies("login"), view.clone())
        });
        let profile = server.profile();
        let keys = Arc::new(LockedRemoval::default());
        let (app, window) = desktop(&profile, keys.clone());
        login(&window).unwrap();
        let state = app.state::<BackendState>();
        state
            .streams()
            .insert("test", &profile.id, pending_stream())
            .unwrap();
        let owner = owner(&profile, &id);
        let logout = || {
            invoke(
                &window,
                "auth_logout",
                json!({
                    "profileId":"local","owner":owner,"revoke":false,
                }),
            )
        };
        keys.locked.store(true, Ordering::SeqCst);
        if revoked {
            let result = invoke(
                &window,
                "api_request",
                json!({
                    "owner":owner, "profileId":"local",
                    "request":{"method":"GET","path":"/api/v1/projects"},
                }),
            )
            .unwrap();
            assert_eq!(result["status"], 401);
        } else {
            assert_eq!(logout().unwrap_err()["code"], "keyring_unavailable");
        }
        assert!(keys.get("local").unwrap().is_some());
        assert!(state.streams().is_empty());
        let list = || invoke(&window, "capture_draft_list", json!({"owner":owner}));
        assert!(list().is_err());
        let status =
            tauri::async_runtime::block_on(commands::compute_auth_status(None, &state, &profile));
        assert_eq!(status.status, "keyring_unavailable");
        assert_eq!(status.error.unwrap().code, "logout_failed");
        assert!(list().is_err());
        keys.locked.store(false, Ordering::SeqCst);
        if revoked {
            let ticket = status.logout_ticket.expect("local removal ticket");
            let result = invoke(
                &window,
                "auth_logout",
                json!({
                    "profileId":"local", "logoutTicket":ticket,"revoke":false,
                }),
            )
            .unwrap();
            assert_eq!(result["status"], "signed_out");
        } else {
            assert_eq!(logout().unwrap()["status"], "signed_out");
        }
        assert!(keys.get("local").unwrap().is_none());
        assert_eq!(requests.load(Ordering::SeqCst), 2);
    }
}

#[test]
fn closing_old_windows_cannot_cancel_the_new_accounts_streams() {
    let id = new_draft_id();
    let view = session(&id, "session");
    let server = Loopback::new(move |_, _| (200, cookies("login"), view.clone()));
    let profile = server.profile();
    let (app, window) = desktop(&profile, Arc::new(MemoryCredentialBackend::new()));
    login(&window).unwrap();
    let state = app.state::<BackendState>();
    state
        .streams()
        .insert("current", &profile.id, pending_stream())
        .unwrap();
    let close = |account: &str| {
        invoke(
            &window,
            "events_close_all",
            json!({"owner":owner(&profile,account)}),
        )
    };
    let stale = close(&new_draft_id());
    assert_eq!(state.streams().len(), 1);
    assert_eq!(stale.unwrap_err()["code"], "account_changed");
    assert_eq!(close(&id).unwrap(), 1);
    assert!(state.streams().is_empty());
}

#[test]
fn closing_a_superseded_stream_does_not_cancel_its_reconnection() {
    let id = new_draft_id();
    let view = session(&id, "session");
    let server = Loopback::new(move |_, _| (200, cookies("login"), view.clone()));
    let profile = server.profile();
    let (app, window) = desktop(&profile, Arc::new(MemoryCredentialBackend::new()));
    login(&window).unwrap();
    let state = app.state::<BackendState>();
    let register = || {
        state
            .streams()
            .insert("same", &profile.id, pending_stream())
            .unwrap()
    };
    let close = |account: &str, generation: u64| {
        invoke(
            &window,
            "events_close",
            json!({
                "owner":owner(&profile, account), "streamId":"same", "generation":generation,
            }),
        )
    };
    let first = register();
    assert_eq!(close(&id, first).unwrap(), true);
    let second = register();
    assert_eq!(close(&id, first).unwrap(), false);
    assert_eq!(
        close(&new_draft_id(), second).unwrap_err()["code"],
        "account_changed"
    );
    assert_eq!(state.streams().len(), 1);
    assert_eq!(close(&id, second).unwrap(), true);
    assert!(state.streams().is_empty());
}

#[test]
fn offline_sign_out_is_guarded_by_the_credential_seen_by_that_window() {
    for replace in [false, true] {
        let id = new_draft_id();
        let view = session(&id, "session");
        let server = Loopback::new(move |headers, _| {
            if headers.starts_with("POST /api/v1/auth/login ") {
                (200, cookies("current"), view.clone())
            } else {
                assert!(headers.starts_with("GET /api/v1/auth/me "));
                (503, String::new(), json!({}))
            }
        });
        let profile = server.profile();
        let keys = Arc::new(MemoryCredentialBackend::new());
        let (app, window) = desktop(&profile, keys.clone());
        login(&window).unwrap();
        let state = app.state::<BackendState>();
        let offline =
            tauri::async_runtime::block_on(commands::compute_auth_status(None, &state, &profile));
        let status = serde_json::to_value(offline).unwrap();
        assert_eq!(status["status"], "offline");
        assert!(status["logout_ticket"].is_string());
        assert!(!status.to_string().contains("test-current"));
        let next = StoredCredential::Pat {
            token: format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
        };
        if replace {
            keys.set("local", &next).unwrap();
        }
        let logout = invoke(
            &window,
            "auth_logout",
            json!({
                "profileId":"local", "logoutTicket":status["logout_ticket"], "revoke":false,
            }),
        );
        if replace {
            assert_eq!(logout.unwrap_err()["code"], "account_changed");
            assert_eq!(keys.get("local").unwrap(), Some(next));
        } else {
            assert_eq!(logout.unwrap()["status"], "signed_out");
            assert!(keys.get("local").unwrap().is_none());
            assert!(state.streams().is_empty());
        }
    }
}

#[test]
fn ipc_session_rotation_keeps_drafts_uploads_and_design_bound_to_the_same_account() {
    let id = new_draft_id();
    let submitted = uploaded(&id);
    let response = session(&id, "session");
    let seen = Arc::new(AtomicU64::default());
    let count = seen.clone();
    let server = Loopback::new(move |headers, body| {
        let sequence = count.fetch_add(1, Ordering::SeqCst);
        let headers = headers.to_ascii_lowercase();
        if sequence == 0 {
            assert!(headers.starts_with("post /api/v1/auth/login "));
            assert!(!headers.contains("cookie:"));
            let mut view = response.clone();
            view["csrf_token"] = json!("test-one-csrf");
            return (200, cookies("one"), view);
        }
        if sequence == 1 {
            assert!(headers.starts_with("post /api/v1/auth/change-password "));
            assert!(headers.contains("atrium_session=test-one;"));
            assert!(headers.contains("x-csrf-token: test-one-csrf\r\n"));
            let mut view = response.clone();
            view["csrf_token"] = json!("test-two-csrf");
            return (200, cookies("two"), view);
        }
        assert!(headers.contains("atrium_session=test-two;"));
        assert!(headers.contains("x-csrf-token: test-two-csrf\r\n"));
        match sequence {
            2 => {
                assert!(
                    headers.starts_with(&format!("post /api/v1/projects/{PROJECT_ID}/captures "))
                );
                assert!(headers.contains("idempotency-key: desktop-capture:"));
                assert!(String::from_utf8_lossy(body).contains("name=\"media\""));
                return (200, String::new(), submitted.clone());
            }
            3 => {
                assert!(headers.starts_with(&format!(
                    "post /api/v1/projects/{PROJECT_ID}/design/studies "
                )));
                assert!(headers.contains("if-match: w/\"7\""));
                assert_eq!(
                    serde_json::from_slice::<Value>(body).unwrap(),
                    json!({"title":"Study"})
                );
            }
            4 => assert!(headers.starts_with("post /api/v1/auth/logout ")),
            _ => panic!("unexpected request"),
        }
        (200, String::new(), json!({"ok":true}))
    });
    let profile = server.profile();
    let keys = Arc::new(MemoryCredentialBackend::new());
    let (app, window) = desktop(&profile, keys.clone());
    let owner = owner(&profile, &id);
    let logged_in = login(&window).unwrap();
    assert_eq!(logged_in["status"], "authenticated");
    let draft_id = new_draft_id();
    invoke(
        &window,
        "capture_draft_save",
        json!({"owner":owner,"draft":draft_value(&draft_id,&tiny_png())}),
    )
    .unwrap();
    let change = invoke(
        &window,
        "api_request",
        json!({
            "profileId":"local","owner":owner,
            "request":{"method":"POST","path":"/api/v1/auth/change-password","body":{}}
        }),
    )
    .unwrap();
    assert_eq!(change["status"], 200);
    assert!(
        !logged_in.to_string().contains("test-one") && !change.to_string().contains("test-two"),
        "login and rotation must keep CSRF credentials in Rust"
    );
    let load = || {
        invoke(
            &window,
            "capture_draft_load",
            json!({"owner":owner,"draftId":draft_id}),
        )
    };
    assert_eq!(load().unwrap()["draft"]["draft_id"], draft_id);
    let state = app.state::<BackendState>();
    let scope: AccountScope = serde_json::from_value(owner.clone()).unwrap();
    let upload = || {
        tauri::async_runtime::block_on(perform_upload(None, &state, &scope, valid_upload_request()))
    };
    assert_eq!(upload().unwrap()["capture"]["id"], CAPTURE_ID);
    let request = json!({
        "method":"POST", "path":format!("/api/v1/projects/{PROJECT_ID}/design/studies"),
        "if_match_revision":7, "body":{"title":"Study"},
    });
    let mut wrong = owner.clone();
    wrong["accountId"] = json!(new_draft_id());
    let send = |scope: &Value| {
        invoke(
            &window,
            "api_request",
            json!({"owner":scope,"profileId":"local","request":request}),
        )
    };
    assert_eq!(send(&wrong).unwrap_err()["code"], "account_changed");
    assert_eq!(send(&owner).unwrap()["status"], 200);
    invoke(
        &window,
        "auth_logout",
        json!({"owner":owner,"profileId":"local","revoke":true}),
    )
    .unwrap();
    assert!(keys.get("local").unwrap().is_none());
    assert!(load().is_err());
    assert_eq!(upload().unwrap_err().code, "auth_required");
    assert_eq!(seen.load(Ordering::SeqCst), 5);
}

#[test]
fn ipc_proxy_rejects_missing_owner_and_discards_late_responses() {
    let id = new_draft_id();
    let logged_in = session(&id, "session");
    let keys = Arc::new(MemoryCredentialBackend::new());
    let keystore = keys.clone();
    let server = Loopback::new(move |headers, _| {
        if headers.starts_with("POST /api/v1/auth/login ") {
            return (200, cookies("login"), logged_in.clone());
        }
        if headers.starts_with("GET /api/v1/me/notifications ") {
            keystore
                .set(
                    "local",
                    &StoredCredential::Pat {
                        token: format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
                    },
                )
                .unwrap();
        }
        (200, String::new(), json!({"private":true}))
    });
    let profile = server.profile();
    let (_app, window) = desktop(&profile, keys);
    login(&window).unwrap();
    let unbound = invoke(
        &window,
        "api_request",
        json!({
            "profileId":"local","request":{"method":"POST","path":format!("/api/v1/projects/{PROJECT_ID}/design/studies"),"body":{}}
        }),
    );
    let stale = invoke(
        &window,
        "api_request",
        json!({
            "owner":owner(&profile,&id), "profileId":"local","request":{"method":"GET","path":"/api/v1/me/notifications"}
        }),
    );
    assert!(
        unbound.is_err() && stale.is_err(),
        "unbound accepted: {}, late response returned: {}",
        unbound.is_ok(),
        stale.is_ok()
    );
}

#[test]
fn ipc_rejects_inactive_or_mismatched_login_and_invalid_rotated_identity() {
    let id = new_draft_id();
    let active = session(&id, "session");
    let mut disabled = active.clone();
    disabled["account"]["status"] = json!("disabled");
    let mut mismatched = active.clone();
    mismatched["principal"]["account_id"] = json!(new_draft_id());
    let mut responses = [
        disabled,
        mismatched,
        active,
        session(&new_draft_id(), "session"),
    ]
    .into_iter();
    let server = Loopback::new(move |_, _| (200, cookies("login"), responses.next().unwrap()));
    let keys = Arc::new(MemoryCredentialBackend::new());
    let profile = server.profile();
    let (_app, window) = desktop(&profile, keys.clone());
    let first = login(&window);
    let second = login(&window);
    let stored = keys.get("local").unwrap().is_some();
    login(&window).unwrap();
    let change = invoke(
        &window,
        "api_request",
        json!({
            "owner":owner(&profile,&id), "profileId":"local","request":{"method":"POST","path":"/api/v1/auth/change-password","body":{}}
        }),
    );
    assert!(
        first.is_err() && second.is_err() && !stored,
        "only active, consistent accounts may sign in"
    );
    assert_eq!(change.unwrap_err()["code"], "invalid_server_response");
}

#[test]
fn late_upload_results_and_rejections_cannot_rebind_or_revoke_the_next_credential() {
    for (status, replace) in [(200, true), (401, true), (401, false)] {
        let id = new_draft_id();
        let logged_in = session(&id, "pat");
        let keys = Arc::new(MemoryCredentialBackend::new());
        let keystore = keys.clone();
        let replacement = StoredCredential::Pat {
            token: format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
        };
        let next = replacement.clone();
        let server = Loopback::new(move |headers, _| {
            if headers.starts_with("GET /api/v1/auth/me ") {
                return (200, String::new(), logged_in.clone());
            }
            assert!(headers.starts_with(&format!("POST /api/v1/projects/{PROJECT_ID}/captures ")));
            if replace {
                keystore.set("local", &next).unwrap();
            }
            (status, String::new(), json!({"ok":true}))
        });
        let profile = server.profile();
        let (app, window) = desktop(&profile, keys.clone());
        invoke(&window,"auth_login_pat",json!({"profileId":"local","serverUrl":profile.server_url,"token":format!("atr_pat_TEST_{}", Uuid::new_v4().simple())})).unwrap();
        let scope = serde_json::from_value(owner(&profile, &id)).unwrap();
        let error = tauri::async_runtime::block_on(perform_upload(
            None,
            &app.state::<BackendState>(),
            &scope,
            valid_upload_request(),
        ))
        .unwrap_err();
        assert_eq!(keys.get("local").unwrap(), replace.then_some(replacement));
        if replace {
            assert_eq!(error.code, "account_changed");
        } else {
            assert_eq!(error.status, Some(401));
        }
    }
}
