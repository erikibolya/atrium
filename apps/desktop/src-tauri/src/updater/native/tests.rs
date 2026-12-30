use super::*;
use tauri::test::{mock_builder, mock_context, noop_assets};
use tauri::{Listener, WebviewWindowBuilder};

pub(super) fn manifest() -> ChannelManifest {
    serde_json::from_slice(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scripts/desktop-release/tests/fixtures/signed_channel_test_only/latest.json"
    )))
    .unwrap()
}

#[test]
fn offers_are_private_to_the_checking_window_expire_and_cannot_replay() {
    let coordinator = Coordinator::default();
    let offer = Offer::new("hub", manifest());
    let view = serde_json::to_value(offer.view()).unwrap();
    assert_eq!(view.as_object().unwrap().len(), 4);
    assert_eq!(view["size_bytes"], 34);
    assert_eq!(view["version"], "0.2.0");
    assert!(view.get("url").is_none());
    assert!(view.get("signature").is_none());
    let id = offer.id.clone();
    let mut slot = Some(offer);
    assert_eq!(
        coordinator.accept(&mut slot, "hub", "forged").err(),
        Some(Reject::Expired)
    );
    assert_eq!(
        coordinator.accept(&mut slot, "brief", &id).err(),
        Some(Reject::Expired)
    );
    let accepted = coordinator.accept(&mut slot, "hub", &id).unwrap();
    assert_eq!(accepted.manifest, manifest());
    assert_eq!(
        coordinator.accept(&mut slot, "hub", &id).err(),
        Some(Reject::Expired)
    );
    let mut old = Offer::new("hub", manifest());
    let id = old.id.clone();
    old.created -= OFFER_TTL;
    slot = Some(old);
    assert_eq!(
        coordinator.accept(&mut slot, "hub", &id).err(),
        Some(Reject::Expired)
    );
    assert!(slot.is_none());
}

#[test]
fn install_result_is_private_terminal_and_survives_a_lost_early_error_and_replays() {
    use serde_json::{json, Value};
    use tauri::test::{get_ipc_response, MockRuntime, INVOKE_KEY};
    use tauri::{ipc::CallbackFn, webview::InvokeRequest};

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(Uuid::new_v4().to_string());
    let app = mock_builder()
        .manage(BackendState::new(
            path.clone(),
            std::sync::Arc::new(crate::auth::MemoryCredentialBackend::new()),
        ))
        .manage(CaptureState::new(path))
        .manage(Channel(Err(Reject::Unconfigured)))
        .invoke_handler(tauri::generate_handler![
            updater_check,
            updater_install,
            updater_install_result,
        ])
        .build(mock_context(noop_assets()))
        .unwrap();
    let hub = WebviewWindowBuilder::new(&app, "hub", Default::default())
        .build()
        .unwrap();
    let other = WebviewWindowBuilder::new(&app, "studio", Default::default())
        .build()
        .unwrap();
    let state = app.state::<BackendState>();
    let invoke = |window: &WebviewWindow<MockRuntime>, command: &str, body: Value| {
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
        .map(|response| response.deserialize::<Value>().unwrap())
    };
    let install = |id: &str| invoke(&hub, "updater_install", json!({"offerId":id})).unwrap_err();
    let result = |window: &WebviewWindow<MockRuntime>, id: &str| {
        invoke(window, "updater_install_result", json!({"offerId":id})).unwrap()
    };
    let offer = Offer::new("hub", manifest());
    let id = offer.id.clone();
    *state.updates.offer.try_lock().unwrap() = Some(offer);
    assert!(result(&hub, &id).is_null());
    {
        let _active = state.updates.offer.try_lock().unwrap();
        assert_eq!(install(&id)["code"], "update_busy");
        assert!(
            result(&hub, &id).is_null(),
            "a duplicate must not end the active install"
        );
    }
    assert_eq!(install(&id)["code"], "update_unconfigured");
    assert!(state.updates.windows.lock().unwrap().is_none());
    assert!(result(&other, &id).is_null());
    assert!(result(&hub, "unknown").is_null());
    assert_eq!(install(&id)["code"], "update_expired");
    assert_eq!(
        result(&hub, &id),
        json!({"offer_id":id, "code":"update_unconfigured", "request_id":null})
    );

    let mut stale = Offer::new("hub", manifest());
    let stale_id = stale.id.clone();
    stale.created -= OFFER_TTL;
    *state.updates.offer.try_lock().unwrap() = Some(stale);
    assert!(result(&hub, &stale_id).is_null());
    assert_eq!(install(&stale_id)["code"], "update_expired");
    assert_eq!(result(&hub, &stale_id)["code"], "update_expired");
    assert!(result(&hub, &id).is_null());

    let replaced = Offer::new("hub", manifest());
    let replaced_id = replaced.id.clone();
    *state.updates.offer.try_lock().unwrap() = Some(replaced);
    invoke(&hub, "updater_check", json!({})).unwrap();
    assert_eq!(result(&hub, &replaced_id)["code"], "update_expired");
}

