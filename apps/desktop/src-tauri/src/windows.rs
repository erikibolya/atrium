//! Multi-window lifecycle and native theme plumbing for Atrium Desktop.
//!
//! Window labels are `hub`, `studio`, `capture` and `brief` (the user-facing product name for
//! `studio` is Atrium Design). `hub` is declared in `tauri.conf.json`; the other windows are
//! created lazily on first open and reused/focused afterwards. Each window has its own
//! least-privilege capability file. Bounds are remembered per label in non-secret settings.
//! Native window background/titlebar theme is applied before a window is shown to avoid flashes.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Theme, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::security::{NativeTheme, ThemeAppearance};
use crate::settings::WindowBounds;

/// Supported Atrium Desktop window labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowLabel {
    /// Primary Hub window.
    Hub,
    /// Atrium Design (Studio) window.
    Studio,
    /// Atrium Capture window.
    Capture,
    /// Atrium Brief window.
    Brief,
}

impl WindowLabel {
    /// All labels in activity-rail order.
    pub const ALL: [Self; 4] = [Self::Hub, Self::Studio, Self::Capture, Self::Brief];

    /// Stable wire/capability label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hub => "hub",
            Self::Studio => "studio",
            Self::Capture => "capture",
            Self::Brief => "brief",
        }
    }

    /// Parses a window label; `design` is accepted as an alias for `studio`.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "hub" => Some(Self::Hub),
            "studio" | "design" => Some(Self::Studio),
            "capture" => Some(Self::Capture),
            "brief" => Some(Self::Brief),
            _ => None,
        }
    }
}

/// Static window construction defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowSpec {
    /// Window label.
    pub label: WindowLabel,
    /// Native title.
    pub title: &'static str,
    /// Default width.
    pub width: f64,
    /// Default height.
    pub height: f64,
    /// Minimum width.
    pub min_width: f64,
    /// Minimum height.
    pub min_height: f64,
    /// Relative URL path used when creating the window lazily.
    pub route: &'static str,
}

/// Returns defaults for a window label.
#[must_use]
pub const fn window_spec(label: WindowLabel) -> WindowSpec {
    match label {
        WindowLabel::Hub => WindowSpec {
            label,
            title: "Atrium",
            width: 1360.0,
            height: 860.0,
            min_width: 1024.0,
            min_height: 640.0,
            route: "index.html",
        },
        WindowLabel::Studio => WindowSpec {
            label,
            title: "Atrium Design",
            width: 1440.0,
            height: 900.0,
            min_width: 960.0,
            min_height: 600.0,
            route: "index.html?window=studio",
        },
        WindowLabel::Capture => WindowSpec {
            label,
            title: "Atrium Capture",
            width: 960.0,
            height: 680.0,
            min_width: 720.0,
            min_height: 480.0,
            route: "index.html?window=capture",
        },
        WindowLabel::Brief => WindowSpec {
            label,
            title: "Atrium Brief",
            width: 1200.0,
            height: 800.0,
            min_width: 860.0,
            min_height: 560.0,
            route: "index.html?window=brief",
        },
    }
}

/// Clamps persisted bounds to safe values for the spec (never off-screen extremes or tiny sizes).
#[must_use]
pub fn sanitize_bounds(bounds: WindowBounds, spec: WindowSpec) -> WindowBounds {
    const MAX_DIMENSION: u32 = 8192;
    const MAX_COORD: i32 = 32_000;
    let min_width = spec.min_width as u32;
    let min_height = spec.min_height as u32;
    WindowBounds {
        x: bounds.x.clamp(-MAX_COORD, MAX_COORD),
        y: bounds.y.clamp(-MAX_COORD, MAX_COORD),
        width: bounds.width.clamp(min_width, MAX_DIMENSION),
        height: bounds.height.clamp(min_height, MAX_DIMENSION),
    }
}

