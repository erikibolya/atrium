//! Atrium Desktop Tauri v2 shell (P6-01 foundation).
//!
//! Separate Cargo workspace (`[workspace]` in `Cargo.toml`) so the root
//! `cargo test --workspace` never requires WebView/GTK libraries.

mod tray;

use tauri::Manager;

/// Builds and runs the Atrium Desktop application.
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            tray::setup_tray(app)?;
            // The hub window is declared in `tauri.conf.json`. Show/focus it once the
            // tray exists; theme-to-native-window background sync before show is a
            // P6-01 integration follow-up (see apps/desktop/README.md).
            if let Some(hub) = app.get_webview_window("hub") {
                let _ = hub.show();
                let _ = hub.set_focus();
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "hub" {
                    // Hide the primary window to the tray instead of exiting.
                    // Explicit Quit from the tray menu exits the process; the
                    // EXITING flag / updater relaunch handling lands with P6-07.
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Atrium Desktop");
}