#[tokio::test]
async fn hidden_windows_can_veto_and_missing_or_obsolete_responses_do_not_grant_readiness() {
    let coordinator = Coordinator::default();
    let start = || {
        *coordinator.windows.lock().unwrap() = Some(WindowCheck {
            id: "request".to_owned(),
            windows: ["hub", "brief"].map(str::to_owned).into(),
            ready: BTreeSet::new(),
            veto: false,
        });
    };
    start();
    assert_eq!(
        coordinator.respond("hub", "expired", true),
        Err(Reject::Expired)
    );
    assert_eq!(
        coordinator.respond("other", "request", true),
        Err(Reject::Expired)
    );
    coordinator.respond("hub", "request", true).unwrap();
    coordinator.respond("hub", "request", true).unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(25), coordinator.wait_until_ready())
            .await
            .is_err()
    );
    coordinator.respond("brief", "request", false).unwrap();
    coordinator.respond("brief", "request", true).unwrap();
    assert_eq!(
        coordinator.wait_until_ready().await,
        Err(Reject::WorkPending)
    );
    start();
    let (result, ()) = tokio::join!(coordinator.wait_until_ready(), async {
        coordinator.respond("brief", "request", true).unwrap();
        tokio::task::yield_now().await;
        coordinator.respond("hub", "request", true).unwrap();
    });
    assert_eq!(result, Ok(()));
}

#[test]
fn capture_activation_is_targeted_and_suppressed_during_restart_or_quit() {
    let app = mock_builder()
        .manage(BackendState::new(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join(Uuid::new_v4().to_string()),
            std::sync::Arc::new(crate::auth::MemoryCredentialBackend::new()),
        ))
        .build(mock_context(noop_assets()))
        .unwrap();
    let capture = WebviewWindowBuilder::new(&app, "capture", Default::default())
        .build()
        .unwrap();
    let hub = WebviewWindowBuilder::new(&app, "hub", Default::default())
        .build()
        .unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let other = tx.clone();
    hub.listen("atrium://activate-capture", move |_| {
        other.send("hub").unwrap()
    });
    capture.listen("atrium://activate-capture", move |event| {
        assert_eq!(event.payload(), "null");
        tx.send("capture").unwrap();
    });
    let state = app.state::<BackendState>();
    let open = || crate::open_window(app.handle(), crate::windows::WindowLabel::Capture);
    let preparation = Preparation::start(app.handle(), &state.updates).unwrap();
    open();
    assert!(rx.try_recv().is_err());
    drop(preparation);
    open();
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), "capture");
    state.request_exit();
    open();
    assert!(rx.try_recv().is_err());
}

#[test]
fn restart_blocks_deep_link_delivery_even_to_an_already_open_window() {
    let app = mock_builder()
        .manage(BackendState::new(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join(Uuid::new_v4().to_string()),
            std::sync::Arc::new(crate::auth::MemoryCredentialBackend::new()),
        ))
        .build(mock_context(noop_assets()))
        .unwrap();
    let _hub = WebviewWindowBuilder::new(&app, "hub", Default::default())
        .build()
        .unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    app.listen("atrium://deep-link", move |event| {
        tx.send(event.payload().to_owned()).unwrap();
    });
    let state = app.state::<BackendState>();
    let preparation = Preparation::start(app.handle(), &state.updates).unwrap();
    let link = crate::deeplink::parse_deep_link("atrium://hub").unwrap();
    crate::handle_deep_link(app.handle(), link.clone());
    assert!(
        rx.try_recv().is_err(),
        "a frozen window must not receive navigation"
    );
    drop(preparation);
    crate::handle_deep_link(app.handle(), link);
    let received = rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&received).unwrap()["window"],
        "hub"
    );
    assert!(rx.try_recv().is_err());
}

#[test]
fn restart_lock_covers_window_snapshot_through_cleanup_and_never_interrupts_transfers() {
    let app = mock_builder().build(mock_context(noop_assets())).unwrap();
    let _hub = WebviewWindowBuilder::new(&app, "hub", Default::default())
        .build()
        .unwrap();
    let _hidden = WebviewWindowBuilder::new(&app, "capture", Default::default())
        .visible(false)
        .build()
        .unwrap();
    let coordinator = Coordinator::default();
    let transfer = coordinator.begin_work().unwrap();
    assert!(matches!(
        Preparation::start(app.handle(), &coordinator),
        Err(Reject::WorkPending)
    ));
    drop(transfer);
    let (tx, rx) = std::sync::mpsc::channel();
    app.listen("atrium://finish-update", move |event| {
        tx.send(serde_json::from_str::<String>(event.payload()).unwrap())
            .unwrap();
    });
    let preparation = Preparation::start(app.handle(), &coordinator).unwrap();
    let id = preparation.id.clone();
    assert_eq!(coordinator.begin_work().unwrap_err().code, "update_busy");
    assert_eq!(
        coordinator
            .windows
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .windows
            .len(),
        2
    );
    coordinator.respond("hub", &id, true).unwrap();
    coordinator.respond("capture", &id, false).unwrap();
    drop(preparation);
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), id);
    assert!(coordinator.windows.lock().unwrap().is_none());
    assert_eq!(coordinator.respond("hub", &id, true), Err(Reject::Expired));
    assert!(coordinator.begin_work().is_ok());
}
