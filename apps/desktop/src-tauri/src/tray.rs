//! System tray for Atrium Desktop.
//!
//! Menu: Needs attention badge, Open Hub/Design/Capture/Brief, Check for updates, Quit Atrium.
//! Left-click toggles/focuses the Hub window. Closing any window hides it to the tray unless the
//! explicit exit flag is set (`BackendState::request_exit`), which Quit and updater relaunches
//! use. Window creation is delegated to `windows::ensure_window` with remembered bounds and the
//! native theme applied before show.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager, Wry};

use crate::notifications::{tray_attention_label, tray_tooltip, TrayBadge};
use crate::windows::WindowLabel;

/// Managed tray menu handles updated by P6-02 badge updates.
pub struct TrayHandles {
    /// "Needs attention (N)" menu item.
    pub attention: MenuItem<Wry>,
    check_updates: MenuItem<Wry>,
}

fn check_label(locale: &str) -> &'static str {
    if locale == "cs" {
        "Zkontrolovat aktualizace"
    } else {
        "Check for updates"
    }
}

pub(crate) fn update_locale(app: &AppHandle, locale: &str) {
    if let Some(handles) = app.try_state::<TrayHandles>() {
        let _ = handles.check_updates.set_text(check_label(locale));
    }
}

/// Registers the Atrium tray icon and its menu.
pub fn setup_tray(app: &mut App) -> tauri::Result<()> {
    let attention = MenuItem::with_id(
        app,
        "needs-attention",
        tray_attention_label(0),
        true,
        None::<&str>,
    )?;
    let open_hub = MenuItem::with_id(app, "open-hub", "Open Hub", true, None::<&str>)?;
    let open_design = MenuItem::with_id(app, "open-studio", "Open Design", true, None::<&str>)?;
    let open_capture = MenuItem::with_id(app, "open-capture", "Open Capture", true, None::<&str>)?;
    let open_brief = MenuItem::with_id(app, "open-brief", "Open Brief", true, None::<&str>)?;
    let check_updates = MenuItem::with_id(
        app,
        "check-updates",
        check_label(&app.state::<crate::BackendState>().settings().locale),
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Quit Atrium", true, None::<&str>)?;
    let separator_a = PredefinedMenuItem::separator(app)?;
    let separator_b = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[
            &attention,
            &separator_a,
            &open_hub,
            &open_design,
            &open_capture,
            &open_brief,
            &separator_b,
            &check_updates,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("atrium-tray")
        .tooltip("Atrium")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "needs-attention" | "open-hub" => open_window(app, WindowLabel::Hub),
            "open-studio" => open_window(app, WindowLabel::Studio),
            "open-capture" => open_window(app, WindowLabel::Capture),
            "open-brief" => open_window(app, WindowLabel::Brief),
            "check-updates" => {
                crate::open_window_then(app, WindowLabel::Hub, || {
                    let _ = tauri::Emitter::emit_to(app, "hub", "atrium://check-updates", ());
                });
            }
            "quit" => {
                if let Some(state) = app.try_state::<crate::BackendState>() {
                    state.request_exit();
                }
                app.exit(0);
            }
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
    app.manage(TrayHandles {
        attention,
        check_updates,
    });
    Ok(())
}

fn open_window(app: &AppHandle, label: WindowLabel) {
    crate::open_window(app, label);
}

fn focus_or_toggle_hub(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("hub") {
        let visible = window.is_visible().unwrap_or(false);
        let focused = window.is_focused().unwrap_or(false);
        if visible
            && focused
            && !app
                .try_state::<crate::capture::CaptureState>()
                .is_some_and(|s| s.keep_visible("hub"))
        {
            let _ = window.hide();
        } else {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    } else {
        crate::open_window(app, WindowLabel::Hub);
    }
}

/// Updates the tray tooltip and needs-attention menu label from shared snapshot counts.
pub fn update_tray_badge(app: &AppHandle, badge: TrayBadge) {
    if let Some(tray) = app.tray_by_id("atrium-tray") {
        let _ = tray.set_tooltip(Some(tray_tooltip(badge)));
    }
    if let Some(handles) = app.try_state::<TrayHandles>() {
        let _ = handles
            .attention
            .set_text(tray_attention_label(badge.needs_attention));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_action_follows_the_desktop_locale() {
        assert_eq!(check_label("cs"), "Zkontrolovat aktualizace");
        assert_eq!(check_label("en"), "Check for updates");
    }

    #[test]
    fn tray_tooltip_and_attention_label_reflect_counts() {
        let zero = TrayBadge {
            unread: 0,
            needs_attention: 0,
        };
        assert_eq!(tray_tooltip(zero), "Atrium");
        assert_eq!(tray_attention_label(0), "Needs attention (0)");
        let active = TrayBadge {
            unread: 5,
            needs_attention: 2,
        };
        assert_eq!(
            tray_tooltip(active),
            "Atrium — 5 unread · 2 needing attention"
        );
        assert_eq!(tray_attention_label(2), "Needs attention (2)");
    }
}
