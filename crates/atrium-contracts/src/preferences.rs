//! Additive wire contracts for per-account theme/preferences sync (P6-03).
//!
//! `GET /api/v1/me/preferences` returns an [`AccountPreferencesView`] and `PUT` accepts an
//! [`UpdatePreferencesRequest`]. Preferences are strictly validated against the P0-09
//! `packages/tokens` theme schema (version 1), including unknown-key rejection, token value
//! bounds, safe color parsing, CSS-injection rejection, custom theme caps and secret scanning.
//! Custom theme documents use the canonical camelCase JSON root fields from `packages/tokens`
//! (`schemaVersion`, `appearance`, `extends`, `tokens`) while token keys stay kebab-case.
//!
//! Optimistic concurrency uses a monotonically increasing integer `revision` exposed as
//! `ETag: W/"<revision>"`; an account without a stored row reads the defaults at revision `0`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use atrium_core::knowledge::contains_secret;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, sort_issues};

/// Preferences document schema version.
pub const PREFERENCES_SCHEMA_VERSION: u32 = 1;
/// Canonical theme document schema version (mirrors `packages/tokens` `THEME_SCHEMA_VERSION`).
pub const THEME_DOCUMENT_SCHEMA_VERSION: u32 = 1;
/// Default theme preference (Atrium Dark).
pub const DEFAULT_THEME_ID: &str = "atrium-dark";
/// Preference value that follows the operating system light/dark appearance.
pub const SYSTEM_THEME_ID: &str = "system";
/// Maximum number of custom themes stored per account.
pub const MAX_CUSTOM_THEMES: usize = 12;
/// Maximum serialized size of the preferences document in UTF-8 bytes.
pub const MAX_PREFERENCES_BYTES: usize = 64 * 1024;
/// Maximum serialized size of one custom theme document in UTF-8 bytes.
pub const MAX_THEME_DOCUMENT_BYTES: usize = 32 * 1024;
/// Maximum theme name length in Unicode scalar values.
pub const MAX_THEME_NAME_CHARS: usize = 80;
/// Maximum theme description length in Unicode scalar values.
pub const MAX_THEME_DESCRIPTION_CHARS: usize = 500;
/// Maximum custom theme identifier length in bytes.
pub const THEME_ID_MAX_BYTES: usize = 63;
/// Minimum custom theme identifier length in bytes.
pub const THEME_ID_MIN_BYTES: usize = 2;
/// Built-in theme ids from `packages/tokens`.
pub const BUILT_IN_THEME_IDS: [&str; 4] = [
    "atrium-dark",
    "atrium-light",
    "atrium-brand",
    "atrium-high-contrast",
];

/// Account UI locale.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Default,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PreferencesLocale {
    /// English (default).
    #[default]
    En,
    /// Czech.
    Cs,
}

impl PreferencesLocale {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Cs => "cs",
        }
    }

    /// Parses a persisted wire name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "en" => Some(Self::En),
            "cs" => Some(Self::Cs),
            _ => None,
        }
    }
}

impl fmt::Display for PreferencesLocale {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// UI density preference.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Default,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PreferencesDensity {
    /// Compact default professional-tool density.
    #[default]
    Compact,
    /// Comfortable looser spacing.
    Comfortable,
}

impl PreferencesDensity {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Comfortable => "comfortable",
        }
    }

    /// Parses a persisted wire name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "compact" => Some(Self::Compact),
            "comfortable" => Some(Self::Comfortable),
            _ => None,
        }
    }
}

impl fmt::Display for PreferencesDensity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Theme appearance from the canonical token schema.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ThemeAppearance {
    /// Dark surfaces.
    Dark,
    /// Light surfaces.
    Light,
    /// High-contrast accessibility appearance.
    HighContrast,
}

/// Canonical theme document validated against the P0-09 `packages/tokens` schema.
///
/// Root field names follow the canonical camelCase theme JSON (`schemaVersion`, `appearance`,
/// `extends`, `tokens`); token groups and keys match `packages/tokens` exactly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThemeDocument {
    /// Theme schema version (`1`).
    #[serde(rename = "schemaVersion")]
    pub schema_version: u32,
    /// Lowercase slug identifier matching `^[a-z0-9][a-z0-9-]{1,62}$`.
    pub id: String,
    /// Display name (1..=80 characters).
    pub name: String,
    /// Optional description (at most 500 characters).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Optional built-in base theme id; unspecified tokens inherit from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    /// Required when `extends` is absent; otherwise inherited from the base theme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<ThemeAppearance>,
    /// Token groups/keys; complete when `extends` is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<BTreeMap<String, serde_json::Value>>,
}

impl Validate for ThemeDocument {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        validate_theme_document(self, "", &mut issues);
        sort_issues(&mut issues);
        issues
    }
}

/// UI layout and window hints synced per account (bounded; used as non-secret preferences).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayoutHints {
    /// Inspector panel width in logical pixels (160..=900).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspector_width: Option<u32>,
    /// Inspector split percentage (10..=90).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspector_percent: Option<u8>,
    /// Whether the inspector is collapsed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspector_collapsed: Option<bool>,
    /// Navigation sidebar width in logical pixels (160..=600).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_width: Option<u32>,
    /// Whether the navigation sidebar is collapsed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_collapsed: Option<bool>,
    /// Last window width in logical pixels (480..=7680).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_width: Option<u32>,
    /// Last window height in logical pixels (320..=4320).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_height: Option<u32>,
    /// Whether the last window state was maximized.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_maximized: Option<bool>,
}

