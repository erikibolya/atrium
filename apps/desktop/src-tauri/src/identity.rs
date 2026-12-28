//! Bind desktop work to the account that authenticated against this profile and origin.
//! The WebView supplies an expected identity. Only native login or `/auth/me` can
//! establish a binding, and changing the keyring credential invalidates it.

use std::collections::HashMap;
use std::sync::MutexGuard;

use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::api::ApiErrorPayload;
use crate::auth::{Profile, StoredCredential};
use crate::BackendState;

#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountScope {
    pub profile_id: String,
    pub server_url: String,
    pub account_id: String,
}

struct VerifiedAccount {
    owner: AccountScope,
    credential: [u8; 32],
    pat_id: Option<Uuid>,
}

#[derive(Default)]
pub(crate) struct Accounts {
    verified: HashMap<String, VerifiedAccount>,
    offline: HashMap<String, OfflineLogout>,
    // A failed OS delete must not silently sign the user back in on the next
    // status check. Only a removal retry or a new login can clear this entry.
    pending_removal: HashMap<String, PendingRemoval>,
    // Login changes the active profile in *all* windows. Only the last decision
    // may do so, even if an earlier HTTP response arrives later.
    login: Option<(String, Uuid)>,
}

impl Accounts {
    pub(crate) fn invalidate(&mut self, profile_id: &str) {
        self.verified.remove(profile_id);
        self.offline.remove(profile_id);
        self.pending_removal.remove(profile_id);
        self.cancel_login(profile_id);
    }

    fn cancel_login(&mut self, profile_id: &str) {
        if self.login.as_ref().is_some_and(|(id, _)| id == profile_id) {
            self.login = None;
        }
    }

    pub(crate) fn switch_profile(&mut self) {
        self.login = None;
        self.verified.clear();
        self.offline.clear();
    }

    fn pending(&self, profile: &Profile, credential: &StoredCredential) -> Option<&PendingRemoval> {
        self.pending_removal
            .get(&profile.id)
            .filter(|pending| pending.credential == fingerprint(credential))
    }
}

struct PendingRemoval {
    credential: [u8; 32],
    account_id: Option<String>,
    revocation_unconfirmed: bool,
}

struct OfflineLogout {
    credential: [u8; 32],
    ticket: String,
}

pub(crate) struct LoginAttempt {
    id: Uuid,
    previous: Option<[u8; 32]>,
}

pub(crate) struct LogoutAttempt {
    pub credential: Option<StoredCredential>,
    pub remote: bool,
    pub pat_id: Option<Uuid>,
    pub revocation_unconfirmed: bool,
}

pub(crate) enum ForgetOutcome {
    Changed,
    Removed(Option<String>),
}

pub(crate) fn account_changed() -> ApiErrorPayload {
    ApiErrorPayload::new("account_changed", "The active account has changed.")
}

fn fingerprint(credential: &StoredCredential) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(credential.kind());
    match credential {
        StoredCredential::Pat { token } => digest.update(token),
        StoredCredential::Session {
            session_cookie,
            csrf_token,
        } => {
            digest.update(session_cookie.len().to_be_bytes());
            digest.update(session_cookie);
            digest.update(csrf_token);
        }
    }
    digest.finalize().into()
}

impl AccountScope {
    pub(crate) fn authenticated(
        profile: &Profile,
        credential: &StoredCredential,
        session: &Value,
    ) -> Result<Self, ApiErrorPayload> {
        let account_id = session["account"]["id"].as_str().unwrap_or_default();
        if !Uuid::parse_str(account_id).is_ok_and(|id| !id.is_nil() && id.to_string() == account_id)
            || session["account"]["status"].as_str() != Some("active")
            || session["principal"]["account_id"].as_str() != Some(account_id)
            || session["principal"]["kind"].as_str() != Some(credential.kind())
        {
            return Err(ApiErrorPayload::new(
                "invalid_server_response",
                "The server did not confirm the authenticated account.",
            ));
        }
        Ok(Self {
            profile_id: profile.id.clone(),
            server_url: profile.server_url.clone(),
            account_id: account_id.to_owned(),
        })
    }

    /// Stable across sign-ins. Paths never contain server URLs or account identifiers.
    pub(crate) fn storage_key(&self) -> String {
        let fields = [&self.profile_id, &self.server_url, &self.account_id];
        let encoded = serde_json::to_vec(&fields).expect("a string array is serializable");
        crate::updater::sha256_hex(&encoded)
    }
}

