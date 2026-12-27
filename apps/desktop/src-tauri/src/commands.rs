//! Tauri command surface exposed to the Atrium Desktop WebView.
//!
//! All commands validate their inputs; none accept raw shell commands, arbitrary headers or
//! credentials from the WebView. Tokens/session secrets are handled only inside Rust and the OS
//! keyring; responses contain server JSON, non-secret profile/settings data and typed errors.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::api::{
    accept_invite, check_health, error_from_response, execute_http_with_cookies, fetch_me,
    is_password_change_request, login_with_password, login_with_pat, logout_session,
    request_password_reset, reset_password, revoke_pat, rotated_session_credential,
    should_revoke_on_unauthorized, ApiErrorPayload, ApiResponse, InviteAccepted,
    PasswordForgotAccepted, PasswordResetCompleted, ProxyRequest,
};
use crate::auth::{Profile, StoredCredential};
use crate::deeplink::DeepLinkAction;
use crate::identity::{account_changed, AccountScope, ForgetOutcome};
use crate::settings::{Settings, SettingsPatch};
use crate::windows::WindowLabel;
use crate::BackendState;

/// Status values returned by `auth_status` and auth mutations.
#[derive(Debug, Clone, Serialize)]
pub struct AuthStatusView {
    /// Active/selected profile, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
    /// `unconfigured`, `signed_out`, `authenticated`, `offline` or `keyring_unavailable`.
    pub status: String,
    /// Server `AuthSessionView` JSON when authenticated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<serde_json::Value>,
    /// Credential kind (`pat` / `session`) without any secret material.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credential_kind: Option<String>,
    /// Opaque identifier for forgetting this credential only, when offline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logout_ticket: Option<String>,
    /// Typed error when status is `offline`/`keyring_unavailable`/`signed_out`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ApiErrorPayload>,
    /// Credential backend kind (`os_keyring`).
    pub keyring: String,
}

/// Profiles list returned by profile commands.
#[derive(Debug, Clone, Serialize)]
pub struct ProfilesView {
    /// Non-secret profiles.
    pub profiles: Vec<Profile>,
    /// Active profile id.
    pub active_profile_id: Option<String>,
    /// Credential backend kind.
    pub keyring: String,
}

/// Profile create/update input from the WebView.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileInput {
    /// Existing profile id when updating.
    #[serde(default)]
    pub id: Option<String>,
    /// Display name.
    pub name: String,
    /// Server origin (`https`, or `http` for loopback development hosts only).
    pub server_url: String,
}

/// Result of saving a profile: updated non-secret view and whether the profile's server origin
/// changed (which invalidates keyring credentials and active streams).
#[derive(Debug, Clone, Serialize)]
pub struct ProfileSaveOutcome {
    /// Updated profiles view.
    pub view: ProfilesView,
    /// True when the profile credential/streams were cleared because the server URL changed.
    pub authentication_invalidated: bool,
    /// Id of the saved profile.
    pub profile_id: String,
}

/// Connection test result.
#[derive(Debug, Clone, Serialize)]
pub struct ConnectionTest {
    /// Always true when returned as `Ok` (health endpoint responded 2xx).
    pub ok: bool,
    /// HTTP status.
    pub status: u16,
    /// Normalized server origin.
    pub server_url: String,
}

fn resolve_profile(
    state: &BackendState,
    profile_id: Option<&str>,
) -> Result<Profile, ApiErrorPayload> {
    let settings = state.settings();
    let profile = match profile_id {
        Some(id) => settings.profile(id).cloned(),
        None => settings.active_profile().cloned(),
    };
    profile.ok_or_else(|| {
        if profile_id.is_some() {
            ApiErrorPayload::new("profile_not_found", "Server profile was not found.")
        } else {
            ApiErrorPayload::new(
                "profile_required",
                "Add a server profile before signing in.",
            )
        }
    })
}

// A profile can be edited in another window while credentials are being entered.
// Only send secrets to the origin that was visible on this form.
fn login_profile(
    state: &BackendState,
    id: &str,
    server_url: &str,
) -> Result<Profile, ApiErrorPayload> {
    let profile = resolve_profile(state, Some(id))?;
    if profile.server_url != server_url {
        return Err(account_changed());
    }
    Ok(profile)
}