/// Stored preferences payload (without concurrency metadata).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreferencesDocument {
    /// Document schema version (`1`).
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    /// Selected theme id: a built-in id, a custom theme id from `custom_themes`, or `system`.
    #[serde(default = "default_theme_id")]
    pub theme_id: String,
    /// Optional accent override color (safe CSS color formats only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_override: Option<String>,
    /// UI density.
    #[serde(default)]
    pub density: PreferencesDensity,
    /// UI locale.
    #[serde(default)]
    pub locale: PreferencesLocale,
    /// Layout/window hints.
    #[serde(default)]
    pub layout: LayoutHints,
    /// Per-account custom themes (max [`MAX_CUSTOM_THEMES`]).
    #[serde(default)]
    pub custom_themes: Vec<ThemeDocument>,
}

impl Default for PreferencesDocument {
    fn default() -> Self {
        Self {
            schema_version: PREFERENCES_SCHEMA_VERSION,
            theme_id: default_theme_id(),
            accent_override: None,
            density: PreferencesDensity::default(),
            locale: PreferencesLocale::default(),
            layout: LayoutHints::default(),
            custom_themes: Vec::new(),
        }
    }
}

impl PreferencesDocument {
    /// Builds the default preferences document for an account without a stored row.
    #[must_use]
    pub fn defaults() -> Self {
        Self::default()
    }
}

impl Validate for PreferencesDocument {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        validate_preferences(self)
    }
}

fn default_schema_version() -> u32 {
    PREFERENCES_SCHEMA_VERSION
}

fn default_theme_id() -> String {
    DEFAULT_THEME_ID.to_owned()
}

/// Response for `GET /api/v1/me/preferences` and `PUT /api/v1/me/preferences`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AccountPreferencesView {
    /// Document schema version (`1`).
    pub schema_version: u32,
    /// Optimistic concurrency revision (`0` before the first saved update).
    pub revision: u64,
    /// Last saved timestamp; omitted for defaults that were never saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<Timestamp>,
    /// Selected theme id.
    pub theme_id: String,
    /// Optional accent override color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_override: Option<String>,
    /// UI density.
    pub density: PreferencesDensity,
    /// UI locale.
    pub locale: PreferencesLocale,
    /// Layout/window hints.
    pub layout: LayoutHints,
    /// Custom theme documents.
    #[serde(default)]
    pub custom_themes: Vec<ThemeDocument>,
}

impl AccountPreferencesView {
    /// Builds a view from a stored/default document plus concurrency metadata.
    #[must_use]
    pub fn from_document(
        revision: u64,
        updated_at: Option<Timestamp>,
        document: PreferencesDocument,
    ) -> Self {
        Self {
            schema_version: document.schema_version,
            revision,
            updated_at,
            theme_id: document.theme_id,
            accent_override: document.accent_override,
            density: document.density,
            locale: document.locale,
            layout: document.layout,
            custom_themes: document.custom_themes,
        }
    }

    /// Extracts the stored payload from the view.
    #[must_use]
    pub fn document(&self) -> PreferencesDocument {
        PreferencesDocument {
            schema_version: self.schema_version,
            theme_id: self.theme_id.clone(),
            accent_override: self.accent_override.clone(),
            density: self.density,
            locale: self.locale,
            layout: self.layout.clone(),
            custom_themes: self.custom_themes.clone(),
        }
    }
}

/// `PUT /api/v1/me/preferences` request body (full replacement).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePreferencesRequest {
    /// Document schema version; must be `1` when supplied.
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    /// Selected theme id; defaults to `atrium-dark`.
    #[serde(default = "default_theme_id")]
    pub theme_id: String,
    /// Optional accent override color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_override: Option<String>,
    /// UI density; defaults to `compact`.
    #[serde(default)]
    pub density: PreferencesDensity,
    /// UI locale; defaults to `en`.
    #[serde(default)]
    pub locale: PreferencesLocale,
    /// Layout/window hints.
    #[serde(default)]
    pub layout: LayoutHints,
    /// Custom themes; defaults to an empty list.
    #[serde(default)]
    pub custom_themes: Vec<ThemeDocument>,
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Default for UpdatePreferencesRequest {
    fn default() -> Self {
        let document = PreferencesDocument::default();
        Self {
            schema_version: document.schema_version,
            theme_id: document.theme_id,
            accent_override: document.accent_override,
            density: document.density,
            locale: document.locale,
            layout: document.layout,
            custom_themes: document.custom_themes,
            expected_revision: None,
        }
    }
}

impl UpdatePreferencesRequest {
    /// Converts the request into the stored preference document.
    #[must_use]
    pub fn document(&self) -> PreferencesDocument {
        PreferencesDocument {
            schema_version: self.schema_version,
            theme_id: self.theme_id.clone(),
            accent_override: self.accent_override.clone(),
            density: self.density,
            locale: self.locale,
            layout: self.layout.clone(),
            custom_themes: self.custom_themes.clone(),
        }
    }
}

impl Validate for UpdatePreferencesRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        validate_preferences(&self.document())
    }
}

