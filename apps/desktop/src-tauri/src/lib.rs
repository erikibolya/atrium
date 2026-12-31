//! Atrium Desktop Tauri v2 shell (P6-01 + P6-02 transport).
//!
//! Separate Cargo workspace (`[workspace]` in `Cargo.toml`) so the root
//! `cargo test --workspace` never requires WebView/GTK libraries.
//!
//! Modules:
//! - `security`: URL/path/theme validation shared by all commands.
//! - `auth`: non-secret profiles + OS keyring credential backend.
//! - `settings`: non-secret settings/window bounds JSON store.
//! - `api`: authenticated REST proxy (token stays in Rust/keyring).
//! - `events`: authenticated SSE proxy forwarding chunks to the WebView parser.
//! - `windows` / `tray` / `notifications` / `updater` / `deeplink`: native shell surface.

pub mod api;
pub mod auth;
pub mod capture;
pub mod commands;
pub mod deeplink;
pub mod events;
pub mod identity;
pub mod notifications;
pub mod prototype;
pub mod security;
pub mod settings;
pub mod tray;
pub mod updater;
pub mod version;
pub mod windows;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, Manager};

use crate::api::ApiClient;
use crate::auth::{CredentialBackend, KeyringBackend};
use crate::deeplink::DeepLinkAction;
use crate::events::StreamRegistry;
use crate::security::NativeTheme;
use crate::settings::{Settings, SettingsError, SettingsStore, WindowBounds};
use crate::windows::WindowLabel;

/// Application-managed state shared by all Tauri commands.
pub struct BackendState {
    settings: Mutex<Settings>,
    store: SettingsStore,
    credentials: Arc<dyn CredentialBackend>,
    accounts: Mutex<identity::Accounts>,
    api: ApiClient,
    streams: Arc<StreamRegistry>,
    exit_requested: AtomicBool,
    update_exit: AtomicBool,
    updates: updater::native::Coordinator,
}

impl BackendState {
    /// Loads settings from `config_dir` and prepares clients/credential backend.
    #[must_use]
    pub fn new(config_dir: PathBuf, credentials: Arc<dyn CredentialBackend>) -> Self {
        let store = SettingsStore::new(config_dir);
        let settings = store.load();
        Self {
            settings: Mutex::new(settings),
            store,
            credentials,
            accounts: Mutex::default(),
            api: ApiClient::new(),
            streams: Arc::new(StreamRegistry::new()),
            exit_requested: AtomicBool::new(false),
            update_exit: AtomicBool::new(false),
            updates: updater::native::Coordinator::default(),
        }
    }