fn profiles_view(state: &BackendState) -> ProfilesView {
    let settings = state.settings();
    ProfilesView {
        profiles: settings.profiles.clone(),
        active_profile_id: settings.active_profile_id.clone(),
        keyring: state.credentials().kind().to_owned(),
    }
}

fn emit_event<R: tauri::Runtime, T: Serialize + Clone>(
    app: &AppHandle<R>,
    event: &str,
    payload: T,
) {
    let _ = app.emit(event, payload);
}

fn parse_session_value(body: &str) -> Result<serde_json::Value, ApiErrorPayload> {
    let mut value: serde_json::Value = serde_json::from_str(body).map_err(|_| {
        ApiErrorPayload::new(
            "invalid_server_response",
            "The server returned an unexpected authentication response.",
        )
    })?;
    if value.get("account").is_none() || value.get("principal").is_none() {
        return Err(ApiErrorPayload::new(
            "invalid_server_response",
            "The server returned an incomplete authentication response.",
        ));
    }
    // The session cookie and its CSRF credential are handled by the native proxy.
    if let Some(fields) = value.as_object_mut() {
        fields.remove("csrf_token");
    }
    Ok(value)
}

fn authenticated_view(
    profile: &Profile,
    credential_kind: &str,
    session: serde_json::Value,
    keyring: String,
) -> AuthStatusView {
    AuthStatusView {
        profile: Some(profile.clone()),
        status: "authenticated".to_owned(),
        session: Some(session),
        credential_kind: Some(credential_kind.to_owned()),
        logout_ticket: None,
        error: None,
        keyring,
    }
}

fn signed_out_view(
    profile: Option<Profile>,
    error: Option<ApiErrorPayload>,
    keyring: String,
) -> AuthStatusView {
    AuthStatusView {
        profile,
        status: "signed_out".to_owned(),
        session: None,
        credential_kind: None,
        logout_ticket: None,
        error,
        keyring,
    }
}

/// Computes current authentication status for a profile, validating cached credentials against
/// `/api/v1/auth/me`. Revoked/invalid credentials clear the keyring entry and open streams.
pub async fn compute_auth_status(
    app: Option<&AppHandle>,
    state: &BackendState,
    profile: &Profile,
) -> AuthStatusView {
    let keyring = state.credentials().kind().to_owned();
    let credential = match state.credential_for(profile) {
        Ok(Some(credential)) => credential,
        Ok(None) => return signed_out_view(Some(profile.clone()), None, keyring),
        Err(error) => {
            return AuthStatusView {
                profile: Some(profile.clone()),
                status: "keyring_unavailable".to_owned(),
                session: None,
                credential_kind: None,
                logout_ticket: None,
                error: Some(error),
                keyring,
            };
        }
    };
    let offline = |error| {
        let (ticket, error) = match state.offline_logout_ticket(profile, &credential) {
            Ok(ticket) => (Some(ticket), error),
            Err(error) => (None, error),
        };
        AuthStatusView {
            profile: Some(profile.clone()),
            status: if error.code == "keyring_unavailable" {
                "keyring_unavailable"
            } else {
                "offline"
            }
            .into(),
            session: None,
            credential_kind: Some(credential.kind().to_owned()),
            logout_ticket: ticket,
            error: Some(error),
            keyring: keyring.clone(),
        }
    };
    let failed_removal = || AuthStatusView {
        status: "keyring_unavailable".into(),
        ..offline(ApiErrorPayload::new(
            "logout_failed",
            "The saved sign-in could not be removed.",
        ))
    };
    if state.removal_pending(profile, &credential) {
        return failed_removal();
    }
    match fetch_me(state.api().http(), &profile.server_url, &credential).await {
        Ok(response) if response.status == 200 => match parse_session_value(&response.body)
            .and_then(|session| {
                state.bind_account(profile, &credential, &session, None)?;
                Ok(session)
            }) {
            Ok(session) => authenticated_view(profile, credential.kind(), session, keyring),
            Err(error) => offline(error),
        },
        Ok(response) if response.status == 401 => {
            let revoked = if let Some(app) = app {
                crate::handle_revocation(app, state, profile, &credential)
            } else {
                match state.forget_credential(profile, Some(&credential)) {
                    Ok(ForgetOutcome::Removed(_)) => true,
                    Ok(ForgetOutcome::Changed) => false,
                    Err(_) => return failed_removal(),
                }
            };
            if !revoked {
                return offline(account_changed());
            }
            if state.removal_pending(profile, &credential) {
                return failed_removal();
            }
            let error = error_from_response(
                response.status,
                &response.body,
                response.request_id.as_deref(),
            );
            signed_out_view(Some(profile.clone()), Some(error), keyring)
        }
        Ok(response) => offline(error_from_response(
            response.status,
            &response.body,
            response.request_id.as_deref(),
        )),
        Err(error) => offline(error),
    }
}

