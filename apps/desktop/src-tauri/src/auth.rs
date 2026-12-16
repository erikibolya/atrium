//! Profiles and OS-keyring credential storage for Atrium Desktop.
//!
//! Auth transport decision (P6-01): the WebView never receives tokens, session cookies or CSRF
//! secrets. All authenticated REST and SSE traffic goes through the Rust proxy (`api.rs`,
//! `events.rs`), which reads credentials from the OS keyring / Windows Credential Manager
//! (DPAPI-protected) via the `keyring` crate. The keyring target is service
//! `dev.erikibolya.atrium` (frozen app identifier) with username `profile:<id>:credential`.
//! The identifier is frozen in P6-01; changing it later would orphan keyring entries (documented
//! migration note for P8-05/P6-07). If the keyring is unavailable, login fails closed with
//! `keyring_unavailable`; credentials are never written to settings JSON, localStorage or logs.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::security::{normalize_server_url, ValidationError};

/// Keyring service name (frozen app identifier, `docs/spikes/P0-07-feasibility.md` D-08).
pub const KEYRING_SERVICE: &str = "dev.erikibolya.atrium";
/// Maximum PAT length accepted from the login form.
pub const MAX_PAT_LEN: usize = 512;
/// Maximum profile display-name length.
pub const MAX_PROFILE_NAME_LEN: usize = 80;

/// Non-secret server profile stored in settings JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// Stable profile id (`[a-z0-9][a-z0-9-]{0,63}`).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Normalized `http`/`https` server origin.
    pub server_url: String,
}

impl Profile {
    /// Creates a new profile with a generated safe id.
    pub fn new(name: &str, server_url: &str) -> Result<Self, ValidationError> {
        let id = format!("profile-{}", uuid::Uuid::new_v4().simple());
        Self::with_id(Some(&id), name, server_url)
    }

    /// Builds a profile from optional id, name and server URL.
    pub fn with_id(
        id: Option<&str>,
        name: &str,
        server_url: &str,
    ) -> Result<Self, ValidationError> {
        let trimmed_name = name.trim();
        if trimmed_name.is_empty()
            || trimmed_name.chars().count() > MAX_PROFILE_NAME_LEN
            || trimmed_name.chars().any(char::is_control)
        {
            return Err(ValidationError::new(
                "invalid_profile",
                "Profile name is invalid.",
            ));
        }
        let normalized_url = normalize_server_url(server_url)?;
        let normalized_id = match id {
            Some(raw) => {
                validate_profile_id(raw)?;
                raw.to_owned()
            }
            None => format!("profile-{}", uuid::Uuid::new_v4().simple()),
        };
        Ok(Self {
            id: normalized_id,
            name: trimmed_name.to_owned(),
            server_url: normalized_url,
        })
    }

    /// Validates an existing profile.
    pub fn validate(&self) -> Result<(), ValidationError> {
        validate_profile_id(&self.id)?;
        let trimmed_name = self.name.trim();
        if trimmed_name.is_empty()
            || trimmed_name.chars().count() > MAX_PROFILE_NAME_LEN
            || trimmed_name.chars().any(char::is_control)
        {
            return Err(ValidationError::new(
                "invalid_profile",
                "Profile name is invalid.",
            ));
        }
        let normalized = normalize_server_url(&self.server_url)?;
        if normalized != self.server_url {
            return Err(ValidationError::new(
                "invalid_profile",
                "Profile server URL is not normalized.",
            ));
        }
        Ok(())
    }
}

/// Validates a profile id: lowercase alphanumeric start, then lowercase alphanumeric or `-`.
pub fn validate_profile_id(raw: &str) -> Result<(), ValidationError> {
    if raw.is_empty() || raw.len() > 64 {
        return Err(ValidationError::new(
            "invalid_profile",
            "Profile id is invalid.",
        ));
    }
    let mut bytes = raw.bytes();
    let Some(first) = bytes.next() else {
        return Err(ValidationError::new(
            "invalid_profile",
            "Profile id is invalid.",
        ));
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit())
        || !bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(ValidationError::new(
            "invalid_profile",
            "Profile id is invalid.",
        ));
    }
    Ok(())
}

/// Validates a PAT entered in the login form without echoing it in errors.
pub fn validate_pat_input(raw: &str) -> Result<String, ValidationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_PAT_LEN {
        return Err(ValidationError::new(
            "invalid_token_format",
            "Personal access token is empty or too long.",
        ));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(ValidationError::new(
            "invalid_token_format",
            "Personal access token contains whitespace or control characters.",
        ));
    }
    if trimmed.starts_with("atr_agt_") {
        return Err(ValidationError::new(
            "invalid_token_format",
            "Agent tokens cannot be used to sign in to Atrium Desktop.",
        ));
    }
    if !trimmed.starts_with("atr_pat_") || trimmed.len() < "atr_pat_".len() + 8 {
        return Err(ValidationError::new(
            "invalid_token_format",
            "Personal access token must start with atr_pat_.",
        ));
    }
    Ok(trimmed.to_owned())
}

