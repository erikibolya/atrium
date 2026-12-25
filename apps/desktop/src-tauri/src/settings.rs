//! Non-secret desktop settings and window-bounds persistence.
//!
//! Stored as JSON under the OS app-config directory (user profile ACLs, never
//! `tauri-plugin-store` for credentials, never localStorage). The type deliberately has no
//! credential fields: tokens/sessions live exclusively in the OS keyring (`auth.rs`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::auth::Profile;
use crate::security::{
    normalize_server_url, parse_hex_color, validate_locale, validate_theme_preference,
};

/// Settings file name inside the app config directory.
pub const SETTINGS_FILE: &str = "settings.json";
/// Current settings schema version.
pub const SETTINGS_VERSION: u32 = 1;

/// Persisted window bounds (logical pixels) keyed by window label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowBounds {
    /// X position.
    pub x: i32,
    /// Y position.
    pub y: i32,
    /// Outer width.
    pub width: u32,
    /// Outer height.
    pub height: u32,
}

/// Notification opt-in and quiet controls (non-secret).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotificationPreferences {
    /// OS notifications are opt-in and default off.
    #[serde(default)]
    pub enabled: bool,
    /// Mute all OS notifications while keeping the in-app center live.
    #[serde(default)]
    pub muted: bool,
    /// Do-not-disturb toggle.
    #[serde(default)]
    pub do_not_disturb: bool,
    /// Enable quiet hours window.
    #[serde(default)]
    pub quiet_hours_enabled: bool,
    /// Quiet hours start in local `HH:MM` (24h).
    #[serde(default = "default_quiet_start")]
    pub quiet_hours_start: String,
    /// Quiet hours end in local `HH:MM` (24h).
    #[serde(default = "default_quiet_end")]
    pub quiet_hours_end: String,
}

fn default_quiet_start() -> String {
    "22:00".to_owned()
}

fn default_quiet_end() -> String {
    "07:00".to_owned()
}

impl Default for NotificationPreferences {
    fn default() -> Self {
        Self {
            enabled: false,
            muted: false,
            do_not_disturb: false,
            quiet_hours_enabled: false,
            quiet_hours_start: default_quiet_start(),
            quiet_hours_end: default_quiet_end(),
        }
    }
}

fn default_theme_preference() -> String {
    "atrium-dark".to_owned()
}

fn default_theme_appearance() -> String {
    "dark".to_owned()
}

fn default_theme_background() -> String {
    "#0f1115".to_owned()
}

fn default_locale() -> String {
    "en".to_owned()
}

/// All persisted non-secret desktop settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Schema version.
    #[serde(default = "default_settings_version")]
    pub version: u32,
    /// Selected profile id.
    #[serde(default)]
    pub active_profile_id: Option<String>,
    /// Server profiles (URL + display name only, no secrets).
    #[serde(default)]
    pub profiles: Vec<Profile>,
    /// Theme preference id (`system`, built-in or custom id).
    #[serde(default = "default_theme_preference")]
    pub theme_preference: String,
    /// Last resolved theme appearance for native window chrome before paint.
    #[serde(default = "default_theme_appearance")]
    pub theme_appearance: String,
    /// Last resolved window background colour for native window chrome before paint.
    #[serde(default = "default_theme_background")]
    pub theme_background: String,
    /// UI locale (`en` or `cs`).
    #[serde(default = "default_locale")]
    pub locale: String,
    /// Remembered window bounds per label.
    #[serde(default)]
    pub window_bounds: BTreeMap<String, WindowBounds>,
    /// Notification preferences.
    #[serde(default)]
    pub notifications: NotificationPreferences,
    /// Start-at-login preference (default off, user opt-in).
    #[serde(default)]
    pub autostart: bool,
}

fn default_settings_version() -> u32 {
    SETTINGS_VERSION
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            active_profile_id: None,
            profiles: Vec::new(),
            theme_preference: default_theme_preference(),
            theme_appearance: default_theme_appearance(),
            theme_background: default_theme_background(),
            locale: default_locale(),
            window_bounds: BTreeMap::new(),
            notifications: NotificationPreferences::default(),
            autostart: false,
        }
    }
}

/// Partial settings update accepted from the WebView.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsPatch {
    /// Locale preference.
    #[serde(default)]
    pub locale: Option<String>,
    /// Theme preference id.
    #[serde(default)]
    pub theme_preference: Option<String>,
    /// Resolved native appearance + background.
    #[serde(default)]
    pub theme_appearance: Option<String>,
    /// Resolved native background colour.
    #[serde(default)]
    pub theme_background: Option<String>,
    /// Notification preferences (complete object).
    #[serde(default)]
    pub notifications: Option<NotificationPreferences>,
    /// Autostart opt-in.
    #[serde(default)]
    pub autostart: Option<bool>,
}