/// Validates a preferences document (shared by stored documents and update requests).
#[must_use]
pub fn validate_preferences(document: &PreferencesDocument) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if document.schema_version != PREFERENCES_SCHEMA_VERSION {
        issues.push(ValidationIssue::body(
            "/schema_version",
            "unsupported_schema_version",
            format!("Unsupported schema_version; expected {PREFERENCES_SCHEMA_VERSION}."),
        ));
    }
    if document.custom_themes.len() > MAX_CUSTOM_THEMES {
        issues.push(ValidationIssue::body(
            "/custom_themes",
            "too_many",
            format!("At most {MAX_CUSTOM_THEMES} custom themes are allowed."),
        ));
    }
    let mut custom_ids: BTreeSet<String> = BTreeSet::new();
    let mut seen_ids: BTreeSet<String> = BTreeSet::new();
    for (index, theme) in document.custom_themes.iter().enumerate() {
        let base = format!("/custom_themes/{index}");
        validate_theme_document(theme, &base, &mut issues);
        if seen_ids.contains(&theme.id) {
            issues.push(ValidationIssue::body(
                format!("{base}/id"),
                "duplicate_id",
                "Custom theme ids must be unique within an account.",
            ));
        } else if is_reserved_theme_id(&theme.id) {
            issues.push(ValidationIssue::body(
                format!("{base}/id"),
                "reserved_id",
                "Custom theme id collides with a built-in or reserved theme id.",
            ));
        } else if is_valid_theme_id(&theme.id) {
            custom_ids.insert(theme.id.clone());
        }
        seen_ids.insert(theme.id.clone());
    }
    // theme_id must select a built-in theme, `system`, or one of the supplied custom themes.
    let theme_id_valid = document.theme_id == SYSTEM_THEME_ID
        || BUILT_IN_THEME_IDS.contains(&document.theme_id.as_str())
        || custom_ids.contains(&document.theme_id);
    if !theme_id_valid {
        issues.push(ValidationIssue::body(
            "/theme_id",
            "unknown_theme",
            "theme_id must be system, a built-in theme id or one of custom_themes ids.",
        ));
    }
    if let Some(accent) = document.accent_override.as_deref()
        && (contains_secret(accent) || !is_valid_color(accent))
    {
        issues.push(ValidationIssue::body(
            "/accent_override",
            "invalid_color",
            "Accent override must be a supported CSS color literal (#hex, rgb()/rgba() or hsl()/hsla()).",
        ));
    }
    validate_layout(&document.layout, &mut issues);
    if let Ok(bytes) = serde_json::to_vec(document)
        && bytes.len() > MAX_PREFERENCES_BYTES
    {
        issues.push(ValidationIssue::body(
            "",
            "too_large",
            format!("Preferences document must be at most {MAX_PREFERENCES_BYTES} bytes."),
        ));
    }
    sort_issues(&mut issues);
    issues
}

fn validate_layout(layout: &LayoutHints, issues: &mut Vec<ValidationIssue>) {
    let ranges: [(&str, Option<u32>, u32, u32); 5] = [
        ("/layout/inspector_width", layout.inspector_width, 160, 900),
        ("/layout/sidebar_width", layout.sidebar_width, 160, 600),
        ("/layout/window_width", layout.window_width, 480, 7680),
        ("/layout/window_height", layout.window_height, 320, 4320),
        (
            "/layout/inspector_percent",
            layout.inspector_percent.map(u32::from),
            10,
            90,
        ),
    ];
    for (path, value, min, max) in ranges {
        if let Some(value) = value
            && !(min..=max).contains(&value)
        {
            issues.push(ValidationIssue::body(
                path,
                "out_of_range",
                format!("Must be between {min} and {max}."),
            ));
        }
    }
}