    /// Snapshot of the current non-secret settings.
    #[must_use]
    pub fn settings(&self) -> Settings {
        self.settings
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// Applies a mutation to a copy of settings, validates/saves atomically and commits on success.
    pub fn update_settings<F>(&self, update: F) -> Result<Settings, (&'static str, &'static str)>
    where
        F: FnOnce(&mut Settings) -> Result<(), SettingsError>,
    {
        let mut guard = self
            .settings
            .lock()
            .map_err(|_| ("settings_unavailable", "Settings are unavailable."))?;
        let mut next = guard.clone();
        update(&mut next).map_err(|error| (error.code, error.message))?;
        next.validate()
            .map_err(|error| (error.code, error.message))?;
        self.store
            .save(&next)
            .map_err(|error| (error.code, error.message))?;
        *guard = next.clone();
        Ok(next)
    }

    /// Credential backend (OS keyring in production).
    #[must_use]
    pub fn credentials(&self) -> &Arc<dyn CredentialBackend> {
        &self.credentials
    }

    /// Shared API client.
    #[must_use]
    pub fn api(&self) -> &ApiClient {
        &self.api
    }

    /// Active SSE stream registry.
    #[must_use]
    pub fn streams(&self) -> &Arc<StreamRegistry> {
        &self.streams
    }

    /// Remembered bounds for a window label.
    #[must_use]
    pub fn bounds_for(&self, label: WindowLabel) -> Option<WindowBounds> {
        self.settings().window_bounds.get(label.as_str()).copied()
    }

    /// Persists sanitized bounds for a window label (best effort).
    pub fn save_bounds(&self, label: WindowLabel, bounds: WindowBounds) {
        let sanitized = windows::sanitize_bounds(bounds, windows::window_spec(label));
        let _ = self.update_settings(|settings| {
            settings
                .window_bounds
                .insert(label.as_str().to_owned(), sanitized);
            Ok(())
        });
    }

    /// Native theme derived from persisted settings (fallback Atrium Dark).
    #[must_use]
    pub fn native_theme(&self) -> NativeTheme {
        let settings = self.settings();
        let appearance = security::ThemeAppearance::parse(&settings.theme_appearance)
            .unwrap_or(security::ThemeAppearance::Dark);
        let background =
            security::parse_hex_color(&settings.theme_background).unwrap_or((0x0f, 0x11, 0x15));
        NativeTheme {
            appearance,
            background,
        }
    }

    /// Marks an explicit user/updater exit so close handlers and `ExitRequested` allow quitting.
    pub fn request_exit(&self) {
        self.exit_requested.store(true, Ordering::SeqCst);
    }

    fn set_update_exit(&self, pending: bool) {
        self.update_exit.store(pending, Ordering::SeqCst);
    }

    /// Returns true once an explicit exit was requested.
    #[must_use]
    pub fn is_exit_requested(&self) -> bool {
        self.exit_requested.load(Ordering::SeqCst) || self.update_exit.load(Ordering::SeqCst)
    }
}

/// Opens or focuses a window using remembered bounds and the active native theme.
pub fn open_window<R: tauri::Runtime>(app: &AppHandle<R>, label: WindowLabel) {
    open_window_then(app, label, || {
        // A hidden window keeps its WebView and may now be showing another
        // module. Let that shell handle unsaved work before switching back.
        if label == WindowLabel::Capture {
            let _ = app.emit_to(label.as_str(), "atrium://activate-capture", ());
        }
    });
}

// Keep presentation and event delivery under one guard. In particular an
// already-open editor must not receive navigation after confirming readiness.
fn open_window_then<R: tauri::Runtime>(
    app: &AppHandle<R>,
    label: WindowLabel,
    notify: impl FnOnce(),
) {
    if let Some(state) = app.try_state::<BackendState>() {
        if state.is_exit_requested() {
            return;
        }
        let Ok(_work) = state.updates.begin_work() else {
            return;
        };
        if windows::ensure_window(app, label, state.bounds_for(label), state.native_theme()).is_ok()
            && !state.is_exit_requested()
        {
            notify();
        }
    } else if windows::ensure_window(app, label, None, NativeTheme::default()).is_ok() {
        notify();
    }
}

/// Opens the target window for a validated deep link and notifies the UI (ids only, no tokens).
pub fn handle_deep_link<R: tauri::Runtime>(app: &AppHandle<R>, action: DeepLinkAction) {
    open_window_then(app, action.window, || {
        emit_to_ui(app, "atrium://deep-link", action);
    });
}

fn emit_to_ui<R: tauri::Runtime, T: serde::Serialize + Clone>(
    app: &AppHandle<R>,
    event: &str,
    payload: T,
) {
    let _ = app.emit(event, payload);
}

/// Revokes local credentials/streams after a 401 and notifies every window to clear caches.
pub fn handle_revocation<R: tauri::Runtime>(
    app: &AppHandle<R>,
    state: &BackendState,
    profile: &auth::Profile,
    credential: &auth::StoredCredential,
) -> bool {
    let account_id = match state.forget_credential(profile, Some(credential)) {
        Ok(identity::ForgetOutcome::Changed) => return false,
        Ok(identity::ForgetOutcome::Removed(id)) => id,
        Err(_) => None,
    };
    emit_to_ui(
        app,
        "atrium://auth-revoked",
        serde_json::json!({ "profile_id": profile.id, "account_id":account_id, "server_url": profile.server_url }),
    );
    true
}

fn brief_original_filename(
    server_url: &str,
    project_id: &str,
    brief_id: &str,
    image_key: &str,
    preview: &str,
) -> Option<String> {
    use base64::Engine as _;

    uuid::Uuid::parse_str(project_id).ok()?;
    uuid::Uuid::parse_str(brief_id).ok()?;
    let server_url = server_url.trim_end_matches('/');
    if server_url.is_empty()
        || server_url.contains(['\r', '\n'])
        || image_key.is_empty()
        || image_key.contains(['\r', '\n'])
        || image_key.encode_utf16().count() > 1000
        || preview.len() > 200_000
        || !preview.starts_with("UklGR")
    {
        return None;
    }
    base64::engine::general_purpose::STANDARD
        .decode(preview)
        .ok()?;
    // Image keys can look like paths. Only the digest becomes a filesystem component.
    let key = [server_url, project_id, brief_id, image_key, preview].join("\n");
    Some(format!("{}.img", updater::sha256_hex(key.as_bytes())))
}

fn read_brief_original(
    root: &std::path::Path,
    server_url: &str,
    project_id: &str,
    brief_id: &str,
    image_key: &str,
    preview: &str,
) -> Option<String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use std::io::Read;