/// Validation failure with a value-free message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsError {
    /// Stable code.
    pub code: &'static str,
    /// Generic message.
    pub message: &'static str,
}

impl SettingsError {
    const fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }
}

/// Validates a `HH:MM` local time string.
pub fn validate_hhmm(raw: &str) -> bool {
    let Some((hour, minute)) = raw.split_once(':') else {
        return false;
    };
    if hour.len() != 2 || minute.len() != 2 {
        return false;
    }
    if !hour.bytes().all(|byte| byte.is_ascii_digit())
        || !minute.bytes().all(|byte| byte.is_ascii_digit())
    {
        return false;
    }
    let Ok(hour_value) = hour.parse::<u8>() else {
        return false;
    };
    let Ok(minute_value) = minute.parse::<u8>() else {
        return false;
    };
    hour_value < 24 && minute_value < 60
}

impl NotificationPreferences {
    /// Validates quiet-hour times and bounds.
    pub fn validate(&self) -> Result<(), SettingsError> {
        if !validate_hhmm(&self.quiet_hours_start) || !validate_hhmm(&self.quiet_hours_end) {
            return Err(SettingsError::new(
                "invalid_settings",
                "Quiet hours must use HH:MM format.",
            ));
        }
        Ok(())
    }
}

impl Settings {
    /// Validates the whole settings object (defensive on load/update).
    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.version != SETTINGS_VERSION {
            return Err(SettingsError::new(
                "invalid_settings",
                "Unsupported settings version.",
            ));
        }
        validate_locale(&self.locale)
            .map_err(|_| SettingsError::new("invalid_settings", "Unsupported locale."))?;
        validate_theme_preference(&self.theme_preference)
            .map_err(|_| SettingsError::new("invalid_settings", "Invalid theme preference."))?;
        crate::security::ThemeAppearance::parse(&self.theme_appearance)
            .map_err(|_| SettingsError::new("invalid_settings", "Invalid theme appearance."))?;
        parse_hex_color(&self.theme_background)
            .map_err(|_| SettingsError::new("invalid_settings", "Invalid theme background."))?;
        self.notifications.validate()?;
        let mut seen = std::collections::BTreeSet::new();
        for profile in &self.profiles {
            profile
                .validate()
                .map_err(|_| SettingsError::new("invalid_settings", "Invalid profile entry."))?;
            if !seen.insert(profile.id.as_str()) {
                return Err(SettingsError::new(
                    "invalid_settings",
                    "Duplicate profile id.",
                ));
            }
        }
        if let Some(active) = self.active_profile_id.as_deref() {
            if !self.profiles.iter().any(|profile| profile.id == active) {
                return Err(SettingsError::new(
                    "invalid_settings",
                    "Active profile does not exist.",
                ));
            }
        }
        for (label, bounds) in &self.window_bounds {
            if !crate::windows::WindowLabel::parse(label).is_some() {
                return Err(SettingsError::new(
                    "invalid_settings",
                    "Unknown window label in bounds.",
                ));
            }
            if bounds.width == 0 || bounds.height == 0 {
                return Err(SettingsError::new(
                    "invalid_settings",
                    "Window bounds must be positive.",
                ));
            }
        }
        Ok(())
    }

    /// Applies a validated patch.
    pub fn apply_patch(&mut self, patch: &SettingsPatch) -> Result<(), SettingsError> {
        let mut next = self.clone();
        if let Some(locale) = patch.locale.as_deref() {
            next.locale = validate_locale(locale)
                .map_err(|_| SettingsError::new("invalid_settings", "Unsupported locale."))?;
        }
        if let Some(theme) = patch.theme_preference.as_deref() {
            next.theme_preference = validate_theme_preference(theme)
                .map_err(|_| SettingsError::new("invalid_settings", "Invalid theme preference."))?;
        }
        if let Some(appearance) = patch.theme_appearance.as_deref() {
            crate::security::ThemeAppearance::parse(appearance)
                .map_err(|_| SettingsError::new("invalid_settings", "Invalid theme appearance."))?;
            next.theme_appearance = appearance.to_owned();
        }
        if let Some(background) = patch.theme_background.as_deref() {
            parse_hex_color(background)
                .map_err(|_| SettingsError::new("invalid_settings", "Invalid theme background."))?;
            next.theme_background = background.to_owned();
        }
        if let Some(notifications) = patch.notifications.as_ref() {
            notifications.validate()?;
            next.notifications = notifications.clone();
        }
        if let Some(autostart) = patch.autostart {
            next.autostart = autostart;
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Adds or replaces a profile (validated).
    pub fn upsert_profile(&mut self, profile: Profile) -> Result<(), SettingsError> {
        profile
            .validate()
            .map_err(|_| SettingsError::new("invalid_profile", "Profile is invalid."))?;
        if let Some(existing) = self
            .profiles
            .iter_mut()
            .find(|existing| existing.id == profile.id)
        {
            *existing = profile;
        } else {
            self.profiles.push(profile);
        }
        if self.active_profile_id.is_none() {
            self.active_profile_id = self.profiles.last().map(|profile| profile.id.clone());
        }
        Ok(())
    }

    /// Removes a profile and returns whether it existed.
    pub fn remove_profile(&mut self, profile_id: &str) -> bool {
        let before = self.profiles.len();
        self.profiles.retain(|profile| profile.id != profile_id);
        if self.active_profile_id.as_deref() == Some(profile_id) {
            self.active_profile_id = self.profiles.first().map(|profile| profile.id.clone());
        }
        self.profiles.len() != before
    }

    /// Returns the active profile.
    #[must_use]
    pub fn active_profile(&self) -> Option<&Profile> {
        let id = self.active_profile_id.as_deref()?;
        self.profiles.iter().find(|profile| profile.id == id)
    }

    /// Returns a profile by id.
    #[must_use]
    pub fn profile(&self, profile_id: &str) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|profile| profile.id == profile_id)
    }
}