fn is_valid_theme_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() < THEME_ID_MIN_BYTES || bytes.len() > THEME_ID_MAX_BYTES {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    bytes
        .iter()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

fn is_reserved_theme_id(value: &str) -> bool {
    value == SYSTEM_THEME_ID || BUILT_IN_THEME_IDS.contains(&value) || value.starts_with("atrium-")
}

fn contains_control_chars(value: &str) -> bool {
    value
        .chars()
        .any(|character| character.is_control() || character == '\u{7f}')
}

#[allow(clippy::too_many_lines)]
fn validate_theme_document(theme: &ThemeDocument, base: &str, issues: &mut Vec<ValidationIssue>) {
    if theme.schema_version != THEME_DOCUMENT_SCHEMA_VERSION {
        issues.push(ValidationIssue::body(
            format!("{base}/schemaVersion"),
            "unsupported_schema_version",
            format!("Unsupported theme schemaVersion; expected {THEME_DOCUMENT_SCHEMA_VERSION}."),
        ));
    }
    if !is_valid_theme_id(&theme.id) {
        issues.push(ValidationIssue::body(
            format!("{base}/id"),
            "invalid_format",
            "Theme id must be a 2-63 character lowercase slug (letters, digits, hyphens).",
        ));
    } else if is_reserved_theme_id(&theme.id) {
        issues.push(ValidationIssue::body(
            format!("{base}/id"),
            "reserved_id",
            "Custom theme id collides with a built-in or reserved theme id.",
        ));
    }
    let name_chars = theme.name.chars().count();
    if theme.name.trim().is_empty() {
        issues.push(ValidationIssue::body(
            format!("{base}/name"),
            "required",
            "Theme name must not be empty.",
        ));
    } else if name_chars > MAX_THEME_NAME_CHARS {
        issues.push(ValidationIssue::body(
            format!("{base}/name"),
            "too_long",
            format!("Theme name must be at most {MAX_THEME_NAME_CHARS} characters."),
        ));
    } else if contains_control_chars(&theme.name) {
        issues.push(ValidationIssue::body(
            format!("{base}/name"),
            "invalid_format",
            "Theme name must not contain control characters.",
        ));
    } else if contains_secret(&theme.name) {
        issues.push(ValidationIssue::body(
            format!("{base}/name"),
            "secret_detected",
            "Theme name must not contain secrets or credentials.",
        ));
    }
    if let Some(description) = theme.description.as_deref() {
        if description.chars().count() > MAX_THEME_DESCRIPTION_CHARS {
            issues.push(ValidationIssue::body(
                format!("{base}/description"),
                "too_long",
                format!(
                    "Theme description must be at most {MAX_THEME_DESCRIPTION_CHARS} characters."
                ),
            ));
        } else if contains_control_chars(description) {
            issues.push(ValidationIssue::body(
                format!("{base}/description"),
                "invalid_format",
                "Theme description must not contain control characters.",
            ));
        } else if contains_secret(description) {
            issues.push(ValidationIssue::body(
                format!("{base}/description"),
                "secret_detected",
                "Theme description must not contain secrets or credentials.",
            ));
        }
    }
    let mut extends_base: Option<&str> = None;
    if let Some(extends) = theme.extends.as_deref() {
        if !is_valid_theme_id(extends) {
            issues.push(ValidationIssue::body(
                format!("{base}/extends"),
                "invalid_format",
                "extends must be a theme id slug.",
            ));
        } else if extends == theme.id {
            issues.push(ValidationIssue::body(
                format!("{base}/extends"),
                "invalid_extends",
                "A theme cannot extend itself.",
            ));
        } else if !BUILT_IN_THEME_IDS.contains(&extends) {
            issues.push(ValidationIssue::body(
                format!("{base}/extends"),
                "unknown_base_theme",
                "extends must name a built-in Atrium theme id.",
            ));
        } else {
            extends_base = Some(extends);
        }
    }
    if theme.appearance.is_none() && extends_base.is_none() {
        issues.push(ValidationIssue::body(
            format!("{base}/appearance"),
            "required",
            "appearance is required when extends is not set.",
        ));
    }

    let mut provided: BTreeSet<(String, String)> = BTreeSet::new();
    let tokens_present = theme.tokens.is_some();
    if let Some(tokens) = &theme.tokens {
        for (group, raw_group) in tokens {
            let Some(schema) = lookup_group(group) else {
                issues.push(ValidationIssue::body(
                    format!("{base}/tokens/{group}"),
                    "unknown_token_group",
                    format!("Unknown token group \"{group}\"."),
                ));
                continue;
            };
            let Some(group_object) = raw_group.as_object() else {
                issues.push(ValidationIssue::body(
                    format!("{base}/tokens/{group}"),
                    "invalid_type",
                    format!("Token group \"{group}\" must be an object."),
                ));
                continue;
            };
            for (key, value) in group_object {
                let Some((_, kind)) = schema.iter().find(|(name, _)| *name == key) else {
                    let belongs = group_of_key(key);
                    let message = match belongs {
                        Some(expected) => {
                            format!(
                                "Token \"{key}\" belongs to group \"{expected}\", not \"{group}\"."
                            )
                        }
                        None => format!("Unknown token \"{key}\" in group \"{group}\"."),
                    };
                    issues.push(ValidationIssue::body(
                        format!("{base}/tokens/{group}/{key}"),
                        "unknown_token",
                        message,
                    ));
                    continue;
                };
                provided.insert((group.clone(), key.clone()));
                if let Err((code, message)) = validate_token_value(*kind, value) {
                    issues.push(ValidationIssue::body(
                        format!("{base}/tokens/{group}/{key}"),
                        code,
                        message,
                    ));
                }
            }
        }
    } else if extends_base.is_none() {
        issues.push(ValidationIssue::body(
            format!("{base}/tokens"),
            "required",
            "tokens are required when extends is not set.",
        ));
    }

    if extends_base.is_none() && tokens_present {
        for (group, schema) in TOKEN_SCHEMA {
            for (key, _) in *schema {
                if !provided.contains(&((*group).to_owned(), (*key).to_owned())) {
                    issues.push(ValidationIssue::body(
                        format!("{base}/tokens/{group}/{key}"),
                        "missing_token",
                        format!("Missing required token \"{group}.{key}\"."),
                    ));
                }
            }
        }
    }

    if let Ok(bytes) = serde_json::to_vec(theme)
        && bytes.len() > MAX_THEME_DOCUMENT_BYTES
    {
        issues.push(ValidationIssue::body(
            base,
            "too_large",
            format!("Custom theme must be at most {MAX_THEME_DOCUMENT_BYTES} bytes."),
        ));
    }
}

/// Token value kinds mirroring `packages/tokens` `TOKEN_SCHEMA`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Color,
    Length,
    FontFamily,
    Shadow,
    Duration,
    Easing,
    Integer,
}

#[allow(non_upper_case_globals)]
const Color: TokenKind = TokenKind::Color;
#[allow(non_upper_case_globals)]
const Length: TokenKind = TokenKind::Length;
#[allow(non_upper_case_globals)]
const FontFamily: TokenKind = TokenKind::FontFamily;
#[allow(non_upper_case_globals)]
const Shadow: TokenKind = TokenKind::Shadow;
#[allow(non_upper_case_globals)]
const Duration: TokenKind = TokenKind::Duration;
#[allow(non_upper_case_globals)]
const Easing: TokenKind = TokenKind::Easing;
#[allow(non_upper_case_globals)]
const Integer: TokenKind = TokenKind::Integer;