    const LIMIT: u64 = 8 * 1024 * 1024;
    let filename = brief_original_filename(server_url, project_id, brief_id, image_key, preview)?;
    let file = std::fs::File::open(root.join("brief-originals-v1").join(filename)).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > LIMIT {
        return None;
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else {
        return None;
    };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

#[tauri::command(async)]
fn brief_original(
    app: AppHandle,
    state: tauri::State<'_, BackendState>,
    project_id: String,
    brief_id: String,
    image_key: String,
    preview: String,
) -> Option<String> {
    let settings = state.settings();
    let profile = settings.active_profile()?;
    read_brief_original(
        &app.path().app_local_data_dir().ok()?,
        &profile.server_url,
        &project_id,
        &brief_id,
        &image_key,
        &preview,
    )
}

// The only strong owner of this slot lives on run's stack. Neither the
// registrar nor queued main-thread tasks keep the application alive.
#[cfg(any(windows, test))]
fn hotkey_handler<R: tauri::Runtime>(
    target: std::sync::Weak<std::sync::OnceLock<AppHandle<R>>>,
) -> impl Fn(&capture::hotkey::Registration) + Send + Sync + 'static {
    move |key| {
        let Some(slot) = target.upgrade() else { return };
        let Some(app) = slot.get() else { return };
        let Some(press) = app
            .try_state::<capture::CaptureState>()
            .and_then(|s| s.hotkey_press(key))
        else {
            return;
        };
        let target = target.clone();
        let _ = app.run_on_main_thread(move || {
            let Some(slot) = target.upgrade() else { return };
            let Some(app) = slot.get() else { return };
            if !app
                .try_state::<BackendState>()
                .is_some_and(|s| !s.is_exit_requested())
            {
                return;
            }
            if let Some(state) = app.try_state::<capture::CaptureState>() {
                state.present_hotkey(press, || open_window(app, WindowLabel::Capture));
            }
        });
    }
}

/// Builds and runs the Atrium Desktop application.
pub fn run() {
    #[cfg(windows)]
    let target = Arc::new(std::sync::OnceLock::new());
    #[cfg(windows)]
    let handler = hotkey_handler(Arc::downgrade(&target));
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(action) = deeplink::deep_link_from_args(argv.iter().skip(1)) {
                handle_deep_link(app, action);
            } else {
                open_window(app, WindowLabel::Hub);
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_uri_scheme_protocol(prototype::PROTOTYPE_SCHEME, |_ctx, request| {
            prototype::handle_prototype_request(&request)
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings_get,
            commands::settings_update,
            commands::profiles_list,
            commands::profile_save,
            commands::profile_remove,
            commands::profile_set_active,
            commands::server_test,
            commands::auth_status,
            commands::auth_login_pat,
            commands::auth_login_password,
            commands::auth_logout,
            commands::auth_password_forgot,
            commands::auth_password_reset,
            commands::auth_invite_accept,
            commands::api_request,
            brief_original,
            commands::window_set_theme,
            commands::window_open,
            commands::window_control,
            commands::deep_link_open,
            commands::external_open,
            events::events_open,
            events::events_close,
            events::events_close_all,
            notifications::notification_permission,
            notifications::notification_show,
            notifications::tray_set_badge,
            updater::updater_status,
            updater::native::updater_check,
            updater::native::updater_install,
            updater::native::updater_install_result,
            updater::native::updater_ready,
            version::version_info,
            capture::commands::capture_capabilities,
            capture::commands::capture_list_sources,
            capture::commands::capture_snapshot,
            capture::commands::capture_thumbnail,
            capture::commands::capture_video_start,
            capture::commands::capture_video_finished,
            capture::commands::capture_video_stop,
            capture::commands::capture_video_cancel,
            capture::commands::capture_hotkey_status,
            capture::commands::capture_hotkey_register,
            capture::commands::capture_hotkey_unregister,
            capture::commands::capture_draft_save,
            capture::commands::capture_draft_load,
            capture::commands::capture_draft_list,
            capture::commands::capture_draft_study,
            capture::commands::capture_draft_delete,
            capture::commands::capture_upload,
            capture::commands::capture_conversation,
            capture::commands::capture_intake_create_task,
            capture::commands::capture_intake_attach,
        ])
        .setup(move |app| {
            let config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("dev.erikibolya.atrium"));
            let _ = std::fs::create_dir_all(&config_dir);
            let state = BackendState::new(config_dir, Arc::new(KeyringBackend));
            let startup_theme = state.native_theme();
            app.manage(state);
            updater::native::configure(app.handle());
            let capture_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("dev.erikibolya.atrium"));
            let _ = std::fs::create_dir_all(&capture_data_dir);
            #[cfg(windows)]
            app.manage(capture::CaptureState::with_registrar(
                capture_data_dir,
                Arc::new(capture::windows::WindowsHotkeyRegistrar::with_handler(
                    handler,
                )),
            ));
            #[cfg(not(windows))]
            app.manage(capture::CaptureState::new(capture_data_dir));
            app.manage(notifications::TrayBadgeState::default());
            tray::setup_tray(app)?;
            // Apply the cached theme before showing the Hub window (no white flash).
            windows::apply_native_theme_all(app.handle(), startup_theme);
            if let Some(hub) = app.get_webview_window("hub") {
                let _ = hub.show();
                let _ = hub.set_focus();
            }
            if let Some(action) = deeplink::deep_link_from_args(std::env::args().skip(1)) {
                handle_deep_link(app.handle(), action);
            }
            Ok(())
        })
        .on_page_load(|webview, payload| {
            // pagehide IPC may be dropped on reload, including while a
            // native picker still holds the previous document's reservation.
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started) {
                capture::commands::owner_destroyed(webview.app_handle(), webview.label());
            }
        })
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                capture::commands::owner_destroyed(window.app_handle(), window.label());
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let exiting = app
                    .try_state::<BackendState>()
                    .is_some_and(|state| state.is_exit_requested());
                if !exiting {
                    if app
                        .try_state::<capture::CaptureState>()
                        .is_some_and(|s| s.keep_visible(window.label()))
                    {
                        api.prevent_close();
                        return;
                    }
                    // Remember bounds before hiding to tray (non-secret settings only).
                    if let Some(label) = WindowLabel::parse(window.label()) {
                        if let Some(webview_window) = app.get_webview_window(window.label()) {
                            if let Some(bounds) = windows::current_bounds(&webview_window) {
                                if let Some(state) = app.try_state::<BackendState>() {
                                    state.save_bounds(label, bounds);
                                }
                            }
                        }
                    }
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        });

    let app = builder
        .build(tauri::generate_context!())
        .expect("error while building Atrium Desktop");

    #[cfg(windows)]
    let _ = target.set(app.handle().clone());
    app.run(|app_handle, event| match event {
        tauri::RunEvent::ExitRequested { api, .. } => {
            let exiting = app_handle
                .try_state::<BackendState>()
                .is_some_and(|state| state.is_exit_requested());
            if !exiting {
                // Closing/hiding windows keeps the tray resident; explicit Quit/update sets the
                // EXITING flag and lets the process terminate.
                api.prevent_exit();
            }
        }
        tauri::RunEvent::Exit => {
            if let Some(state) = app_handle.try_state::<capture::CaptureState>() {
                state.shutdown_hotkeys();
            }
            if let Some(state) = app_handle.try_state::<BackendState>() {
                state.streams().cancel_all();
            }
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::MemoryCredentialBackend;
    use crate::settings::NotificationPreferences;

    #[test]
    fn hotkey_handler_survives_runtime_shutdown() {
        let target = Arc::new(std::sync::OnceLock::<AppHandle<tauri::Wry>>::new());
        let handler = hotkey_handler(Arc::downgrade(&target));
        assert_eq!(Arc::strong_count(&target), 1);
        drop(target);
        handler(&capture::hotkey::Registration::default());
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "atrium-backend-test-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn brief_original_known_hash_and_bounded_images() {
        let root = temp_dir("brief-original");
        let cache = root.join("brief-originals-v1");
        std::fs::create_dir(&cache).unwrap();
        let path =
            cache.join("53d9d9e75a5679a8263e19b16333254033ae8a00de2b60534fdf0746c1a8425a.img");
        let load = |preview| {
            read_brief_original(
                &root,
                "https://example.test///",
                "11111111-1111-4111-8111-111111111111",
                "22222222-2222-4222-8222-222222222222",
                "image-1",
                preview,
            )
        };
        let preview = "UklGRgQAAABXRUJQ";
        assert_eq!(load(preview), None);
        std::fs::write(&path, b"\x89PNG\r\n\x1a\n").unwrap();
        assert_eq!(
            load(preview).as_deref(),
            Some("data:image/png;base64,iVBORw0KGgo=")
        );
        assert_eq!(load("UklGRg=="), None);
        std::fs::write(&path, b"\xff\xd8\xff").unwrap();
        assert_eq!(
            load(preview).as_deref(),
            Some("data:image/jpeg;base64,/9j/")
        );
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(8 * 1024 * 1024 + 1)
            .unwrap();
        assert_eq!(load(preview), None);
        std::fs::write(&path, b"\x89PNGbad").unwrap();
        assert_eq!(load(preview), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn brief_original_rejects_invalid_cache_fields() {
        let id = "11111111-1111-4111-8111-111111111111";
        let key = |project, brief, image, preview| {
            brief_original_filename("https://example.test", project, brief, image, preview)
        };
        assert!(key(id, id, "folder/home.png", "UklGRg==").is_some());
        assert!(key("bad", id, "home", "UklGRg==").is_none());
        assert!(key(id, "bad", "home", "UklGRg==").is_none());
        assert!(key(id, id, "home\nother", "UklGRg==").is_none());
        assert!(key(id, id, "home", "UklGRg==\r").is_none());
        assert!(key(id, id, "home", "data:image/webp;base64,UklGRg==").is_none());
    }

    #[test]
    fn backend_state_persists_settings_bounds_and_exit_flag() {
        let dir = temp_dir("state");
        let state = BackendState::new(dir.clone(), Arc::new(MemoryCredentialBackend::new()));
        assert_eq!(state.settings().locale, "en");
        assert!(!state.is_exit_requested());
        state.set_update_exit(true);
        assert!(state.is_exit_requested());
        state.set_update_exit(false);
        assert!(
            !state.is_exit_requested(),
            "failed installer must restore close-to-tray"
        );
        state.request_exit();
        state.set_update_exit(false);
        assert!(state.is_exit_requested());

        state.save_bounds(
            WindowLabel::Hub,
            WindowBounds {
                x: 10,
                y: 20,
                width: 1400,
                height: 900,
            },
        );
        let reloaded = BackendState::new(dir.clone(), Arc::new(MemoryCredentialBackend::new()));
        assert_eq!(reloaded.bounds_for(WindowLabel::Hub).unwrap().width, 1400);

        reloaded
            .update_settings(|settings| {
                settings.locale = "cs".to_owned();
                settings.notifications = NotificationPreferences {
                    enabled: true,
                    ..NotificationPreferences::default()
                };
                Ok(())
            })
            .unwrap();
        let raw = std::fs::read_to_string(dir.join(settings::SETTINGS_FILE)).unwrap();
        assert!(raw.contains("\"locale\": \"cs\""));
        assert!(!raw.contains("atr_pat_"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn backend_state_updates_reject_invalid_settings_without_persisting() {
        let dir = temp_dir("invalid");
        let state = BackendState::new(dir.clone(), Arc::new(MemoryCredentialBackend::new()));
        let result = state.update_settings(|settings| {
            settings.locale = "de".to_owned();
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(state.settings().locale, "en");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn native_theme_defaults_to_atrium_dark() {
        let dir = temp_dir("theme");
        let state = BackendState::new(dir.clone(), Arc::new(MemoryCredentialBackend::new()));
        let theme = state.native_theme();
        assert_eq!(theme.appearance, security::ThemeAppearance::Dark);
        assert_eq!(theme.background, (0x0f, 0x11, 0x15));
        let _ = std::fs::remove_dir_all(dir);
    }
}