/// Extracts logical bounds from a Tauri window for persistence.
#[must_use]
pub fn current_bounds(window: &WebviewWindow) -> Option<WindowBounds> {
    let scale = window.scale_factor().ok()?;
    if scale <= 0.0 {
        return None;
    }
    let size = window.outer_size().ok()?;
    let position = window.outer_position().ok()?;
    let width = ((f64::from(size.width)) / scale).round();
    let height = ((f64::from(size.height)) / scale).round();
    let x = (f64::from(position.x) / scale).round();
    let y = (f64::from(position.y) / scale).round();
    if width <= 0.0 || height <= 0.0 || width > f64::from(u32::MAX) || height > f64::from(u32::MAX)
    {
        return None;
    }
    Some(WindowBounds {
        x: x as i32,
        y: y as i32,
        width: width as u32,
        height: height as u32,
    })
}

/// Applies appearance and background colour to a native window.
pub fn apply_native_theme<R: tauri::Runtime>(window: &WebviewWindow<R>, theme: NativeTheme) {
    let native_theme = match theme.appearance {
        ThemeAppearance::Light => Theme::Light,
        ThemeAppearance::Dark | ThemeAppearance::HighContrast => Theme::Dark,
    };
    let _ = window.set_theme(Some(native_theme));
    let (red, green, blue) = theme.background;
    let _ = window.set_background_color(Some(tauri::window::Color(red, green, blue, 255)));
}

/// Applies a native theme to every open window.
pub fn apply_native_theme_all(app: &AppHandle, theme: NativeTheme) {
    for label in WindowLabel::ALL {
        if let Some(window) = app.get_webview_window(label.as_str()) {
            apply_native_theme(&window, theme);
        }
    }
}

/// Creates a window lazily or focuses/reuses an existing window with the same label.
///
/// The window is created hidden, themed, then shown and focused to avoid a white flash.
pub fn ensure_window<R: tauri::Runtime>(
    app: &AppHandle<R>,
    label: WindowLabel,
    bounds: Option<WindowBounds>,
    theme: NativeTheme,
) -> tauri::Result<WebviewWindow<R>> {
    if let Some(existing) = app.get_webview_window(label.as_str()) {
        let _ = existing.unminimize();
        apply_native_theme(&existing, theme);
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(existing);
    }
    let spec = window_spec(label);
    let (red, green, blue) = theme.background;
    let builder =
        WebviewWindowBuilder::new(app, spec.label.as_str(), WebviewUrl::App(spec.route.into()))
            .title(spec.title)
            .inner_size(spec.width, spec.height)
            .min_inner_size(spec.min_width, spec.min_height)
            .visible(false)
            .background_color(tauri::window::Color(red, green, blue, 255));
    let builder = match bounds {
        Some(raw) => {
            let safe = sanitize_bounds(raw, spec);
            builder
                .position(f64::from(safe.x), f64::from(safe.y))
                .inner_size(f64::from(safe.width), f64::from(safe.height))
        }
        None => builder.center(),
    };
    let window = builder.build()?;
    apply_native_theme(&window, theme);
    let _ = window.show();
    let _ = window.set_focus();
    Ok(window)
}