const TOKEN_SCHEMA: &[(&str, &[(&str, TokenKind)])] = &[
    (
        "surfaces",
        &[
            ("bg-window", Color),
            ("bg-panel", Color),
            ("bg-panel-raised", Color),
            ("bg-input", Color),
            ("bg-toolbar", Color),
            ("bg-canvas", Color),
            ("bg-overlay", Color),
            ("bg-hover", Color),
            ("bg-active", Color),
            ("bg-selected", Color),
            ("bg-scrim", Color),
        ],
    ),
    (
        "borders",
        &[
            ("border-subtle", Color),
            ("border-default", Color),
            ("border-strong", Color),
            ("focus-ring", Color),
        ],
    ),
    (
        "text",
        &[
            ("text-primary", Color),
            ("text-secondary", Color),
            ("text-muted", Color),
            ("text-disabled", Color),
            ("text-inverse", Color),
            ("text-link", Color),
        ],
    ),
    (
        "brand",
        &[
            ("brand", Color),
            ("brand-hover", Color),
            ("brand-active", Color),
            ("on-brand", Color),
        ],
    ),
    (
        "status",
        &[
            ("success", Color),
            ("success-bg", Color),
            ("success-border", Color),
            ("warning", Color),
            ("warning-bg", Color),
            ("warning-border", Color),
            ("danger", Color),
            ("danger-bg", Color),
            ("danger-border", Color),
            ("info", Color),
            ("info-bg", Color),
            ("info-border", Color),
        ],
    ),
    (
        "diff",
        &[
            ("diff-add", Color),
            ("diff-add-bg", Color),
            ("diff-remove", Color),
            ("diff-remove-bg", Color),
        ],
    ),
    (
        "log",
        &[
            ("log-debug", Color),
            ("log-info", Color),
            ("log-warn", Color),
            ("log-error", Color),
        ],
    ),
    (
        "syntax",
        &[
            ("syntax-keyword", Color),
            ("syntax-string", Color),
            ("syntax-number", Color),
            ("syntax-comment", Color),
            ("syntax-function", Color),
            ("syntax-type", Color),
            ("syntax-variable", Color),
            ("syntax-operator", Color),
            ("syntax-punctuation", Color),
            ("syntax-property", Color),
            ("syntax-tag", Color),
            ("syntax-attribute", Color),
            ("syntax-constant", Color),
        ],
    ),
    (
        "nodes",
        &[
            ("node-bg", Color),
            ("node-border", Color),
            ("node-text", Color),
            ("node-selected", Color),
            ("node-running", Color),
            ("node-success", Color),
            ("node-warning", Color),
            ("node-danger", Color),
        ],
    ),
    (
        "annotations",
        &[
            ("annotation-yellow", Color),
            ("annotation-orange", Color),
            ("annotation-red", Color),
            ("annotation-pink", Color),
            ("annotation-purple", Color),
            ("annotation-blue", Color),
            ("annotation-teal", Color),
            ("annotation-green", Color),
        ],
    ),
    (
        "radius",
        &[
            ("radius-sm", Length),
            ("radius-md", Length),
            ("radius-lg", Length),
            ("radius-full", Length),
        ],
    ),
    (
        "shadow",
        &[("shadow-panel", Shadow), ("shadow-modal", Shadow)],
    ),
    (
        "typography",
        &[
            ("font-sans", FontFamily),
            ("font-mono", FontFamily),
            ("text-xs", Length),
            ("text-sm", Length),
            ("text-base", Length),
            ("text-lg", Length),
        ],
    ),
    (
        "spacing",
        &[
            ("space-0", Length),
            ("space-1", Length),
            ("space-2", Length),
            ("space-3", Length),
            ("space-4", Length),
            ("space-5", Length),
            ("space-6", Length),
            ("space-8", Length),
            ("space-10", Length),
            ("space-12", Length),
        ],
    ),
    (
        "layers",
        &[
            ("z-base", Integer),
            ("z-dropdown", Integer),
            ("z-sticky", Integer),
            ("z-overlay", Integer),
            ("z-modal", Integer),
            ("z-toast", Integer),
            ("z-tooltip", Integer),
        ],
    ),
    (
        "motion",
        &[
            ("motion-fast", Duration),
            ("motion-normal", Duration),
            ("motion-slow", Duration),
            ("motion-ease", Easing),
            ("motion-ease-emphasized", Easing),
        ],
    ),
];

fn lookup_group(group: &str) -> Option<&'static [(&'static str, TokenKind)]> {
    TOKEN_SCHEMA
        .iter()
        .find(|(name, _)| *name == group)
        .map(|(_, schema)| *schema)
}

fn group_of_key(key: &str) -> Option<&'static str> {
    TOKEN_SCHEMA.iter().find_map(|(group, schema)| {
        schema
            .iter()
            .any(|(name, _)| *name == key)
            .then_some(*group)
    })
}

const FORBIDDEN_CSS_FRAGMENTS: [&str; 5] = ["url(", "expression(", "@import", "/*", "*/"];

fn contains_forbidden_fragment(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    FORBIDDEN_CSS_FRAGMENTS
        .iter()
        .any(|fragment| lower.contains(fragment))
        || value.contains('\\')
}

