//! Desktop build/version metadata aligned with the Ops (P7) version model.
//!
//! Mirrors `atrium-server::observability::version`:
//! - the version is the compile-time Cargo package version;
//! - the build commit comes only from compile-time `ATRIUM_BUILD_COMMIT`; when absent or blank
//!   it is reported honestly as unknown (`None` / `"unknown"`), never fabricated;
//! - the build channel comes from compile-time `ATRIUM_BUILD_CHANNEL` (`dev` / `stable`),
//!   defaulting to `dev` for debug builds and `stable` for release builds.
//!
//! The view is read-only and never reads files, the network or runtime environment: the WebView
//! cannot spoof build identity through IPC input.

use serde::{Deserialize, Serialize};

/// Stable service binary name aligned with Ops `OpsRuntimeView.service`.
pub const SERVICE_NAME: &str = "atrium-desktop";
/// Desktop crate version compiled into this binary.
pub const DESKTOP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Compile-time injected build commit env name (shared with the server build).
pub const BUILD_COMMIT_ENV: &str = "ATRIUM_BUILD_COMMIT";
/// Compile-time injected build channel env name.
pub const BUILD_CHANNEL_ENV: &str = "ATRIUM_BUILD_CHANNEL";
/// Honest label used by UI when no build commit was injected.
pub const UNKNOWN_COMMIT_LABEL: &str = "unknown";
/// Maximum accepted build commit length (same bound as the server version model).
pub const MAX_BUILD_COMMIT_LEN: usize = 128;

/// Update/release channel compiled into this build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildChannel {
    /// Development channel (separate manifest endpoint/artifacts).
    Dev,
    /// Stable release channel (owner-approved releases only).
    Stable,
}

impl BuildChannel {
    /// Stable lowercase wire/channel label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Stable => "stable",
        }
    }

    /// Parses `dev` or `stable` (trimmed, case-insensitive).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "dev" => Some(Self::Dev),
            "stable" => Some(Self::Stable),
            _ => None,
        }
    }
}

/// Formats an optional compile-time/runtime build commit honestly.
///
/// Empty/whitespace values become `None`; surrounding whitespace is trimmed and the value is
/// bounded to 128 characters. No placeholder such as `unknown` is fabricated.
#[must_use]
pub fn format_build_commit(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    if value.is_empty() {
        return None;
    }
    Some(value.chars().take(MAX_BUILD_COMMIT_LEN).collect())
}

/// Returns the compile-time injected desktop build commit, when present.
#[must_use]
pub fn build_commit() -> Option<String> {
    format_build_commit(option_env!("ATRIUM_BUILD_COMMIT"))
}

/// Returns the honest display label for a build commit (`"unknown"` when absent).
#[must_use]
pub fn build_commit_label(commit: Option<&str>) -> String {
    format_build_commit(commit).unwrap_or_else(|| UNKNOWN_COMMIT_LABEL.to_owned())
}

/// Resolves a build channel from an optional raw env value and debug/release default.
#[must_use]
pub fn build_channel_from(raw: Option<&str>, debug_assertions: bool) -> BuildChannel {
    raw.and_then(BuildChannel::parse)
        .unwrap_or(if debug_assertions {
            BuildChannel::Dev
        } else {
            BuildChannel::Stable
        })
}

/// Returns the compile-time build channel for this binary.
#[must_use]
pub fn build_channel() -> BuildChannel {
    build_channel_from(option_env!("ATRIUM_BUILD_CHANNEL"), cfg!(debug_assertions))
}

/// Read-only desktop build/version view exposed to the WebView and About/status surfaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopVersionView {
    /// Service binary name (`atrium-desktop`), aligned with Ops `OpsRuntimeView.service`.
    pub service: String,
    /// Desktop crate version.
    pub version: String,
    /// Build commit injected at compile time when available; omitted honestly when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_commit: Option<String>,
    /// Display label for the build commit (`"unknown"` when no commit was injected).
    pub build_commit_label: String,
    /// Compiled build channel (`dev` / `stable`).
    pub channel: BuildChannel,
}

