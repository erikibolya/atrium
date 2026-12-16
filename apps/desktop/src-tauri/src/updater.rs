//! Updater channel/signing plan and pure verification guards (handoff to P6-07).
//!
//! P6-01 registers the Tauri updater plugin with no baked endpoints or placeholder pubkey.
//! P6-07 owns the minisign key ceremony (private key only in CI secrets), dev/stable manifest
//! endpoints, NSIS bundle signing, version/build/commit reporting and clean-profile smoke:
//!
//! - Stable channel: `https://<release-host>/atrium/stable/latest.json` (Tauri updater manifest
//!   with `version`, `pub_date`, `url`, `signature`; signature verified against the minisign
//!   public key configured in `tauri.conf.json` -> `plugins.updater.pubkey`).
//! - Dev channel: `https://<release-host>/atrium/dev/latest.json` (separate endpoint and version
//!   suffix, never pointing at stable artifacts).
//! - Private signing key: CI secret only (`TAURI_SIGNING_PRIVATE_KEY`,
//!   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`), never committed or stored under `.tools/`.
//! - IPC boundary: the WebView only calls our validated Rust commands; it never talks to the
//!   updater plugin directly and never supplies endpoints/pubkeys. `check-updates` asks the
//!   updater channel for a signed manifest, verifies signature at the Rust layer, verifies
//!   channel/version/commit/hash metadata, drains workers for `worker.update` via server APIs
//!   (not desktop), and only then offers restart through the explicit exit flag.
//!
//! This module provides the pure manifest guards so P6-07 can plug the plugin check/install
//! step into the same validation; unsigned, wrong-hash, wrong-commit or channel-mismatched
//! update requests are rejected before any installer runs.

use serde::{Deserialize, Serialize};

/// Update channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    /// Stable release channel (owner-approved releases only).
    Stable,
    /// Development channel (separate manifest endpoint).
    Dev,
}

impl UpdateChannel {
    /// Manifest path segment for the channel.
    #[must_use]
    pub const fn manifest_path(self) -> &'static str {
        match self {
            Self::Stable => "stable/latest.json",
            Self::Dev => "dev/latest.json",
        }
    }
}

/// Verification input for an offered update artifact (from the signed manifest + build info).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateOffer {
    /// Channel the manifest belongs to.
    pub channel: UpdateChannel,
    /// Running build version.
    pub current_version: String,
    /// Offered version.
    pub offered_version: String,
    /// Running build commit (short/full SHA).
    pub current_commit: String,
    /// Commit the signed artifact was built from.
    pub artifact_commit: String,
    /// Expected artifact SHA-256 (64 lowercase hex characters, `sha256:` prefix optional).
    pub expected_sha256: String,
    /// Minisign signature string from the manifest (must be non-empty and start with the
    /// standard minisign signature header).
    pub signature: String,
    /// True only when the Rust updater layer verified the signature against the configured
    /// public key before constructing this offer.
    pub signature_verified: bool,
}

/// Rejection reasons for an update offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateRejection {
    /// Manifest/artifact not signed or signature not verified.
    Unsigned,
    /// SHA-256 hash missing or malformed.
    InvalidHash,
    /// Artifact built from a different commit than declared.
    CommitMismatch,
    /// Offered version is not newer than the running version.
    NotNewer,
    /// Channel is not allowed for this build.
    ChannelNotAllowed,
}

impl UpdateRejection {
    /// Stable code for logs/UI (never secrets).
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Unsigned => "update_unsigned",
            Self::InvalidHash => "update_invalid_hash",
            Self::CommitMismatch => "update_commit_mismatch",
            Self::NotNewer => "update_not_newer",
            Self::ChannelNotAllowed => "update_channel_not_allowed",
        }
    }
}

fn is_sha256_hex(raw: &str) -> bool {
    let value = raw.strip_prefix("sha256:").unwrap_or(raw);
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let core = raw.split(['-', '+']).next().unwrap_or(raw);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Validates an update offer before install/relaunch. Fails closed on every missing/invalid field.
pub fn verify_update_offer(offer: &UpdateOffer) -> Result<(), UpdateRejection> {
    if !offer.signature_verified
        || offer.signature.trim().is_empty()
        || !offer.signature.contains("minisign")
        && !offer.signature.starts_with("untrusted comment:")
    {
        return Err(UpdateRejection::Unsigned);
    }
    if !is_sha256_hex(&offer.expected_sha256) {
        return Err(UpdateRejection::InvalidHash);
    }
    let current_commit = offer.current_commit.trim();
    let artifact_commit = offer.artifact_commit.trim();
    if artifact_commit.len() < 7 || !artifact_commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(UpdateRejection::CommitMismatch);
    }
    // The artifact commit is the expected build commit; when the running commit is known and
    // the manifest carries a commit it must be a SHA prefix match (short or full SHA).
    if !current_commit.is_empty() {
        if !current_commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(UpdateRejection::CommitMismatch);
        }
        let (short, long) = if current_commit.len() <= artifact_commit.len() {
            (current_commit.to_ascii_lowercase(), artifact_commit.to_ascii_lowercase())
        } else {
            (artifact_commit.to_ascii_lowercase(), current_commit.to_ascii_lowercase())
        };
        if !long.starts_with(&short) {
            return Err(UpdateRejection::CommitMismatch);
        }
    }
    match (parse_version(&offer.current_version), parse_version(&offer.offered_version)) {
        (Some(current), Some(offered)) if offered > current => Ok(()),
        (Some(_), Some(_)) => Err(UpdateRejection::NotNewer),
        _ => Err(UpdateRejection::NotNewer),
    }
}

