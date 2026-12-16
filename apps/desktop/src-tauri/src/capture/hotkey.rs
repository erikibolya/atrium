//! Global hotkey validation and registration state (Windows first, fail-closed elsewhere).
//!
//! On Windows [`SystemHotkeyRegistrar`] uses the native `RegisterHotKey` backend on a dedicated
//! message-pump thread; on other platforms it fails closed with `hotkey_unavailable`. The manager
//! keeps conflict-safe registration/unregistration state behind an injectable
//! [`HotkeyRegistrar`] trait so tests and platform backends can exercise it without modifying
//! host configuration.

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use super::error::{CaptureCommandError, CaptureResult};

/// Suggested default screenshot hotkey (configurable via shell settings/commands).
pub const DEFAULT_SCREENSHOT_HOTKEY: &str = "Ctrl+Shift+4";

/// Serializable hotkey registration status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyStatus {
    /// Whether a native registration backend is available.
    pub supported: bool,
    /// Currently registered accelerator (canonical form).
    pub accelerator: Option<String>,
    /// Backend name (`unavailable`, `fake`, `windows`, ...).
    pub backend: String,
    /// Last typed error code when registration failed.
    pub error: Option<String>,
}

/// Injectable registrar for global hotkeys.
pub trait HotkeyRegistrar: Send + Sync {
    fn backend_name(&self) -> &str;
    fn supported(&self) -> bool {
        true
    }
    fn register(&self, accelerator: &str) -> CaptureResult<()>;
    fn unregister(&self, accelerator: &str) -> CaptureResult<()>;
}

/// Default fail-closed registrar: no OS hotkey is registered in this build.
pub struct UnavailableHotkeyRegistrar;

impl UnavailableHotkeyRegistrar {
    /// Creates the fail-closed registrar.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl Default for UnavailableHotkeyRegistrar {
    fn default() -> Self {
        Self
    }
}

impl HotkeyRegistrar for UnavailableHotkeyRegistrar {
    fn backend_name(&self) -> &str {
        "unavailable"
    }

    fn supported(&self) -> bool {
        false
    }

    fn register(&self, _accelerator: &str) -> CaptureResult<()> {
        Err(CaptureCommandError::new(
            "hotkey_unavailable",
            "Global hotkey registration is unavailable on this build.",
        ))
    }

    fn unregister(&self, _accelerator: &str) -> CaptureResult<()> {
        Ok(())
    }
}

/// Production hotkey registrar: Windows `RegisterHotKey` backend, fail-closed elsewhere.
#[cfg(windows)]
pub type SystemHotkeyRegistrar = super::windows::WindowsHotkeyRegistrar;

/// Production hotkey registrar: Windows `RegisterHotKey` backend, fail-closed elsewhere.
#[cfg(not(windows))]
pub type SystemHotkeyRegistrar = UnavailableHotkeyRegistrar;

/// Validates and canonicalizes an accelerator string (e.g. `Ctrl+Shift+4`).
///
/// The accelerator must be bounded, free of control characters, use known modifiers and end in
/// an allowlisted key. Bare keys require PrintScreen or a function key so capture cannot be
/// bound to a normal typing key.
pub fn validate_hotkey(accelerator: &str) -> CaptureResult<String> {
    if accelerator.chars().any(char::is_control) {
        return Err(CaptureCommandError::new(
            "invalid_hotkey",
            "Hotkey must be a bounded accelerator string.",
        ));
    }
    let raw = accelerator.trim();
    if raw.is_empty() || raw.len() > 64 {
        return Err(CaptureCommandError::new(
            "invalid_hotkey",
            "Hotkey must be a bounded accelerator string.",
        ));
    }
    let mut parts = raw.split('+').map(str::trim).collect::<Vec<_>>();
    if parts.iter().any(|part| part.is_empty()) {
        return Err(CaptureCommandError::new(
            "invalid_hotkey",
            "Hotkey contains an empty token.",
        ));
    }
    let key_raw = parts.pop().unwrap_or_default();
    let mut modifiers: Vec<&'static str> = Vec::new();
    for modifier in parts {
        let canonical = match modifier.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl",
            "alt" => "Alt",
            "shift" => "Shift",
            "super" | "meta" | "win" => "Super",
            _ => {
                return Err(CaptureCommandError::new(
                    "invalid_hotkey",
                    "Hotkey contains an unknown modifier.",
                ));
            }
        };
        if modifiers.contains(&canonical) {
            return Err(CaptureCommandError::new(
                "invalid_hotkey",
                "Hotkey contains a duplicate modifier.",
            ));
        }
        modifiers.push(canonical);
    }
    let key = canonical_key(key_raw)?;
    let bare_allowed = key == "PrintScreen" || (key.starts_with('F') && key != "F");
    if modifiers.is_empty() && !bare_allowed {
        return Err(CaptureCommandError::new(
            "invalid_hotkey",
            "Hotkey needs a modifier for typing keys.",
        ));
    }
    let mut output: Vec<String> = modifiers.iter().map(|item| (*item).to_string()).collect();
    output.push(key);
    Ok(output.join("+"))
}