/// Tauri command: read non-secret settings.
#[tauri::command]
pub fn settings_get(state: State<'_, BackendState>) -> Settings {
    state.settings()
}

/// Tauri command: validate, apply and persist a settings patch.
#[tauri::command]
pub fn settings_update(
    app: AppHandle,
    state: State<'_, BackendState>,
    patch: SettingsPatch,
) -> Result<Settings, ApiErrorPayload> {
    let _work = state.updates.begin_work()?;
    if let Some(enabled) = patch.autostart {
        use tauri_plugin_autostart::ManagerExt;
        let manager = app.autolaunch();
        let result = if enabled {
            manager.enable()
        } else {
            manager.disable()
        };
        result.map_err(|_| {
            ApiErrorPayload::new(
                "autostart_failed",
                "Autostart preference could not be updated.",
            )
        })?;
    }
    let updated = state
        .update_settings(|settings| settings.apply_patch(&patch))
        .map_err(|(code, message)| ApiErrorPayload::new(code, message))?;
    if patch.theme_appearance.is_some() || patch.theme_background.is_some() {
        crate::windows::apply_native_theme_all(&app, state.native_theme());
    }
    if patch.locale.is_some() {
        crate::tray::update_locale(&app, &updated.locale);
    }
    emit_event(&app, "atrium://settings-changed", updated.clone());
    Ok(updated)
}

/// Tauri command: list non-secret profiles and credential backend kind.
#[tauri::command]
pub fn profiles_list(state: State<'_, BackendState>) -> ProfilesView {
    profiles_view(&state)
}

/// Core profile save logic without a Tauri handle. A profile id is bound to one server origin:
/// changing `server_url` deletes the keyring credential and cancels active streams *before*
/// persisting the new origin, so an old PAT/session cookie can never be sent to the new origin.
pub fn save_profile(
    state: &BackendState,
    input: ProfileInput,
) -> Result<ProfileSaveOutcome, ApiErrorPayload> {
    let mut accounts = state.accounts()?;
    let existing = match input.id.as_deref() {
        Some(id) => Some(state.settings().profile(id).cloned().ok_or_else(|| {
            ApiErrorPayload::new("profile_not_found", "Server profile was not found.")
        })?),
        None => None,
    };
    let profile = match existing.as_ref() {
        Some(existing) => Profile::with_id(Some(&existing.id), &input.name, &input.server_url)?,
        None => Profile::new(&input.name, &input.server_url)?,
    };
    let identity_changed = existing.as_ref().is_some_and(|existing| {
        existing.id != profile.id || existing.server_url != profile.server_url
    });
    if identity_changed {
        // Fail closed if the keyring delete fails: abort before changing the origin while the old
        // credential is still bound to the old server URL.
        state.credentials().delete(&profile.id)?;
        accounts.invalidate(&profile.id);
        state.streams().cancel_profile(&profile.id);
    }
    state
        .update_settings(|settings| settings.upsert_profile(profile.clone()))
        .map_err(|(code, message)| ApiErrorPayload::new(code, message))?;
    Ok(ProfileSaveOutcome {
        view: profiles_view(state),
        authentication_invalidated: identity_changed,
        profile_id: profile.id,
    })
}

/// Tauri command: add or update a server profile. Editing a profile's server URL clears its
/// keyring credential and active streams and emits `atrium://auth-changed` so UI caches reset.
#[tauri::command]
pub fn profile_save(
    app: AppHandle,
    state: State<'_, BackendState>,
    input: ProfileInput,
) -> Result<ProfilesView, ApiErrorPayload> {
    let _work = state.updates.begin_work()?;
    let outcome = save_profile(&state, input)?;
    emit_event(&app, "atrium://profiles-changed", outcome.view.clone());
    if outcome.authentication_invalidated {
        emit_event(
            &app,
            "atrium://auth-changed",
            serde_json::json!({
                "profile_id": outcome.profile_id,
                "status": "signed_out",
                "reason": "server_url_changed"
            }),
        );
    }
    Ok(outcome.view)
}