/// Shows and focuses an existing window, creating it if missing.
pub fn show_or_create<R: tauri::Runtime>(
    app: &AppHandle<R>,
    label: WindowLabel,
    bounds: Option<WindowBounds>,
    theme: NativeTheme,
) {
    let _ = ensure_window(app, label, bounds, theme);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn tauri_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn read_json(relative: &str) -> serde_json::Value {
        let raw = fs::read_to_string(tauri_root().join(relative)).expect("read json");
        serde_json::from_str(&raw).expect("parse json")
    }

    #[test]
    fn window_labels_and_specs_match_product_names() {
        assert_eq!(WindowLabel::ALL.len(), 4);
        assert_eq!(WindowLabel::parse("studio"), Some(WindowLabel::Studio));
        assert_eq!(WindowLabel::parse("design"), Some(WindowLabel::Studio));
        assert_eq!(WindowLabel::parse("ops"), None);
        assert_eq!(window_spec(WindowLabel::Hub).title, "Atrium");
        assert_eq!(window_spec(WindowLabel::Studio).title, "Atrium Design");
        assert_eq!(window_spec(WindowLabel::Capture).title, "Atrium Capture");
        assert_eq!(window_spec(WindowLabel::Brief).title, "Atrium Brief");
        for label in WindowLabel::ALL {
            let spec = window_spec(label);
            assert!(spec.width >= spec.min_width);
            assert!(spec.height >= spec.min_height);
            assert!(spec.route.starts_with("index.html"));
            if label != WindowLabel::Hub {
                assert!(spec.route.contains("?window="));
            }
        }
    }

    #[test]
    fn bounds_are_clamped_to_safe_positive_values() {
        let spec = window_spec(WindowLabel::Hub);
        let sanitized = sanitize_bounds(
            WindowBounds {
                x: -99_999,
                y: 99_999,
                width: 10,
                height: 100_000,
            },
            spec,
        );
        assert_eq!(sanitized.x, -32_000);
        assert_eq!(sanitized.y, 32_000);
        assert_eq!(sanitized.width, spec.min_width as u32);
        assert_eq!(sanitized.height, 8192);

        let valid = WindowBounds {
            x: 100,
            y: 120,
            width: 1400,
            height: 900,
        };
        assert_eq!(sanitize_bounds(valid, spec), valid);
    }

    #[test]
    fn capability_files_are_least_privilege_and_match_windows() {
        for label in WindowLabel::ALL {
            let capability = read_json(&format!("capabilities/{}.json", label.as_str()));
            let expected_identifier = format!("atrium-{}", label.as_str());
            assert_eq!(
                capability["identifier"].as_str(),
                Some(expected_identifier.as_str())
            );
            let windows: Vec<&str> = capability["windows"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(serde_json::Value::as_str)
                .collect();
            assert_eq!(windows, vec![label.as_str()]);
            let permissions: Vec<&str> = capability["permissions"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(serde_json::Value::as_str)
                .collect();
            assert!(!permissions.is_empty());
            for permission in permissions {
                assert!(
                    permission.starts_with("core:"),
                    "unexpected non-core permission {permission}"
                );
                assert!(
                    !permission.contains('*'),
                    "wildcard permissions are not allowed: {permission}"
                );
                assert!(
                    !permission.contains("shell") && !permission.contains("fs:"),
                    "broad shell/fs permission not allowed: {permission}"
                );
            }
        }
    }

    #[test]
    fn tauri_config_csp_and_security_defaults_are_strict() {
        let config = read_json("tauri.conf.json");
        assert_eq!(config["identifier"].as_str(), Some("dev.erikibolya.atrium"));
        assert_eq!(config["app"]["withGlobalTauri"].as_bool(), Some(false));
        let csp = config["app"]["security"]["csp"]
            .as_str()
            .expect("non-null CSP");
        assert!(!csp.trim().is_empty());
        assert!(csp.contains("default-src 'self'"));
        assert!(csp.contains("script-src 'self'"));
        assert!(!csp.contains("'unsafe-eval'"));
        assert!(!csp.contains("script-src 'unsafe-inline'"));
        let connect_src = csp
            .split(';')
            .map(str::trim)
            .find(|directive| directive.starts_with("connect-src"))
            .expect("connect-src directive");
        // Auth transport decision: Rust proxy keeps CSP tight; no wildcard or remote http(s) origins.
        let connect_tokens: Vec<&str> = connect_src.split_whitespace().skip(1).collect();
        for token in &connect_tokens {
            assert!(
                matches!(*token, "'self'" | "ipc:" | "http://ipc.localhost"),
                "unexpected connect-src token: {token}"
            );
        }
        assert!(!connect_src.contains('*'));
        assert!(!connect_src.contains("ws:"));
        assert!(!connect_src.contains("https:"));
        let windows = config["app"]["windows"].as_array().unwrap();
        let hub = windows
            .iter()
            .find(|window| window["label"].as_str() == Some("hub"))
            .expect("hub window");
        assert_eq!(hub["visible"].as_bool(), Some(false));
    }
}
