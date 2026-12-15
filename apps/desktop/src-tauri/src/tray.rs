//! System tray placeholder for Atrium Desktop.
//!
//! Menu: Open Hub, Capture, Check for updates (P6-07 wiring), Quit Atrium.
//! Left-click toggles/focuses the Hub window. Dynamic Studio/Capture/Brief
//! window creation is a P6-01 integration follow-up (see apps/desktop/README.md).

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager,
};

/// Registers the Atrium tray icon and its placeholder menu.
pub fn setup_tray(app: &mut App) -> tauri::Result<()> {
    let open_hub = MenuItem::with_id(app, "open-hub", "Open Hub", true, None::<&str>)?;
    let open_capture = MenuItem::with_id(app, "open-capture", "Capture", true, None::<&str>)?;
    let check_updates =
        MenuItem::with_id(app, "check-updates", "Check for updates", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Atrium", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&open_hub, &open_capture, &check_updates, &quit],
    )?;

    let mut builder = TrayIconBuilder::with_id("atrium-tray")
        .tooltip("Atrium")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open-hub" => focus_window(app, "hub"),
            "open-capture" => focus_window(app, "capture"),
            "check-updates" => {
                // Updater channels/signing are planned in P6-07; focus Hub until then.
                focus_window(app, "hub");
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                focus_or_toggle_hub(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

fn focus_window(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn focus_or_toggle_hub(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("hub") {
        let visible = window.is_visible().unwrap_or(false);
        let focused = window.is_focused().unwrap_or(false);
        if visible && focused {
            let _ = window.hide();
        } else {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}