fn validate_token_value(
    kind: TokenKind,
    value: &serde_json::Value,
) -> Result<(), (&'static str, String)> {
    let invalid = |code, message: &str| Err((code, message.to_owned()));
    match kind {
        TokenKind::Color => {
            let Some(text) = value.as_str() else {
                return invalid("invalid_color", "Color must be a string.");
            };
            if contains_secret(text) || !is_valid_color(text) {
                return invalid(
                    "invalid_color",
                    "Invalid color; expected #rgb, #rgba, #rrggbb, #rrggbbaa, rgb()/rgba() or hsl()/hsla().",
                );
            }
            Ok(())
        }
        TokenKind::Length => {
            let Some(text) = value.as_str() else {
                return invalid("invalid_length", "Length must be a string.");
            };
            if contains_secret(text) || !is_valid_length(text) {
                return invalid(
                    "invalid_length",
                    "Invalid length; expected 0 or a non-negative number with px, rem, em or % units.",
                );
            }
            Ok(())
        }
        TokenKind::FontFamily => {
            let Some(text) = value.as_str() else {
                return invalid("invalid_font_family", "Font family must be a string.");
            };
            if contains_secret(text) || !is_valid_font_family(text) {
                return invalid(
                    "invalid_font_family",
                    "Invalid font family; expected a CSS font stack without CSS control syntax.",
                );
            }
            Ok(())
        }
        TokenKind::Shadow => {
            let Some(text) = value.as_str() else {
                return invalid("invalid_shadow", "Shadow must be a string.");
            };
            if contains_secret(text) || !is_valid_shadow(text) {
                return invalid(
                    "invalid_shadow",
                    "Invalid shadow; expected \"none\" or a safe CSS box-shadow value.",
                );
            }
            Ok(())
        }
        TokenKind::Duration => {
            let Some(text) = value.as_str() else {
                return invalid("invalid_duration", "Duration must be a string.");
            };
            if contains_secret(text) || !is_valid_duration(text) {
                return invalid(
                    "invalid_duration",
                    "Invalid duration; expected 0 or a number with ms or s units.",
                );
            }
            Ok(())
        }
        TokenKind::Easing => {
            let Some(text) = value.as_str() else {
                return invalid("invalid_easing", "Easing must be a string.");
            };
            if contains_secret(text) || !is_valid_easing(text) {
                return invalid(
                    "invalid_easing",
                    "Invalid easing; expected a CSS easing keyword or cubic-bezier(x1, y1, x2, y2) with x1/x2 in 0..1.",
                );
            }
            Ok(())
        }
        TokenKind::Integer => {
            let int = value
                .as_i64()
                .or_else(|| value.as_u64().and_then(|raw| i64::try_from(raw).ok()));
            match int {
                Some(number) if (-100_000..=100_000).contains(&number) => Ok(()),
                _ => invalid(
                    "invalid_integer",
                    "Invalid integer; expected a whole number between -100000 and 100000.",
                ),
            }
        }
    }
}

fn parse_unsigned_decimal(text: &str) -> Option<f64> {
    if text.is_empty() || !text.is_ascii() {
        return None;
    }
    let mut split = text.split('.');
    let integer = split.next()?;
    let fraction = split.next();
    if split.next().is_some() {
        return None;
    }
    let integer_ok = integer.bytes().all(|byte| byte.is_ascii_digit());
    match fraction {
        None => {
            if integer.is_empty() {
                return None;
            }
        }
        Some(fraction) => {
            if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            if !integer_ok {
                return None;
            }
        }
    }
    let normalized = if text.starts_with('.') {
        format!("0{text}")
    } else {
        text.to_owned()
    };
    let value = normalized.parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

fn parse_signed_decimal(text: &str) -> Option<f64> {
    if let Some(rest) = text.strip_prefix('-') {
        parse_unsigned_decimal(rest).map(|value| -value)
    } else {
        parse_unsigned_decimal(text)
    }
}

fn parse_rgb_channel(part: &str) -> Option<f64> {
    if let Some(percent) = part.strip_suffix('%') {
        let value = parse_unsigned_decimal(percent)?;
        return (0.0..=100.0).contains(&value).then_some(value);
    }
    let value = parse_unsigned_decimal(part)?;
    (0.0..=255.0).contains(&value).then_some(value)
}

fn parse_alpha(part: &str) -> Option<f64> {
    if let Some(percent) = part.strip_suffix('%') {
        let value = parse_unsigned_decimal(percent)?;
        return (0.0..=100.0).contains(&value).then_some(value);
    }
    let value = parse_unsigned_decimal(part)?;
    (0.0..=1.0).contains(&value).then_some(value)
}

fn parse_percentage(part: &str) -> Option<f64> {
    let percent = part.strip_suffix('%')?;
    let value = parse_unsigned_decimal(percent)?;
    (0.0..=100.0).contains(&value).then_some(value)
}

fn parse_hue(part: &str) -> Option<f64> {
    let without_deg =
        if part.is_ascii() && part.len() >= 3 && part[part.len() - 3..].eq_ignore_ascii_case("deg")
        {
            &part[..part.len() - 3]
        } else {
            part
        };
    parse_signed_decimal(without_deg)
}

fn is_valid_color(value: &str) -> bool {
    let text = value.trim();
    if text.is_empty() {
        return false;
    }
    if let Some(hex) = text.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8)
            && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    let lower = text.to_ascii_lowercase();
    let function = if lower.starts_with("rgba(") {
        Some((true, 5))
    } else if lower.starts_with("rgb(") {
        Some((true, 4))
    } else if lower.starts_with("hsla(") {
        Some((false, 5))
    } else if lower.starts_with("hsl(") {
        Some((false, 4))
    } else {
        None
    };
    let Some((rgb, prefix_len)) = function else {
        return false;
    };
    if !text.ends_with(')') {
        return false;
    }
    let Some(inner) = text.get(prefix_len..text.len().saturating_sub(1)) else {
        return false;
    };
    if inner.contains('(') || inner.contains(')') {
        return false;
    }
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() != 3 && parts.len() != 4 {
        return false;
    }
    let alpha_ok = parts.len() == 3 || parts.get(3).is_some_and(|part| parse_alpha(part).is_some());
    if !alpha_ok {
        return false;
    }
    if rgb {
        parts.get(0..3).is_some_and(|channels| {
            channels
                .iter()
                .all(|part| parse_rgb_channel(part).is_some())
        })
    } else {
        parse_hue(parts[0]).is_some()
            && parts[1..3]
                .iter()
                .all(|part| parse_percentage(part).is_some())
    }
}

