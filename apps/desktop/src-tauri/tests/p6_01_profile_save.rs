//! Profile edit credential-isolation tests: changing a profile's server origin must remove the
//! old keyring credential and cancel active streams before the new origin is persisted.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use atrium_desktop_lib::auth::{
    CredentialBackend, CredentialError, MemoryCredentialBackend, Profile, StoredCredential,
};
use atrium_desktop_lib::commands::{save_profile, ProfileInput};
use atrium_desktop_lib::BackendState;
use uuid::Uuid;

const PAT: &str = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "atrium-profile-save-test-{name}-{}-{}",
        std::process::id(),
        Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn state_with_profile(
    name: &str,
    server_url: &str,
) -> (PathBuf, Arc<MemoryCredentialBackend>, BackendState, Profile) {
    let dir = temp_dir(name);
    let credentials = Arc::new(MemoryCredentialBackend::new());
    let state = BackendState::new(dir.clone(), credentials.clone());
    let profile = Profile::with_id(Some("work"), "Work", server_url).unwrap();
    state
        .update_settings(|settings| {
            settings.upsert_profile(profile.clone())?;
            settings.active_profile_id = Some(profile.id.clone());
            Ok(())
        })
        .unwrap();
    (dir, credentials, state, profile)
}

#[tokio::test]
async fn origin_change_deletes_credential_cancels_streams_and_persists_new_url() {
    let (dir, credentials, state, profile) =
        state_with_profile("origin", "https://old.example.test");
    let credential = StoredCredential::Pat {
        token: PAT.to_string(),
    };
    credentials.set(&profile.id, &credential).unwrap();
    let handle = tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(60)).await;
    });
    state
        .streams()
        .insert("project:one", &profile.id, handle.abort_handle())
        .unwrap();
    assert_eq!(state.streams().len(), 1);

    let outcome = save_profile(
        &state,
        ProfileInput {
            id: Some("work".to_string()),
            name: "Work".to_string(),
            server_url: "https://new.example.test/".to_string(),
        },
    )
    .unwrap();
    assert!(outcome.authentication_invalidated);
    assert_eq!(outcome.profile_id, "work");
    assert_eq!(outcome.view.profiles.len(), 1);
    assert_eq!(
        outcome.view.profiles[0].server_url,
        "https://new.example.test"
    );
    assert!(credentials.get("work").unwrap().is_none());
    assert!(state.streams().is_empty());

    // The new origin is persisted and reloads cleanly without any credential material.
    let reloaded = BackendState::new(dir.clone(), Arc::new(MemoryCredentialBackend::new()));
    assert_eq!(
        reloaded.settings().profile("work").unwrap().server_url,
        "https://new.example.test"
    );
    let raw = std::fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(!raw.contains("atr_pat_"));
    handle.abort();
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn rename_without_origin_change_keeps_credential_and_streams() {
    let (dir, credentials, state, profile) =
        state_with_profile("rename", "https://old.example.test");
    let credential = StoredCredential::Session {
        session_cookie: "session-secret".to_string(),
        csrf_token: "csrf-secret".to_string(),
    };
    credentials.set(&profile.id, &credential).unwrap();
    let handle = tokio::spawn(async {
        tokio::time::sleep(Duration::from_secs(60)).await;
    });
    state
        .streams()
        .insert("project:one", &profile.id, handle.abort_handle())
        .unwrap();

    let outcome = save_profile(
        &state,
        ProfileInput {
            id: Some("work".to_string()),
            name: "Work renamed".to_string(),
            server_url: "https://old.example.test".to_string(),
        },
    )
    .unwrap();
    assert!(!outcome.authentication_invalidated);
    assert_eq!(outcome.view.profiles[0].name, "Work renamed");
    assert_eq!(credentials.get("work").unwrap(), Some(credential));
    assert_eq!(state.streams().len(), 1);
    handle.abort();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn insecure_origin_update_is_rejected_without_touching_existing_credential() {
    let (dir, credentials, state, profile) =
        state_with_profile("insecure", "https://old.example.test");
    let credential = StoredCredential::Pat {
        token: PAT.to_string(),
    };
    credentials.set(&profile.id, &credential).unwrap();

    let error = save_profile(
        &state,
        ProfileInput {
            id: Some("work".to_string()),
            name: "Work".to_string(),
            server_url: "http://new.example.test".to_string(),
        },
    )
    .unwrap_err();
    assert_eq!(error.code, "insecure_scheme");
    assert_eq!(
        state.settings().profile("work").unwrap().server_url,
        "https://old.example.test"
    );
    assert_eq!(credentials.get("work").unwrap(), Some(credential));
    let _ = std::fs::remove_dir_all(dir);
}

struct FailingDeleteBackend {
    inner: MemoryCredentialBackend,
}

impl CredentialBackend for FailingDeleteBackend {
    fn kind(&self) -> &'static str {
        "memory"
    }

    fn get(&self, profile_id: &str) -> Result<Option<StoredCredential>, CredentialError> {
        self.inner.get(profile_id)
    }

    fn set(&self, profile_id: &str, credential: &StoredCredential) -> Result<(), CredentialError> {
        self.inner.set(profile_id, credential)
    }

    fn delete(&self, _profile_id: &str) -> Result<(), CredentialError> {
        Err(CredentialError {
            code: "keyring_unavailable",
            message: "The operating system keyring is unavailable.",
        })
    }
}

#[test]
fn failed_credential_delete_aborts_origin_change_while_old_origin_stays_bound() {
    let dir = temp_dir("delete-fail");
    let backend = Arc::new(FailingDeleteBackend {
        inner: MemoryCredentialBackend::new(),
    });
    let state = BackendState::new(dir.clone(), backend.clone());
    let profile = Profile::with_id(Some("work"), "Work", "https://old.example.test").unwrap();
    state
        .update_settings(|settings| {
            settings.upsert_profile(profile.clone())?;
            settings.active_profile_id = Some(profile.id.clone());
            Ok(())
        })
        .unwrap();
    let credential = StoredCredential::Pat {
        token: PAT.to_string(),
    };
    state.credentials().set("work", &credential).unwrap();

    let error = save_profile(
        &state,
        ProfileInput {
            id: Some("work".to_string()),
            name: "Work".to_string(),
            server_url: "https://new.example.test".to_string(),
        },
    )
    .unwrap_err();
    assert_eq!(error.code, "keyring_unavailable");
    // The old origin remains persisted with its credential still bound to it; nothing was sent to
    // the new origin.
    assert_eq!(
        state.settings().profile("work").unwrap().server_url,
        "https://old.example.test"
    );
    assert_eq!(state.credentials().get("work").unwrap(), Some(credential));
    let _ = std::fs::remove_dir_all(dir);
}