/// Tauri command: remove a profile, its keyring credential and active streams.
#[tauri::command]
pub fn profile_remove(
    app: AppHandle,
    state: State<'_, BackendState>,
    profile_id: String,
) -> Result<ProfilesView, ApiErrorPayload> {
    let _work = state.updates.begin_work()?;
    let mut accounts = state.accounts()?;
    let existed = state.settings().profile(&profile_id).is_some();
    if !existed {
        return Err(ApiErrorPayload::new(
            "profile_not_found",
            "Server profile was not found.",
        ));
    }
    state.credentials().delete(&profile_id)?;
    accounts.invalidate(&profile_id);
    state.streams().cancel_profile(&profile_id);
    state
        .update_settings(|settings| {
            settings.remove_profile(&profile_id);
            Ok(())
        })
        .map_err(|(code, message)| ApiErrorPayload::new(code, message))?;
    let view = profiles_view(&state);
    drop(accounts);
    emit_event(&app, "atrium://profiles-changed", view.clone());
    emit_event(
        &app,
        "atrium://auth-changed",
        serde_json::json!({ "profile_id": profile_id }),
    );
    Ok(view)
}

/// Tauri command: switch the active profile (isolated credentials/caches, streams closed).
#[tauri::command]
pub fn profile_set_active(
    app: AppHandle,
    state: State<'_, BackendState>,
    profile_id: String,
) -> Result<ProfilesView, ApiErrorPayload> {
    let _work = state.updates.begin_work()?;
    let mut accounts = state.accounts()?;
    if state.settings().profile(&profile_id).is_none() {
        return Err(ApiErrorPayload::new(
            "profile_not_found",
            "Server profile was not found.",
        ));
    }
    state
        .update_settings(|settings| {
            settings.active_profile_id = Some(profile_id.clone());
            Ok(())
        })
        .map_err(|(code, message)| ApiErrorPayload::new(code, message))?;
    let view = profiles_view(&state);
    state.streams().cancel_all();
    accounts.switch_profile();
    drop(accounts);
    emit_event(
        &app,
        "atrium://auth-changed",
        serde_json::json!({ "profile_id": profile_id, "reason": "profile_switch" }),
    );
    Ok(view)
}

/// Tauri command: probe a server URL (`GET /health/live`) without saving it.
#[tauri::command]
pub async fn server_test(
    state: State<'_, BackendState>,
    server_url: String,
) -> Result<ConnectionTest, ApiErrorPayload> {
    let normalized = crate::security::normalize_server_url(&server_url)?;
    let response = check_health(state.api().http(), &normalized).await?;
    if response.status == 200 {
        Ok(ConnectionTest {
            ok: true,
            status: 200,
            server_url: normalized,
        })
    } else {
        Err(error_from_response(
            response.status,
            &response.body,
            response.request_id.as_deref(),
        ))
    }
}

/// Tauri command: current auth status for the active or selected profile.
#[tauri::command]
pub async fn auth_status(
    app: AppHandle,
    state: State<'_, BackendState>,
    profile_id: Option<String>,
) -> Result<AuthStatusView, ApiErrorPayload> {
    let keyring = state.credentials().kind().to_owned();
    let settings = state.settings();
    let profile = match profile_id.as_deref() {
        Some(id) => settings.profile(id).cloned(),
        None => settings.active_profile().cloned(),
    };
    let Some(profile) = profile else {
        return Ok(AuthStatusView {
            profile: None,
            status: "unconfigured".to_owned(),
            session: None,
            credential_kind: None,
            logout_ticket: None,
            error: None,
            keyring,
        });
    };
    Ok(compute_auth_status(Some(&app), &state, &profile).await)
}

/// Tauri command: sign in with a scoped PAT, validate it and store it in the OS keyring.
#[tauri::command]
pub async fn auth_login_pat<R: tauri::Runtime>(
    app: AppHandle<R>,
    state: State<'_, BackendState>,
    profile_id: String,
    server_url: String,
    token: String,
) -> Result<AuthStatusView, ApiErrorPayload> {
    let _work = state.updates.begin_work()?;
    let profile = login_profile(&state, &profile_id, &server_url)?;
    let login = state.begin_login(&profile)?;
    let (credential, body) =
        login_with_pat(state.api().http(), &profile.server_url, &token).await?;
    let session = parse_session_value(&body)?;
    state.bind_account(&profile, &credential, &session, Some(login))?;
    let view = authenticated_view(
        &profile,
        credential.kind(),
        session,
        state.credentials().kind().to_owned(),
    );
    emit_event(
        &app,
        "atrium://auth-changed",
        serde_json::json!({ "profile_id": profile.id, "status": "authenticated", "reason": "login" }),
    );
    Ok(view)
}