/// Keyring username for a profile credential.
#[must_use]
pub fn credential_username(profile_id: &str) -> String {
    format!("profile:{profile_id}:credential")
}

/// Credential material stored in the OS keyring. Never serialized to settings or WebView.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StoredCredential {
    /// Scoped personal access token sent as `Authorization: Bearer`.
    Pat {
        /// Raw PAT (never logged/returned to WebView).
        token: String,
    },
    /// Cookie session captured from login (`atrium_session` + `atrium_csrf`).
    Session {
        /// `atrium_session` cookie value.
        session_cookie: String,
        /// `atrium_csrf` cookie value and `X-CSRF-Token` header value.
        csrf_token: String,
    },
}

impl fmt::Debug for StoredCredential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pat { .. } => formatter.write_str("StoredCredential::Pat(<redacted>)"),
            Self::Session { .. } => formatter.write_str("StoredCredential::Session(<redacted>)"),
        }
    }
}

impl StoredCredential {
    /// Returns the credential kind label (`pat` or `session`).
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Pat { .. } => "pat",
            Self::Session { .. } => "session",
        }
    }

    /// Validates basic shape; used before sending headers.
    pub fn validate(&self) -> Result<(), CredentialError> {
        match self {
            Self::Pat { token } => {
                if token.is_empty() || token.len() > MAX_PAT_LEN || token.contains(['\r', '\n']) {
                    return Err(CredentialError::new(
                        "invalid_credential",
                        "Stored credential is invalid.",
                    ));
                }
            }
            Self::Session {
                session_cookie,
                csrf_token,
            } => {
                if session_cookie.is_empty()
                    || csrf_token.is_empty()
                    || session_cookie.contains(['\r', '\n', ';'])
                    || csrf_token.contains(['\r', '\n', ';'])
                {
                    return Err(CredentialError::new(
                        "invalid_credential",
                        "Stored credential is invalid.",
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Generic, value-free credential error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialError {
    /// Stable code.
    pub code: &'static str,
    /// Generic message.
    pub message: &'static str,
}

impl CredentialError {
    const fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }
}

impl fmt::Display for CredentialError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for CredentialError {}

/// Injectable credential backend abstraction (real keyring in production, memory in tests).
pub trait CredentialBackend: Send + Sync {
    /// Backend identifier exposed to the UI (`os_keyring` / `memory`).
    fn kind(&self) -> &'static str;
    /// Loads the credential for a profile.
    fn get(&self, profile_id: &str) -> Result<Option<StoredCredential>, CredentialError>;
    /// Stores or replaces the credential for a profile.
    fn set(&self, profile_id: &str, credential: &StoredCredential) -> Result<(), CredentialError>;
    /// Deletes the credential for a profile (missing is success).
    fn delete(&self, profile_id: &str) -> Result<(), CredentialError>;
}

/// OS keyring / Windows Credential Manager backend using the `keyring` crate (DPAPI).
pub struct KeyringBackend;

impl KeyringBackend {
    fn entry(profile_id: &str) -> Result<keyring::Entry, CredentialError> {
        keyring::Entry::new(KEYRING_SERVICE, &credential_username(profile_id)).map_err(|_| {
            CredentialError::new(
                "keyring_unavailable",
                "The operating system keyring is unavailable.",
            )
        })
    }
}

impl CredentialBackend for KeyringBackend {
    fn kind(&self) -> &'static str {
        "os_keyring"
    }

    fn get(&self, profile_id: &str) -> Result<Option<StoredCredential>, CredentialError> {
        let entry = Self::entry(profile_id)?;
        match entry.get_password() {
            Ok(raw) => {
                let credential: StoredCredential = serde_json::from_str(&raw).map_err(|_| {
                    CredentialError::new("keyring_corrupt", "Stored credential could not be read.")
                })?;
                credential.validate()?;
                Ok(Some(credential))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(CredentialError::new(
                "keyring_unavailable",
                "The operating system keyring is unavailable.",
            )),
        }
    }

    fn set(&self, profile_id: &str, credential: &StoredCredential) -> Result<(), CredentialError> {
        credential.validate()?;
        let json = serde_json::to_string(credential)
            .map_err(|_| CredentialError::new("keyring_error", "Credential could not be saved."))?;
        let entry = Self::entry(profile_id)?;
        entry.set_password(&json).map_err(|_| {
            CredentialError::new(
                "keyring_unavailable",
                "The operating system keyring is unavailable.",
            )
        })
    }

    fn delete(&self, profile_id: &str) -> Result<(), CredentialError> {
        let entry = Self::entry(profile_id)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(CredentialError::new(
                "keyring_unavailable",
                "The operating system keyring is unavailable.",
            )),
        }
    }
}

/// In-memory credential backend for unit tests and explicitly ephemeral development use.
#[derive(Default, Clone)]
pub struct MemoryCredentialBackend {
    entries: Arc<Mutex<HashMap<String, StoredCredential>>>,
}

impl MemoryCredentialBackend {
    /// Creates an empty in-memory backend.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl CredentialBackend for MemoryCredentialBackend {
    fn kind(&self) -> &'static str {
        "memory"
    }

    fn get(&self, profile_id: &str) -> Result<Option<StoredCredential>, CredentialError> {
        let guard = self.entries.lock().map_err(|_| {
            CredentialError::new("keyring_error", "Credential store is unavailable.")
        })?;
        Ok(guard.get(profile_id).cloned())
    }

    fn set(&self, profile_id: &str, credential: &StoredCredential) -> Result<(), CredentialError> {
        credential.validate()?;
        let mut guard = self.entries.lock().map_err(|_| {
            CredentialError::new("keyring_error", "Credential store is unavailable.")
        })?;
        guard.insert(profile_id.to_owned(), credential.clone());
        Ok(())
    }

    fn delete(&self, profile_id: &str) -> Result<(), CredentialError> {
        let mut guard = self.entries.lock().map_err(|_| {
            CredentialError::new("keyring_error", "Credential store is unavailable.")
        })?;
        guard.remove(profile_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_validate_and_normalize() {
        let profile = Profile::new(" Local server ", "http://127.0.0.1:8080/").unwrap();
        assert_eq!(profile.name, "Local server");
        assert_eq!(profile.server_url, "http://127.0.0.1:8080");
        assert!(profile.id.starts_with("profile-"));
        profile.validate().unwrap();

        let custom = Profile::with_id(Some("work"), "Work", "https://atrium.example.test").unwrap();
        assert_eq!(custom.id, "work");
        assert!(Profile::with_id(Some("Bad Id"), "Work", "https://x.test").is_err());
        assert!(Profile::with_id(Some("../../etc"), "Work", "https://x.test").is_err());
        assert!(Profile::new("", "https://x.test").is_err());
        assert!(Profile::new(&"a".repeat(81), "https://x.test").is_err());
        assert!(Profile::new("Work", "file:///C:/secret").is_err());
        assert!(Profile::new("Insecure", "http://atrium.example.test").is_err());
        assert!(Profile::new("Loopback", "http://localhost:8080").is_ok());
        let mut tampered = profile.clone();
        tampered.server_url = "https://atrium.example.test/".to_owned();
        assert!(tampered.validate().is_err());
    }

    #[test]
    fn pat_input_validation_rejects_agent_tokens_and_junk() {
        let token = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
        assert_eq!(validate_pat_input(&format!("  {token}\n")).unwrap(), token);
        assert!(validate_pat_input("").is_err());
        assert!(validate_pat_input("atr_pat_short").is_err());
        assert!(validate_pat_input("atr_agt_TEST_0123456789abcdefghijklmnopqrstuvwxyz").is_err());
        assert!(validate_pat_input("atr_pat_TEST_with space 12345678").is_err());
        assert!(validate_pat_input(&format!("atr_pat_{}", "a".repeat(600))).is_err());
    }

    #[test]
    fn credential_debug_and_serialization_never_expose_values() {
        let pat = StoredCredential::Pat {
            token: "atr_pat_TEST_supersecretvalue123456".to_owned(),
        };
        let debug = format!("{pat:?}");
        assert!(!debug.contains("supersecret"));
        assert!(debug.contains("redacted"));
        assert_eq!(pat.kind(), "pat");
        let session = StoredCredential::Session {
            session_cookie: "session-secret-value".to_owned(),
            csrf_token: "csrf-secret-value".to_owned(),
        };
        let debug = format!("{session:?}");
        assert!(!debug.contains("session-secret-value"));
        assert!(!debug.contains("csrf-secret-value"));
        assert_eq!(session.kind(), "session");
        assert!(session.validate().is_ok());
        assert!(StoredCredential::Session {
            session_cookie: "bad;cookie".to_owned(),
            csrf_token: "csrf".to_owned(),
        }
        .validate()
        .is_err());
    }

    #[test]
    fn memory_backend_round_trips_without_plaintext_in_settings() {
        let backend = MemoryCredentialBackend::new();
        let profile = Profile::new("Local", "http://127.0.0.1:8080").unwrap();
        assert!(backend.get(&profile.id).unwrap().is_none());
        let credential = StoredCredential::Pat {
            token: "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz".to_owned(),
        };
        backend.set(&profile.id, &credential).unwrap();
        assert_eq!(backend.get(&profile.id).unwrap(), Some(credential));
        backend.delete(&profile.id).unwrap();
        assert!(backend.get(&profile.id).unwrap().is_none());
        assert_eq!(backend.kind(), "memory");
    }

    #[test]
    fn keyring_target_name_is_profile_scoped_and_frozen() {
        assert_eq!(KEYRING_SERVICE, "dev.erikibolya.atrium");
        assert_eq!(credential_username("work"), "profile:work:credential");
        assert_ne!(credential_username("work"), credential_username("personal"));
    }
}