fn is_valid_length(value: &str) -> bool {
    if value == "0" {
        return true;
    }
    ["rem", "px", "em", "%"].iter().any(|unit| {
        value
            .strip_suffix(unit)
            .is_some_and(|number| parse_unsigned_decimal(number).is_some())
    })
}

fn is_valid_duration(value: &str) -> bool {
    if value == "0" {
        return true;
    }
    ["ms", "s"].iter().any(|unit| {
        value
            .strip_suffix(unit)
            .is_some_and(|number| parse_unsigned_decimal(number).is_some())
    })
}

fn is_valid_font_family(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || value.len() > 300 || contains_forbidden_fragment(value) {
        return false;
    }
    value.chars().all(|character| {
        character.is_ascii_alphanumeric()
            || character == '_'
            || character.is_whitespace()
            || matches!(character, '"' | '\'' | ',' | '.' | '-')
    })
}

fn is_valid_shadow(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 300 || contains_forbidden_fragment(trimmed) {
        return false;
    }
    if trimmed == "none" {
        return true;
    }
    trimmed.chars().all(|character| {
        character.is_ascii_alphanumeric()
            || character == '_'
            || character.is_whitespace()
            || matches!(character, '#' | '(' | ')' | ',' | '.' | '%' | '+' | '-')
    })
}