/// Tauri command: sign in with email + password (Rust performs the cookie/CSRF exchange).
#[tauri::command]
pub async fn auth_login_password<R: tauri::Runtime>(
    app: AppHandle<R>,
    state: State<'_, BackendState>,
    profile_id: String,
    server_url: String,
    email: String,
    password: String,
) -> Result<AuthStatusView, ApiErrorPayload> {
    let _work = state.updates.begin_work()?;
    let profile = login_profile(&state, &profile_id, &server_url)?;
    let login = state.begin_login(&profile)?;
    let (credential, body) =
        login_with_password(state.api().http(), &profile.server_url, &email, &password).await?;
    let session = parse_session_value(&body)?;
    state.bind_account(&profile, &credential, &session, Some(login))?;
    let view = authenticated_view(
        &profile,
        credential.kind(),
        session,
        state.credentials().kind().to_owned(),
    );
    emit_event(
        &app,
        "atrium://auth-changed",
        serde_json::json!({ "profile_id": profile.id, "status": "authenticated", "reason": "login" }),
    );
    Ok(view)
}

/// Tauri command: sign out. Deletes keyring credential, closes streams and clears UI caches via
/// auth-changed event. `revoke=true` additionally revokes the PAT/session server-side.
#[tauri::command]
pub async fn auth_logout<R: tauri::Runtime>(
    app: AppHandle<R>,
    state: State<'_, BackendState>,
    profile_id: Option<String>,
    owner: Option<AccountScope>,
    logout_ticket: Option<String>,
    revoke: bool,
) -> Result<AuthStatusView, ApiErrorPayload> {
    let _work = state.updates.begin_work()?;
    let keyring = state.credentials().kind().to_owned();
    let profile = match profile_id.as_deref() {
        Some(id) => state.settings().profile(id).cloned(),
        None => state.settings().active_profile().cloned(),
    };
    let Some(profile) = profile else {
        return Ok(AuthStatusView {
            profile: None,
            status: "unconfigured".to_owned(),
            session: None,
            credential_kind: None,
            logout_ticket: None,
            error: None,
            keyring,
        });
    };
    if revoke && owner.is_none() {
        return Err(account_changed());
    }
    let failure = |error: ApiErrorPayload| {
        if error.code != "account_changed" {
            emit_event(
                &app,
                "atrium://auth-changed",
                serde_json::json!({
                    "profile_id": profile.id, "server_url": profile.server_url,
                    "account_id": owner.as_ref().map(|o| &o.account_id), "reason":"logout_failed",
                }),
            );
        }
        error
    };
    let attempt = state
        .begin_logout(&profile, owner.as_ref(), logout_ticket.as_deref())
        .map_err(&failure)?;
    let confirmed = match (attempt.remote, attempt.credential.as_ref(), owner.as_ref()) {
        (true, Some(credential @ StoredCredential::Session { .. }), _) => {
            logout_session(state.api().http(), &profile.server_url, credential).await
        }
        (true, Some(credential @ StoredCredential::Pat { .. }), Some(owner)) if revoke => {
            match attempt.pat_id {
                Some(id) => {
                    revoke_pat(
                        state.api().http(),
                        &profile.server_url,
                        credential,
                        &owner.account_id,
                        id,
                    )
                    .await
                }
                None => false,
            }
        }
        _ => !revoke && !attempt.revocation_unconfirmed,
    };
    let account_id = match state.finish_logout(&profile, attempt.credential.as_ref(), !confirmed) {
        Ok(ForgetOutcome::Removed(id)) => id,
        Ok(ForgetOutcome::Changed) => return Err(account_changed()),
        Err(error) => return Err(failure(error)),
    };
    let error = (!confirmed).then(|| {
        ApiErrorPayload::new(
            "revocation_unconfirmed",
            "Signed out on this device. The server did not confirm revocation.",
        )
    });
    emit_event(
        &app,
        "atrium://auth-changed",
        serde_json::json!({
            "profile_id": profile.id, "status": "signed_out", "account_id": account_id,
            "server_url": profile.server_url, "reason": error.as_ref().map(|e| &e.code),
        }),
    );
    Ok(signed_out_view(Some(profile), error, keyring))
}