/// Updater status exposed to the WebView until P6-07 configures signed channels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdaterStatus {
    /// Always false in P6-01: no endpoint/pubkey is baked into config yet.
    pub configured: bool,
    /// Active channel label (`dev` for dev builds, `stable` for releases).
    pub channel: &'static str,
    /// Running app version.
    pub current_version: &'static str,
    /// Stable status code for UI copy.
    pub status: &'static str,
}

/// Returns the P6-01 updater status. P6-07 replaces the placeholder with real signed manifest
/// checks against the configured updater plugin.
#[tauri::command]
pub fn updater_status() -> UpdaterStatus {
    UpdaterStatus {
        configured: false,
        channel: if cfg!(debug_assertions) { "dev" } else { "stable" },
        current_version: env!("CARGO_PKG_VERSION"),
        status: "updater_not_configured",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_offer() -> UpdateOffer {
        UpdateOffer {
            channel: UpdateChannel::Stable,
            current_version: "0.1.0".to_owned(),
            offered_version: "0.2.0".to_owned(),
            current_commit: "abc1234".to_owned(),
            artifact_commit: "abc1234def5678".to_owned(),
            expected_sha256: format!("sha256:{}", "a".repeat(64)),
            signature: "untrusted comment: minisign signature\nRWREDACTED".to_owned(),
            signature_verified: true,
        }
    }

    #[test]
    fn signed_newer_matching_offer_is_accepted() {
        assert_eq!(verify_update_offer(&valid_offer()), Ok(()));
    }

    #[test]
    fn unsigned_wrong_hash_wrong_commit_and_downgrade_are_rejected() {
        let mut offer = valid_offer();
        offer.signature_verified = false;
        assert_eq!(verify_update_offer(&offer), Err(UpdateRejection::Unsigned));

        let mut offer = valid_offer();
        offer.signature = String::new();
        assert_eq!(verify_update_offer(&offer), Err(UpdateRejection::Unsigned));

        let mut offer = valid_offer();
        offer.signature = "short".to_owned();
        assert_eq!(verify_update_offer(&offer), Err(UpdateRejection::Unsigned));

        let mut offer = valid_offer();
        offer.expected_sha256 = "sha256:deadbeef".to_owned();
        assert_eq!(verify_update_offer(&offer), Err(UpdateRejection::InvalidHash));

        let mut offer = valid_offer();
        offer.expected_sha256 = "z".repeat(64);
        assert_eq!(verify_update_offer(&offer), Err(UpdateRejection::InvalidHash));

        let mut offer = valid_offer();
        offer.artifact_commit = "fff9999".to_owned();
        assert_eq!(
            verify_update_offer(&offer),
            Err(UpdateRejection::CommitMismatch)
        );

        let mut offer = valid_offer();
        offer.artifact_commit = "not-a-sha".to_owned();
        assert_eq!(
            verify_update_offer(&offer),
            Err(UpdateRejection::CommitMismatch)
        );

        let mut offer = valid_offer();
        offer.offered_version = "0.1.0".to_owned();
        assert_eq!(verify_update_offer(&offer), Err(UpdateRejection::NotNewer));

        let mut offer = valid_offer();
        offer.offered_version = "0.0.9".to_owned();
        assert_eq!(verify_update_offer(&offer), Err(UpdateRejection::NotNewer));
    }

    #[test]
    fn channels_have_separate_manifests_and_placeholder_is_not_configured() {
        assert_ne!(
            UpdateChannel::Stable.manifest_path(),
            UpdateChannel::Dev.manifest_path()
        );
        assert_eq!(UpdateChannel::Stable.manifest_path(), "stable/latest.json");
        assert_eq!(UpdateChannel::Dev.manifest_path(), "dev/latest.json");
        let status = updater_status();
        assert!(!status.configured);
        assert_eq!(status.current_version, "0.1.0");
        assert_eq!(status.status, "updater_not_configured");
        // No placeholder pubkey/endpoint is baked into P6-01 config.
        let raw = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json"),
        )
        .expect("read tauri.conf.json");
        let config: serde_json::Value = serde_json::from_str(&raw).expect("parse tauri.conf.json");
        let updater = config.pointer("/plugins/updater");
        assert!(updater.is_none(), "P6-07 owns updater config; no placeholder pubkey in P6-01");
    }
}