/// JSON file-backed settings store. Writes are atomic (temp file + rename).
#[derive(Debug, Clone)]
pub struct SettingsStore {
    dir: PathBuf,
}

impl SettingsStore {
    /// Creates a store rooted at `dir` (tests pass a temp dir; app uses Tauri app config dir).
    #[must_use]
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Settings file path.
    #[must_use]
    pub fn path(&self) -> PathBuf {
        self.dir.join(SETTINGS_FILE)
    }

    /// Loads settings; missing or corrupt files fall back to defaults (fail-safe, never panics).
    #[must_use]
    pub fn load(&self) -> Settings {
        let path = self.path();
        let Ok(raw) = fs::read_to_string(&path) else {
            return Settings::default();
        };
        match serde_json::from_str::<Settings>(&raw) {
            Ok(settings) if settings.validate().is_ok() => settings,
            _ => Settings::default(),
        }
    }

    /// Saves settings atomically. Creates the directory if required.
    pub fn save(&self, settings: &Settings) -> Result<(), SettingsError> {
        settings.validate()?;
        fs::create_dir_all(&self.dir).map_err(|_| {
            SettingsError::new("settings_io", "Could not create settings directory.")
        })?;
        let json = serde_json::to_string_pretty(settings)
            .map_err(|_| SettingsError::new("settings_io", "Could not serialise settings."))?;
        let tmp = self.dir.join(format!("{SETTINGS_FILE}.tmp"));
        fs::write(&tmp, json)
            .map_err(|_| SettingsError::new("settings_io", "Could not write settings."))?;
        fs::rename(&tmp, self.path())
            .map_err(|_| SettingsError::new("settings_io", "Could not replace settings file."))?;
        Ok(())
    }
}

/// Validates a profile-like pair before it is stored. Used by settings tests and load checks.
pub fn canonical_server_url(raw: &str) -> Result<String, SettingsError> {
    normalize_server_url(raw)
        .map_err(|_| SettingsError::new("invalid_profile", "Server URL is invalid."))
}