/// Tauri command: request a self-service password reset for the selected profile's server.
///
/// Unauthenticated endpoint: no stored credential, session cookie or CSRF header is attached.
#[tauri::command]
pub async fn auth_password_forgot(
    state: State<'_, BackendState>,
    profile_id: String,
    server_url: String,
    email: String,
) -> Result<PasswordForgotAccepted, ApiErrorPayload> {
    let _work = state.updates.begin_work()?;
    let profile = login_profile(&state, &profile_id, &server_url)?;
    request_password_reset(state.api().http(), &profile.server_url, &email).await
}

/// Tauri command: redeem a one-time password reset token for the selected profile's server.
///
/// Unauthenticated; the token and new password travel only in the JSON request body.
#[tauri::command]
pub async fn auth_password_reset(
    state: State<'_, BackendState>,
    profile_id: String,
    server_url: String,
    token: String,
    new_password: String,
) -> Result<PasswordResetCompleted, ApiErrorPayload> {
    let _work = state.updates.begin_work()?;
    let profile = login_profile(&state, &profile_id, &server_url)?;
    reset_password(
        state.api().http(),
        &profile.server_url,
        &token,
        &new_password,
    )
    .await
}

/// Tauri command: accept a one-time invite for the selected profile's server.
///
/// Unauthenticated; the invite token and chosen password travel only in the JSON request body.
#[tauri::command]
pub async fn auth_invite_accept(
    state: State<'_, BackendState>,
    profile_id: String,
    server_url: String,
    token: String,
    display_name: String,
    password: String,
) -> Result<InviteAccepted, ApiErrorPayload> {
    let _work = state.updates.begin_work()?;
    let profile = login_profile(&state, &profile_id, &server_url)?;
    accept_invite(
        state.api().http(),
        &profile.server_url,
        &token,
        &display_name,
        &password,
    )
    .await
}

/// Tauri command: authenticated REST proxy for the active/selected profile.
#[tauri::command]
pub async fn api_request<R: tauri::Runtime>(
    app: AppHandle<R>,
    state: State<'_, BackendState>,
    profile_id: Option<String>,
    owner: Option<AccountScope>,
    request: ProxyRequest,
) -> Result<ApiResponse, ApiErrorPayload> {
    let _work = match request.method.as_str() {
        "GET" | "HEAD" => None,
        _ => Some(state.updates.begin_work()?),
    };
    if matches!(request.path.as_str(), "/health/live" | "/health/ready") {
        let profile = resolve_profile(&state, profile_id.as_deref())?;
        return crate::api::execute_http(state.api().http(), &profile.server_url, None, &request)
            .await;
    }
    let owner = owner.ok_or_else(account_changed)?;
    if profile_id.as_ref() != Some(&owner.profile_id) {
        return Err(account_changed());
    }
    let (profile, credential) = state.authorize_account(&owner)?;
    let path = request.path.split('?').next().unwrap_or_default();
    let password_change = is_password_change_request(&request.method, &request.path);
    let session_response =
        matches!(path, "/api/v1/auth/session" | "/api/v1/auth/me") || password_change;
    if matches!(path, "/api/v1/auth/login" | "/api/v1/auth/logout")
        || (session_response && request.response_binary)
    {
        return Err(ApiErrorPayload::new(
            "invalid_path",
            "Use the native authentication commands.",
        ));
    }
    let (mut response, set_cookies) = execute_http_with_cookies(
        state.api().http(),
        &profile.server_url,
        Some(&credential),
        &request,
    )
    .await?;
    if should_revoke_on_unauthorized(response.status, &response.body) {
        if !crate::handle_revocation(&app, &state, &profile, &credential) {
            return Err(account_changed());
        }
        return Ok(response);
    }
    drop(state.recheck_account(&owner, &credential)?);
    if response.status == 200 && session_response {
        let session = parse_session_value(&response.body)?;
        if AccountScope::authenticated(&profile, &credential, &session)? != owner {
            return Err(ApiErrorPayload::new(
                "invalid_server_response",
                "The server returned a different account.",
            ));
        }
        response.body = session.to_string();
        if password_change {
            let rotated =
                rotated_session_credential(&set_cookies, &credential).ok_or_else(|| {
                    ApiErrorPayload::new(
                        "invalid_server_response",
                        "The server did not return a rotated session.",
                    )
                })?;
            state.rotate_credential(&owner, &credential, &rotated)?;
            emit_event(
                &app,
                "atrium://auth-changed",
                serde_json::json!({ "profile_id": profile.id, "status": "authenticated" }),
            );
        }
    }
    Ok(response)
}