fn is_valid_easing(value: &str) -> bool {
    let trimmed = value.trim();
    if matches!(
        trimmed,
        "linear" | "ease" | "ease-in" | "ease-out" | "ease-in-out"
    ) {
        return true;
    }
    let Some(inner) = trimmed
        .strip_prefix("cubic-bezier(")
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return false;
    };
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        return false;
    }
    let Some(x1) = parse_signed_decimal(parts[0]) else {
        return false;
    };
    let Some(y1) = parse_signed_decimal(parts[1]) else {
        return false;
    };
    let Some(x2) = parse_signed_decimal(parts[2]) else {
        return false;
    };
    let Some(y2) = parse_signed_decimal(parts[3]) else {
        return false;
    };
    (0.0..=1.0).contains(&x1) && (0.0..=1.0).contains(&x2) && y1.is_finite() && y2.is_finite()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn valid_extending_theme() -> ThemeDocument {
        serde_json::from_value(json!({
            "schemaVersion": 1,
            "id": "ocean-breeze",
            "name": "Ocean Breeze",
            "description": "Custom theme extending Atrium Dark.",
            "extends": "atrium-dark",
            "tokens": {
                "surfaces": { "bg-window": "#071a24", "bg-panel": "#0b2430" },
                "brand": { "brand": "#22d3ee" }
            }
        }))
        .expect("valid theme document")
    }

    #[test]
    fn valid_extending_theme_and_preferences_validate() {
        let request = UpdatePreferencesRequest {
            theme_id: "ocean-breeze".to_owned(),
            accent_override: Some("#14B8A6".to_owned()),
            density: PreferencesDensity::Comfortable,
            locale: PreferencesLocale::Cs,
            layout: LayoutHints {
                inspector_width: Some(320),
                inspector_percent: Some(70),
                window_width: Some(1440),
                window_height: Some(900),
                ..LayoutHints::default()
            },
            custom_themes: vec![valid_extending_theme()],
            ..UpdatePreferencesRequest::default()
        };
        assert_eq!(request.validate(), Ok(()));
    }

    #[test]
    fn strict_unknown_fields_and_unknown_tokens_are_rejected() {
        assert!(
            serde_json::from_value::<UpdatePreferencesRequest>(json!({
                "theme_id": "atrium-dark",
                "unknown": true
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<ThemeDocument>(json!({
                "schemaVersion": 1,
                "id": "x-theme",
                "name": "X",
                "appearance": "dark",
                "script": "alert(1)"
            }))
            .is_err()
        );
        let mut theme = valid_extending_theme();
        theme.tokens = Some(BTreeMap::from([
            (
                "surfaces".to_owned(),
                json!({ "bg-window-typo": "#000000" }),
            ),
            ("borders".to_owned(), json!({ "bg-window": "#000000" })),
        ]));
        let document = PreferencesDocument {
            theme_id: "ocean-breeze".to_owned(),
            custom_themes: vec![theme],
            ..PreferencesDocument::default()
        };
        let issues = document.validate().expect_err("unknown tokens");
        assert!(issues.iter().any(|issue| {
            issue.path == "/custom_themes/0/tokens/surfaces/bg-window-typo"
                && issue.code == "unknown_token"
        }));
        assert!(issues.iter().any(|issue| {
            issue.path == "/custom_themes/0/tokens/borders/bg-window"
                && issue.code == "unknown_token"
        }));
    }

    #[test]
    fn token_value_parsers_match_packages_tokens_rules() {
        for color in [
            "#fff",
            "#ffff",
            "#14B8A6",
            "#14b8a6cc",
            "rgb(0, 0, 0)",
            "rgba(255, 255, 255, 0.5)",
            "hsl(170, 50%, 40%)",
            "hsla(-30deg, 100%, 50%, 50%)",
        ] {
            assert!(is_valid_color(color), "expected valid color {color}");
        }
        for color in [
            "#ggg",
            "#12",
            "rgb()",
            "rgb(1,2)",
            "rgb(300,0,0)",
            "url(x)",
            "expression(alert(1))",
            "var(--x)",
            "hsl(10, 10, 10)",
        ] {
            assert!(!is_valid_color(color), "expected invalid color {color}");
        }
        assert!(is_valid_length("0"));
        assert!(is_valid_length("4px"));
        assert!(is_valid_length(".5rem"));
        assert!(!is_valid_length("12pt"));
        assert!(is_valid_duration("120ms"));
        assert!(!is_valid_duration("1m"));
        assert!(is_valid_easing("cubic-bezier(0.2, 0, 0, 1)"));
        assert!(!is_valid_easing("cubic-bezier(1.2, 0, 0, 1)"));
        assert!(!is_valid_font_family("Inter; url(http://x)"));
        assert!(!is_valid_shadow("0 0 1px url(x)"));
    }

    #[test]
    fn rejects_scripts_secrets_and_caps() {
        let mut scriptish = valid_extending_theme();
        scriptish.tokens = Some(BTreeMap::from([(
            "surfaces".to_owned(),
            json!({ "bg-window": "<script>alert(1)</script>" }),
        )]));
        assert!(scriptish.validate().is_err());
        let raw_script = serde_json::from_value::<ThemeDocument>(json!({
            "schemaVersion": 1,
            "id": "evil-theme",
            "name": "Evil",
            "appearance": "dark",
            "tokens": { "surfaces": { "bg-window": "#000000" } },
            "script": "alert(1)"
        }));
        assert!(raw_script.is_err());
        let mut theme = valid_extending_theme();
        theme.name = "atr_pat_TEST_secret_value".to_owned();
        let document = PreferencesDocument {
            theme_id: "ocean-breeze".to_owned(),
            custom_themes: vec![theme],
            ..PreferencesDocument::default()
        };
        let issues = document.validate().expect_err("secret in name");
        assert!(
            issues
                .iter()
                .any(|issue| issue.code == "secret_detected" && issue.path.ends_with("/name"))
        );

        let mut injected = valid_extending_theme();
        injected.tokens = Some(BTreeMap::from([(
            "surfaces".to_owned(),
            json!({ "bg-window": "url(javascript:alert(1))" }),
        )]));
        let document = PreferencesDocument {
            theme_id: "ocean-breeze".to_owned(),
            custom_themes: vec![injected],
            ..PreferencesDocument::default()
        };
        let issues = document.validate().expect_err("css injection");
        assert!(issues.iter().any(|issue| issue.code == "invalid_color"));

        let too_many = PreferencesDocument {
            theme_id: DEFAULT_THEME_ID.to_owned(),
            custom_themes: (0..=MAX_CUSTOM_THEMES)
                .map(|index| ThemeDocument {
                    id: format!("custom-{index}"),
                    name: format!("Custom {index}"),
                    ..valid_extending_theme()
                })
                .collect(),
            ..PreferencesDocument::default()
        };
        let issues = too_many.validate().expect_err("too many themes");
        assert!(
            issues
                .iter()
                .any(|issue| issue.path == "/custom_themes" && issue.code == "too_many")
        );

        let mut reserved = valid_extending_theme();
        reserved.id = "atrium-dark".to_owned();
        let document = PreferencesDocument {
            theme_id: "atrium-dark".to_owned(),
            custom_themes: vec![reserved],
            ..PreferencesDocument::default()
        };
        assert!(
            document
                .validate()
                .expect_err("reserved")
                .iter()
                .any(|issue| issue.code == "reserved_id")
        );
    }

    #[test]
    fn missing_tokens_and_layout_bounds_are_reported() {
        let mut theme = valid_extending_theme();
        theme.extends = None;
        theme.appearance = Some(ThemeAppearance::Dark);
        let document = PreferencesDocument {
            theme_id: "ocean-breeze".to_owned(),
            custom_themes: vec![theme],
            ..PreferencesDocument::default()
        };
        let issues = document.validate().expect_err("incomplete theme");
        assert!(issues.iter().any(|issue| {
            issue.path == "/custom_themes/0/tokens/surfaces/bg-panel-raised"
                && issue.code == "missing_token"
        }));
        let layout = PreferencesDocument {
            layout: LayoutHints {
                inspector_width: Some(20),
                window_height: Some(10),
                ..LayoutHints::default()
            },
            ..PreferencesDocument::default()
        };
        let issues = layout.validate().expect_err("layout bounds");
        assert!(
            issues
                .iter()
                .any(|issue| issue.path == "/layout/inspector_width")
        );
        assert!(
            issues
                .iter()
                .any(|issue| issue.path == "/layout/window_height")
        );
    }
}