fn canonical_key(raw: &str) -> CaptureResult<String> {
    if raw.chars().count() == 1 {
        let ch = raw.chars().next().unwrap_or_default();
        if ch.is_ascii_alphanumeric() {
            return Ok(ch.to_ascii_uppercase().to_string());
        }
        return Err(CaptureCommandError::new(
            "invalid_hotkey",
            "Unsupported hotkey key.",
        ));
    }
    let lower = raw.to_ascii_lowercase();
    let named = match lower.as_str() {
        "printscreen" | "prtsc" => "PrintScreen",
        "space" => "Space",
        "insert" | "ins" => "Insert",
        "home" => "Home",
        "delete" | "del" => "Delete",
        "end" => "End",
        "pageup" | "pgup" => "PageUp",
        "pagedown" | "pgdn" => "PageDown",
        "escape" | "esc" => "Escape",
        "tab" => "Tab",
        "f1" => "F1",
        "f2" => "F2",
        "f3" => "F3",
        "f4" => "F4",
        "f5" => "F5",
        "f6" => "F6",
        "f7" => "F7",
        "f8" => "F8",
        "f9" => "F9",
        "f10" => "F10",
        "f11" => "F11",
        "f12" => "F12",
        _ => {
            return Err(CaptureCommandError::new(
                "invalid_hotkey",
                "Unsupported hotkey key.",
            ));
        }
    };
    Ok(named.to_string())
}

struct ManagerState {
    active: Option<String>,
    last_error: Option<String>,
}

/// Conflict-safe registration manager over an injectable registrar.
pub struct HotkeyManager {
    registrar: Arc<dyn HotkeyRegistrar>,
    state: Mutex<ManagerState>,
}

impl HotkeyManager {
    #[must_use]
    pub fn new(registrar: Arc<dyn HotkeyRegistrar>) -> Self {
        Self {
            registrar,
            state: Mutex::new(ManagerState {
                active: None,
                last_error: None,
            }),
        }
    }

    #[must_use]
    pub fn status(&self) -> HotkeyStatus {
        let guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        HotkeyStatus {
            supported: self.registrar.supported(),
            accelerator: guard.active.clone(),
            backend: self.registrar.backend_name().to_string(),
            error: guard.last_error.clone(),
        }
    }

    /// Registers a validated accelerator, unregistering a previous different one first.
    pub fn register(&self, accelerator: &str) -> CaptureResult<HotkeyStatus> {
        let canonical = validate_hotkey(accelerator)?;
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.active.as_deref() == Some(canonical.as_str()) {
            guard.last_error = None;
            return Ok(self.status_unlocked(&guard));
        }
        if !self.registrar.supported() {
            let error = CaptureCommandError::new(
                "hotkey_unavailable",
                "Global hotkey registration is unavailable on this build.",
            );
            guard.last_error = Some(error.code.clone());
            return Err(error);
        }
        if let Some(previous) = guard.active.clone() {
            if let Err(error) = self.registrar.unregister(&previous) {
                guard.last_error = Some(error.code.clone());
                return Err(error);
            }
            guard.active = None;
        }
        match self.registrar.register(&canonical) {
            Ok(()) => {
                guard.active = Some(canonical);
                guard.last_error = None;
                Ok(self.status_unlocked(&guard))
            }
            Err(error) => {
                guard.active = None;
                guard.last_error = Some(error.code.clone());
                Err(error)
            }
        }
    }

    /// Unregisters the active accelerator (idempotent when nothing is registered).
    pub fn unregister(&self) -> CaptureResult<HotkeyStatus> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(active) = guard.active.clone() {
            if let Err(error) = self.registrar.unregister(&active) {
                guard.last_error = Some(error.code.clone());
                return Err(error);
            }
            guard.active = None;
        }
        guard.last_error = None;
        Ok(self.status_unlocked(&guard))
    }

    fn status_unlocked(&self, guard: &ManagerState) -> HotkeyStatus {
        HotkeyStatus {
            supported: self.registrar.supported(),
            accelerator: guard.active.clone(),
            backend: self.registrar.backend_name().to_string(),
            error: guard.last_error.clone(),
        }
    }
}