/// Tauri command: validate a theme request and apply it natively to all windows.
#[tauri::command]
pub fn window_set_theme(
    app: AppHandle,
    state: State<'_, BackendState>,
    request: crate::security::NativeThemeRequest,
) -> Result<(), ApiErrorPayload> {
    let theme = crate::security::NativeTheme::from_request(&request)?;
    if let Some(theme_id) = request.theme_id.as_deref() {
        crate::security::validate_theme_preference(theme_id)?;
    }
    // Only native appearance/background are cached here; the theme preference id (built-in,
    // system or custom id owned by P6-03 sync) is persisted through `settings_update`.
    state
        .update_settings(|settings| {
            settings.theme_appearance = theme.appearance.as_str().to_owned();
            settings.theme_background = request.background.clone();
            Ok(())
        })
        .map_err(|(code, message)| ApiErrorPayload::new(code, message))?;
    crate::windows::apply_native_theme_all(&app, theme);
    Ok(())
}

/// Tauri command: open/focus a window by validated label.
///
/// Window creation is scheduled on the main thread instead of running inside the sync command.
/// Building a WebView2 window synchronously from the IPC handler can deadlock the main event loop
/// on Windows, which froze the whole app (every later invoke hung) when opening Design/Capture/
/// Brief from the Hub.
#[tauri::command]
pub async fn window_open(app: AppHandle, label: String) -> Result<(), ApiErrorPayload> {
    let label = WindowLabel::parse(&label)
        .ok_or_else(|| ApiErrorPayload::new("invalid_window", "Unknown window label."))?;
    let main_app = app.clone();
    app.run_on_main_thread(move || crate::open_window(&main_app, label))
        .map_err(|_| ApiErrorPayload::new("window_open_failed", "The window could not be opened."))
}

/// Tauri command: minimize/maximize/close a validated Atrium window label.
#[tauri::command]
pub fn window_control(
    app: AppHandle,
    action: String,
    label: String,
) -> Result<(), ApiErrorPayload> {
    let label = WindowLabel::parse(&label)
        .ok_or_else(|| ApiErrorPayload::new("invalid_window", "Unknown window label."))?;
    let window = app
        .get_webview_window(label.as_str())
        .ok_or_else(|| ApiErrorPayload::new("window_not_found", "The window is not open."))?;
    let result = match action.as_str() {
        "minimize" => window.minimize(),
        "maximize" => {
            if window.is_maximized().unwrap_or(false) {
                window.unmaximize()
            } else {
                window.maximize()
            }
        }
        "close" => window.close(),
        _ => {
            return Err(ApiErrorPayload::new(
                "invalid_action",
                "Window action is not allowed.",
            ));
        }
    };
    result.map_err(|_| ApiErrorPayload::new("window_action_failed", "The window action failed."))
}

/// Tauri command: validate a deep link and dispatch it (open/focus window + notify UI).
///
/// Like `window_open`, the native window work is scheduled on the main thread so the IPC command
/// returns immediately and cannot deadlock WebView2 window creation.
#[tauri::command]
pub async fn deep_link_open(
    app: AppHandle,
    raw: String,
) -> Result<DeepLinkAction, ApiErrorPayload> {
    let action = crate::deeplink::parse_deep_link(&raw)
        .map_err(|code| ApiErrorPayload::new(code, "Deep link is invalid."))?;
    let main_app = app.clone();
    let main_action = action.clone();
    app.run_on_main_thread(move || crate::handle_deep_link(&main_app, main_action))
        .map_err(|_| {
            ApiErrorPayload::new("window_open_failed", "The window could not be opened.")
        })?;
    Ok(action)
}

/// Tauri command: open an external http/https link in the system browser.
#[tauri::command]
pub fn external_open(url: String) -> Result<(), ApiErrorPayload> {
    let validated = crate::security::validate_external_url(&url)?;
    open::that_detached(validated).map_err(|_| {
        ApiErrorPayload::new(
            "external_open_failed",
            "The external link could not be opened.",
        )
    })?;
    Ok(())
}