impl DesktopVersionView {
    /// Builds the view from compile-time build metadata.
    #[must_use]
    pub fn current() -> Self {
        let commit = build_commit();
        let label = build_commit_label(commit.as_deref());
        Self {
            service: SERVICE_NAME.to_owned(),
            version: DESKTOP_VERSION.to_owned(),
            build_commit: commit,
            build_commit_label: label,
            channel: build_channel(),
        }
    }
}

/// Pure builder for tests/callers that supply explicit build metadata.
#[must_use]
pub fn version_view_from(
    version: &str,
    commit: Option<&str>,
    channel: BuildChannel,
) -> DesktopVersionView {
    let commit = format_build_commit(commit);
    let label = build_commit_label(commit.as_deref());
    DesktopVersionView {
        service: SERVICE_NAME.to_owned(),
        version: version.to_owned(),
        build_commit: commit,
        build_commit_label: label,
        channel,
    }
}

/// Returns the compile-time desktop version view.
#[must_use]
pub fn version_view() -> DesktopVersionView {
    DesktopVersionView::current()
}

/// Tauri command: read-only desktop version/build/channel view for About and status bar.
#[tauri::command]
pub fn version_info() -> DesktopVersionView {
    version_view()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_commit_formatting_is_honest_and_bounded() {
        assert_eq!(format_build_commit(None), None);
        assert_eq!(format_build_commit(Some("")), None);
        assert_eq!(format_build_commit(Some("   \t")), None);
        assert_eq!(
            format_build_commit(Some("  abc1234  ")).as_deref(),
            Some("abc1234")
        );
        let long = "a".repeat(200);
        assert_eq!(
            format_build_commit(Some(&long)).map(|value| value.len()),
            Some(MAX_BUILD_COMMIT_LEN)
        );
        assert_eq!(build_commit_label(None), "unknown");
        assert_eq!(build_commit_label(Some("  ")), "unknown");
        assert_eq!(build_commit_label(Some("abc1234")), "abc1234");
    }

    #[test]
    fn build_channel_parsing_and_defaults_are_strict() {
        assert_eq!(BuildChannel::parse("dev"), Some(BuildChannel::Dev));
        assert_eq!(BuildChannel::parse(" STABLE "), Some(BuildChannel::Stable));
        assert_eq!(BuildChannel::parse("beta"), None);
        assert_eq!(build_channel_from(None, true), BuildChannel::Dev);
        assert_eq!(build_channel_from(None, false), BuildChannel::Stable);
        assert_eq!(
            build_channel_from(Some("stable"), true),
            BuildChannel::Stable
        );
        // Unknown values fall back to the debug/release default instead of inventing a channel.
        assert_eq!(
            build_channel_from(Some("nightly"), false),
            BuildChannel::Stable
        );
        assert_eq!(build_channel_from(Some("nightly"), true), BuildChannel::Dev);
        assert_eq!(BuildChannel::Dev.as_str(), "dev");
        assert_eq!(BuildChannel::Stable.as_str(), "stable");
    }

    #[test]
    fn version_view_aligns_with_ops_version_model_and_omits_unknown_commit() {
        let view = version_view();
        assert_eq!(view.service, "atrium-desktop");
        assert_eq!(view.version, DESKTOP_VERSION);
        assert_eq!(view.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(
            view.build_commit,
            format_build_commit(option_env!("ATRIUM_BUILD_COMMIT"))
        );
        if view.build_commit.is_none() {
            assert_eq!(view.build_commit_label, "unknown");
            let json = serde_json::to_value(&view).expect("serialize version view");
            assert!(
                json.get("build_commit").is_none(),
                "unknown build commit must be omitted honestly, not fabricated"
            );
            assert_eq!(json["build_commit_label"], "unknown");
        } else {
            assert_eq!(
                view.build_commit_label,
                view.build_commit.clone().expect("commit present")
            );
        }
        let explicit = version_view_from("0.9.0", None, BuildChannel::Dev);
        assert_eq!(explicit.service, SERVICE_NAME);
        assert_eq!(explicit.build_commit, None);
        assert_eq!(explicit.build_commit_label, UNKNOWN_COMMIT_LABEL);
        assert_eq!(explicit.channel, BuildChannel::Dev);
    }
}