impl BackendState {
    // Lock order: account changes, then settings/keyring. Never hold across HTTP.
    pub(crate) fn accounts(&self) -> Result<MutexGuard<'_, Accounts>, ApiErrorPayload> {
        self.accounts.lock().map_err(|_| account_changed())
    }

    fn check_profile(&self, profile: &Profile) -> Result<(), ApiErrorPayload> {
        if !self
            .settings()
            .profile(&profile.id)
            .is_some_and(|p| p.server_url == profile.server_url)
        {
            return Err(account_changed());
        }
        Ok(())
    }

    pub(crate) fn credential_for(
        &self,
        profile: &Profile,
    ) -> Result<Option<StoredCredential>, ApiErrorPayload> {
        let _accounts = self.accounts()?;
        self.check_profile(profile)?;
        if self.settings().active_profile_id.as_ref() != Some(&profile.id) {
            return Err(account_changed());
        }
        Ok(self.credentials().get(&profile.id)?)
    }

    pub(crate) fn removal_pending(&self, profile: &Profile, credential: &StoredCredential) -> bool {
        self.accounts().map_or(true, |accounts| {
            accounts.pending(profile, credential).is_some()
        })
    }

    pub(crate) fn begin_login(&self, profile: &Profile) -> Result<LoginAttempt, ApiErrorPayload> {
        let mut accounts = self.accounts()?;
        self.check_profile(profile)?;
        let previous = self
            .credentials()
            .get(&profile.id)?
            .as_ref()
            .map(fingerprint);
        let id = Uuid::new_v4();
        accounts.login = Some((profile.id.clone(), id));
        Ok(LoginAttempt { id, previous })
    }

    /// An offline window cannot establish the account. Give it only the ability
    /// to remove the exact local credential that failed the connection check.
    pub(crate) fn offline_logout_ticket(
        &self,
        profile: &Profile,
        credential: &StoredCredential,
    ) -> Result<String, ApiErrorPayload> {
        let mut accounts = self.accounts()?;
        self.check_profile(profile)?;
        if self.settings().active_profile_id.as_ref() != Some(&profile.id)
            || self.credentials().get(&profile.id)?.as_ref() != Some(credential)
        {
            return Err(account_changed());
        }
        let credential = fingerprint(credential);
        if let Some(entry) = accounts.offline.get(&profile.id) {
            if entry.credential == credential {
                return Ok(entry.ticket.clone());
            }
        }
        let ticket = Uuid::new_v4().to_string();
        accounts.offline.insert(
            profile.id.clone(),
            OfflineLogout {
                credential,
                ticket: ticket.clone(),
            },
        );
        Ok(ticket)
    }

    // Deny local operations before any logout HTTP and keep the block in place
    // if the keyring becomes unavailable. Never block a newer verified account.
    fn block_credential(
        &self,
        accounts: &mut Accounts,
        profile: &Profile,
        credential: [u8; 32],
        revocation_unconfirmed: bool,
    ) -> bool {
        let id = &profile.id;
        if accounts
            .verified
            .get(id)
            .is_some_and(|entry| entry.credential != credential)
            || accounts
                .pending_removal
                .get(id)
                .is_some_and(|entry| entry.credential != credential)
        {
            return false;
        }
        let account_id = accounts
            .verified
            .remove(id)
            .map(|entry| entry.owner.account_id);
        accounts
            .pending_removal
            .entry(id.clone())
            .and_modify(|entry| entry.revocation_unconfirmed |= revocation_unconfirmed)
            .or_insert(PendingRemoval {
                credential,
                account_id,
                revocation_unconfirmed,
            });
        self.streams().cancel_profile(id);
        true
    }

    pub(crate) fn begin_logout(
        &self,
        profile: &Profile,
        owner: Option<&AccountScope>,
        ticket: Option<&str>,
    ) -> Result<LogoutAttempt, ApiErrorPayload> {
        let mut accounts = self.accounts()?;
        self.check_profile(profile)?;
        if self.settings().active_profile_id.as_ref() != Some(&profile.id) {
            return Err(account_changed());
        }
        let (expected, remote, pat_id) = if let Some(owner) = owner {
            if owner.profile_id != profile.id || owner.server_url != profile.server_url {
                return Err(account_changed());
            }
            if let Some(pending) = accounts.pending_removal.get(&profile.id) {
                if pending.account_id.as_ref() != Some(&owner.account_id) {
                    return Err(account_changed());
                }
                (Some(pending.credential), false, None)
            } else {
                let verified = accounts
                    .verified
                    .get(&profile.id)
                    .filter(|entry| entry.owner == *owner)
                    .ok_or_else(account_changed)?;
                (Some(verified.credential), true, verified.pat_id)
            }
        } else if let Some(ticket) = ticket {
            let entry = accounts
                .offline
                .get(&profile.id)
                .filter(|entry| entry.ticket == ticket)
                .ok_or_else(account_changed)?;
            (Some(entry.credential), false, None)
        } else {
            // Cancel a pending first sign-in only when the profile is still empty.
            (None, false, None)
        };
        let current = self.credentials().get(&profile.id);
        if current
            .as_ref()
            .is_ok_and(|key| key.as_ref().map(fingerprint) != expected)
        {
            return Err(account_changed());
        }
        if let Some(expected) = expected {
            if !self.block_credential(&mut accounts, profile, expected, remote && current.is_err())
            {
                return Err(account_changed());
            }
        }
        accounts.cancel_login(&profile.id);
        Ok(LogoutAttempt {
            credential: current?,
            remote,
            pat_id,
            revocation_unconfirmed: accounts
                .pending_removal
                .get(&profile.id)
                .is_some_and(|entry| entry.revocation_unconfirmed),
        })
    }

    /// An auth refresh may complete after a new login. Never let it rebind a
    /// different credential, or install a login against an edited server URL.
    pub(crate) fn bind_account(
        &self,
        profile: &Profile,
        credential: &StoredCredential,
        session: &Value,
        login: Option<LoginAttempt>,
    ) -> Result<(), ApiErrorPayload> {
        let owner = AccountScope::authenticated(profile, credential, session)?;
        let mut accounts = self.accounts()?;
        self.check_profile(profile)?;
        let current = self.credentials().get(&profile.id)?;
        if let Some(login) = login {
            if !accounts
                .login
                .as_ref()
                .is_some_and(|(id, ticket)| id == &profile.id && *ticket == login.id)
                || current.as_ref().map(fingerprint) != login.previous
            {
                return Err(account_changed());
            }
            accounts.login = None;
            self.credentials().set(&profile.id, credential)?;
            if self.settings().active_profile_id.as_ref() != Some(&profile.id) {
                if let Err((code, message)) = self.update_settings(|settings| {
                    settings.active_profile_id = Some(profile.id.clone());
                    Ok(())
                }) {
                    match current {
                        Some(previous) => self.credentials().set(&profile.id, &previous)?,
                        None => self.credentials().delete(&profile.id)?,
                    }
                    return Err(ApiErrorPayload::new(code, message));
                }
            }
            self.streams().cancel_all();
            accounts.switch_profile();
        } else if self.settings().active_profile_id.as_ref() != Some(&profile.id)
            || current.as_ref() != Some(credential)
            || accounts.pending(profile, credential).is_some()
        {
            return Err(account_changed());
        } else if let Some(previous) = accounts.verified.get(&profile.id) {
            if previous.credential == fingerprint(credential) && previous.owner != owner {
                return Err(account_changed());
            }
            if previous.owner != owner {
                self.streams().cancel_profile(&profile.id);
            }
        }
        // A verified, different keyring credential supersedes any failed
        // removal for this profile. A refresh with the blocked key failed above.
        accounts.pending_removal.remove(&profile.id);
        accounts.offline.remove(&profile.id);
        let pat_id = session["principal"]["token_id"].as_str().and_then(|raw| {
            Uuid::parse_str(raw)
                .ok()
                .filter(|id| !id.is_nil() && id.to_string() == raw)
        });
        accounts.verified.insert(
            profile.id.clone(),
            VerifiedAccount {
                owner,
                credential: fingerprint(credential),
                pat_id,
            },
        );
        Ok(())
    }

    pub(crate) fn rotate_credential(
        &self,
        owner: &AccountScope,
        current: &StoredCredential,
        rotated: &StoredCredential,
    ) -> Result<(), ApiErrorPayload> {
        let mut accounts = self.recheck_account(owner, current)?;
        let binding = accounts
            .verified
            .get_mut(&owner.profile_id)
            .ok_or_else(account_changed)?;
        self.credentials().set(&owner.profile_id, rotated)?;
        binding.credential = fingerprint(rotated);
        accounts.offline.remove(&owner.profile_id);
        Ok(())
    }

    /// A delayed logout or 401 belongs only to the credential that made the request.
    pub(crate) fn forget_credential(
        &self,
        profile: &Profile,
        expected: Option<&StoredCredential>,
    ) -> Result<ForgetOutcome, ApiErrorPayload> {
        self.finish_logout(profile, expected, false)
    }

    pub(crate) fn finish_logout(
        &self,
        profile: &Profile,
        expected: Option<&StoredCredential>,
        revocation_unconfirmed: bool,
    ) -> Result<ForgetOutcome, ApiErrorPayload> {
        let mut accounts = self.accounts()?;
        if self.check_profile(profile).is_err() {
            return Ok(ForgetOutcome::Changed);
        }
        match self.credentials().get(&profile.id) {
            Ok(current) if current.as_ref() != expected => return Ok(ForgetOutcome::Changed),
            Err(error) => {
                if let Some(key) = expected {
                    if !self.block_credential(
                        &mut accounts,
                        profile,
                        fingerprint(key),
                        revocation_unconfirmed,
                    ) {
                        return Ok(ForgetOutcome::Changed);
                    }
                }
                return Err(error.into());
            }
            _ => {}
        }
        let account_id = accounts
            .verified
            .remove(&profile.id)
            .map(|binding| binding.owner.account_id)
            .or_else(|| {
                expected.and_then(|key| accounts.pending(profile, key)?.account_id.clone())
            });
        self.streams().cancel_profile(&profile.id);
        if let Some(credential) = expected {
            if let Err(error) = self.credentials().delete(&profile.id) {
                accounts.pending_removal.insert(
                    profile.id.clone(),
                    PendingRemoval {
                        credential: fingerprint(credential),
                        account_id,
                        revocation_unconfirmed,
                    },
                );
                return Err(error.into());
            }
        }
        accounts.pending_removal.remove(&profile.id);
        accounts.offline.remove(&profile.id);
        Ok(ForgetOutcome::Removed(account_id))
    }

    pub(crate) fn authorize_account(
        &self,
        owner: &AccountScope,
    ) -> Result<(Profile, StoredCredential), ApiErrorPayload> {
        let accounts = self.accounts()?;
        self.authorize_in(&accounts, owner)
    }

    /// Make a short, synchronous registry change indivisible from authorization.
    pub(crate) fn with_account<T>(
        &self,
        owner: &AccountScope,
        operation: impl FnOnce() -> T,
    ) -> Result<T, ApiErrorPayload> {
        let accounts = self.accounts()?;
        self.authorize_in(&accounts, owner)?;
        Ok(operation())
    }

    /// Validate the initiating session again after network IO. A caller registering
    /// a stream keeps the guard until cancellation can find it in the registry.
    pub(crate) fn recheck_account(
        &self,
        owner: &AccountScope,
        expected: &StoredCredential,
    ) -> Result<MutexGuard<'_, Accounts>, ApiErrorPayload> {
        let accounts = self.accounts()?;
        let (_, current) = self
            .authorize_in(&accounts, owner)
            .map_err(|_| account_changed())?;
        if current != *expected {
            return Err(account_changed());
        }
        Ok(accounts)
    }

    fn authorize_in(
        &self,
        accounts: &Accounts,
        owner: &AccountScope,
    ) -> Result<(Profile, StoredCredential), ApiErrorPayload> {
        let settings = self.settings();
        let profile = settings.profile(&owner.profile_id).ok_or_else(|| {
            ApiErrorPayload::new("profile_not_found", "Server profile was not found.")
        })?;
        if settings.active_profile_id.as_ref() != Some(&profile.id)
            || profile.server_url != owner.server_url
        {
            return Err(account_changed());
        }
        let credential = self.credentials().get(&profile.id)?.ok_or_else(|| {
            ApiErrorPayload::new("auth_required", "Sign in before calling the Atrium API.")
                .with_status(401)
        })?;
        credential.validate()?;
        if !accounts.verified.get(&profile.id).is_some_and(|binding| {
            binding.owner == *owner && binding.credential == fingerprint(&credential)
        }) {
            return Err(account_changed());
        }
        Ok((profile.clone(), credential))
    }
}