/// Returns true when `path` is inside `root` (simple lexical containment for test/settings dirs).
#[must_use]
pub fn is_within(root: &Path, path: &Path) -> bool {
    path.starts_with(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "atrium-desktop-test-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or_default()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn defaults_are_opt_in_and_dark() {
        let defaults = Settings::default();
        assert_eq!(defaults.locale, "en");
        assert_eq!(defaults.theme_preference, "atrium-dark");
        assert_eq!(defaults.theme_appearance, "dark");
        assert_eq!(defaults.theme_background, "#0f1115");
        assert!(!defaults.notifications.enabled);
        assert!(!defaults.notifications.muted);
        assert!(!defaults.autostart);
        assert!(defaults.validate().is_ok());
    }

    #[test]
    fn settings_round_trip_without_credential_fields() {
        let dir = temp_dir("roundtrip");
        let store = SettingsStore::new(&dir);
        let mut settings = Settings {
            locale: "cs".to_owned(),
            theme_preference: "system".to_owned(),
            notifications: NotificationPreferences {
                enabled: true,
                quiet_hours_enabled: true,
                ..NotificationPreferences::default()
            },
            ..Settings::default()
        };
        settings.window_bounds.insert(
            "hub".to_owned(),
            WindowBounds {
                x: 10,
                y: 20,
                width: 1200,
                height: 800,
            },
        );
        let profile = Profile::new("Local", "http://127.0.0.1:8080").unwrap();
        settings.upsert_profile(profile.clone()).unwrap();
        settings.active_profile_id = Some(profile.id.clone());
        store.save(&settings).unwrap();

        let loaded = store.load();
        assert_eq!(loaded.locale, "cs");
        assert_eq!(
            loaded.active_profile().unwrap().server_url,
            "http://127.0.0.1:8080"
        );
        assert_eq!(loaded.window_bounds["hub"].width, 1200);
        assert!(loaded.notifications.enabled);

        let raw = fs::read_to_string(store.path()).unwrap();
        assert!(!raw.contains("token"));
        assert!(!raw.contains("password"));
        assert!(!raw.contains("atr_pat_"));
        assert!(!raw.contains("csrf"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_or_secret_injected_settings_fall_back_to_defaults() {
        let dir = temp_dir("corrupt");
        let store = SettingsStore::new(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(store.path(), "{ not json").unwrap();
        assert_eq!(store.load(), Settings::default());
        fs::write(
            store.path(),
            r#"{"version":1,"locale":"en","token":"atr_pat_TEST_should_not_load"}"#,
        )
        .unwrap();
        assert_eq!(store.load(), Settings::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn patch_validation_rejects_bad_values_and_keeps_previous_state() {
        let mut settings = Settings::default();
        let bad_theme = SettingsPatch {
            theme_preference: Some("../evil".to_owned()),
            ..SettingsPatch::default()
        };
        assert!(settings.apply_patch(&bad_theme).is_err());
        assert_eq!(settings.theme_preference, "atrium-dark");

        let bad_locale = SettingsPatch {
            locale: Some("de".to_owned()),
            ..SettingsPatch::default()
        };
        assert!(settings.apply_patch(&bad_locale).is_err());

        let bad_quiet = SettingsPatch {
            notifications: Some(NotificationPreferences {
                quiet_hours_start: "25:00".to_owned(),
                ..NotificationPreferences::default()
            }),
            ..SettingsPatch::default()
        };
        assert!(settings.apply_patch(&bad_quiet).is_err());

        let good = SettingsPatch {
            locale: Some("cs".to_owned()),
            theme_preference: Some("atrium-light".to_owned()),
            theme_appearance: Some("light".to_owned()),
            theme_background: Some("#eef1f5".to_owned()),
            notifications: Some(NotificationPreferences {
                enabled: true,
                quiet_hours_start: "21:30".to_owned(),
                quiet_hours_end: "06:45".to_owned(),
                ..NotificationPreferences::default()
            }),
            autostart: Some(true),
        };
        settings.apply_patch(&good).unwrap();
        assert_eq!(settings.locale, "cs");
        assert_eq!(settings.theme_background, "#eef1f5");
        assert!(settings.notifications.enabled);
        assert!(settings.autostart);
    }

    #[test]
    fn profiles_upsert_remove_and_active_fallback() {
        let mut settings = Settings::default();
        let first = Profile::new("Local", "http://127.0.0.1:8080").unwrap();
        let second = Profile::new("Holly", "https://atrium.example.test/").unwrap();
        settings.upsert_profile(first.clone()).unwrap();
        assert_eq!(
            settings.active_profile_id.as_deref(),
            Some(first.id.as_str())
        );
        settings.upsert_profile(second.clone()).unwrap();
        assert_eq!(settings.profiles.len(), 2);
        assert!(settings.remove_profile(&first.id));
        assert_eq!(
            settings.active_profile_id.as_deref(),
            Some(second.id.as_str())
        );
        assert!(!settings.remove_profile("missing"));
    }

    #[test]
    fn quiet_hours_validation() {
        assert!(validate_hhmm("00:00"));
        assert!(validate_hhmm("23:59"));
        assert!(!validate_hhmm("24:00"));
        assert!(!validate_hhmm("7:00"));
        assert!(!validate_hhmm("12:60"));
        assert!(!validate_hhmm("12:0a"));
        assert!(!validate_hhmm(""));
    }
}
