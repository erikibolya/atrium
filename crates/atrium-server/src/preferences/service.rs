//! PostgreSQL persistence and transactional audit for per-account preferences.
//!
//! Preferences are stored as one capped `jsonb` document per account in `account_preferences`.
//! Reads are pure (missing row returns defaults at revision `0`). Writes serialize on a
//! transaction-scoped advisory lock keyed by account id, enforce optimistic concurrency
//! (`expected_revision` and/or `If-Match`), upsert the document and record a `preferences.updated`
//! audit row in the same transaction. Audit metadata contains only bounded summaries (theme id,
//! locale, density, custom theme count and revision); custom theme content and credentials are
//! never written to audit or logs.

use atrium_contracts::preferences::{
    AccountPreferencesView, MAX_PREFERENCES_BYTES, PreferencesDocument, UpdatePreferencesRequest,
};
use sqlx::types::Json;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::access::Actor;
use crate::api::http::{
    audit_error, check_expected_revision, database_error, internal_error, timestamp_from_datetime,
};
use crate::audit::{AuditOutcome, AuditRecord, AuditRepository};
use crate::auth::RequestContext;
use crate::error::{ApiError, ApiResult};

/// Stored preferences read from PostgreSQL (or defaults at revision `0`).
#[derive(Debug, Clone)]
pub(crate) struct StoredPreferences {
    /// Validated preferences document.
    pub document: PreferencesDocument,
    /// Current revision (`0` when no row exists yet).
    pub revision: u64,
    /// Last saved timestamp (`None` for default rows).
    pub updated_at: Option<OffsetDateTime>,
}

impl StoredPreferences {
    /// Converts the stored state into the wire view.
    pub fn to_view(&self) -> ApiResult<AccountPreferencesView> {
        let updated_at = self.updated_at.map(timestamp_from_datetime).transpose()?;
        Ok(AccountPreferencesView::from_document(
            self.revision,
            updated_at,
            self.document.clone(),
        ))
    }
}

/// Loads one account's preferences; a missing row returns the default document at revision `0`.
///
/// # Errors
///
/// Returns a redacted internal error when the database fails or the stored document is corrupt.
pub(crate) async fn load_preferences(
    pool: &PgPool,
    account_id: Uuid,
) -> ApiResult<StoredPreferences> {
    let row = sqlx::query(
        "SELECT preferences, revision, updated_at FROM account_preferences WHERE account_id = $1",
    )
    .bind(account_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(StoredPreferences {
            document: PreferencesDocument::defaults(),
            revision: 0,
            updated_at: None,
        });
    };
    let stored: Json<serde_json::Value> = row
        .try_get("preferences")
        .map_err(|error| internal_error("preferences row decode failed", &error))?;
    let document: PreferencesDocument = serde_json::from_value(stored.0)
        .map_err(|error| internal_error("stored preferences document is invalid", &error))?;
    let revision_raw: i64 = row
        .try_get("revision")
        .map_err(|error| internal_error("preferences revision decode failed", &error))?;
    let revision = u64::try_from(revision_raw)
        .map_err(|error| internal_error("preferences revision out of range", &error))?;
    let updated_at: OffsetDateTime = row
        .try_get("updated_at")
        .map_err(|error| internal_error("preferences updated_at decode failed", &error))?;
    Ok(StoredPreferences {
        document,
        revision,
        updated_at: Some(updated_at),
    })
}

/// Persists a validated full-replacement update, checking optimistic concurrency, and records an
/// audit row in the same transaction.
///
/// # Errors
///
/// Returns `409 revision_conflict` with `details.revision` on a stale revision, a payload error
/// when the serialized document exceeds the contract cap, or a redacted internal error.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) async fn save_preferences(
    pool: &PgPool,
    actor: &Actor<'_>,
    context: &RequestContext,
    request: &UpdatePreferencesRequest,
    if_match: Option<u64>,
    now: OffsetDateTime,
) -> ApiResult<StoredPreferences> {
    let account_id = actor.account_id;
    let mut tx = pool.begin().await.map_err(|error| database_error(&error))?;
    // Serialize concurrent writers per account even before the first row exists.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(account_id.to_string())
        .execute(&mut *tx)
        .await
        .map_err(|error| database_error(&error))?;

    let current_revision: Option<i64> = sqlx::query_scalar(
        "SELECT revision FROM account_preferences WHERE account_id = $1 FOR UPDATE",
    )
    .bind(account_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| database_error(&error))?;
    let current_revision = current_revision
        .map(u64::try_from)
        .transpose()
        .map_err(|error| internal_error("preferences revision out of range", &error))?
        .unwrap_or(0);
    check_expected_revision(request.expected_revision, if_match, current_revision)?;

    let document = request.document();
    let stored = serde_json::to_value(&document)
        .map_err(|error| internal_error("preferences serialization failed", &error))?;
    let serialized_bytes = serde_json::to_vec(&document)
        .map_err(|error| internal_error("preferences serialization failed", &error))?;
    if serialized_bytes.len() > MAX_PREFERENCES_BYTES {
        return Err(ApiError::new(
            crate::error::ErrorCode::PayloadTooLarge,
            "Preferences payload is too large.",
        )
        .with_details(serde_json::json!({ "max_bytes": MAX_PREFERENCES_BYTES })));
    }

    let row = sqlx::query(
        "INSERT INTO account_preferences \
            (account_id, schema_version, theme_schema_version, preferences, revision, updated_at) \
         VALUES ($1, 1, 1, $2, 1, $3) \
         ON CONFLICT (account_id) DO UPDATE SET \
            schema_version = 1, \
            theme_schema_version = 1, \
            preferences = EXCLUDED.preferences, \
            revision = account_preferences.revision + 1, \
            updated_at = EXCLUDED.updated_at \
         RETURNING revision, updated_at",
    )
    .bind(account_id)
    .bind(Json(&stored))
    .bind(now)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| database_error(&error))?;
    let revision_raw: i64 = row
        .try_get("revision")
        .map_err(|error| internal_error("preferences revision decode failed", &error))?;
    let revision = u64::try_from(revision_raw)
        .map_err(|error| internal_error("preferences revision out of range", &error))?;
    let updated_at: OffsetDateTime = row
        .try_get("updated_at")
        .map_err(|error| internal_error("preferences updated_at decode failed", &error))?;

    // Additive open-string audit action; metadata intentionally excludes custom theme bodies.
    let summary = serde_json::json!({
        "schema_version": document.schema_version,
        "theme_id": document.theme_id,
        "accent_override_set": document.accent_override.is_some(),
        "density": document.density.as_str(),
        "locale": document.locale.as_str(),
        "custom_theme_count": document.custom_themes.len(),
        "revision": revision,
    });
    let mut record = AuditRecord::custom(actor.audit_actor(), "preferences.updated")
        .with_outcome(AuditOutcome::Success)
        .with_target_ref("account_preferences", account_id)
        .with_metadata(summary.clone())
        .with_request_id(context.request_id);
    if let Some(ip_address) = context.ip_address.as_deref() {
        record = record.with_ip_address(ip_address);
    }
    if let Some(user_agent) = context.user_agent.as_deref() {
        record = record.with_user_agent(user_agent);
    }
    AuditRepository::record_in_tx(&mut tx, &record)
        .await
        .map_err(|error| audit_error(&error))?;

    // Additive open-string account-stream event (`preferences.updated`, stream account:<id>);
    // payload carries only bounded summary fields and never custom theme contents or secrets.
    let event_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO events (event_id, type, schema_version, project_id, task_id, run_id, \
         worker_id, command_id, worker_seq, stream_id, actor_type, actor_id, resource_kind, \
         resource_id, resource_revision, payload, dedupe_key, occurred_at) \
         VALUES ($1, 'preferences.updated', 1, NULL, NULL, NULL, NULL, NULL, NULL, $2, \
         'user', $3, 'account_preferences', $4, $5, $6, NULL, $7)",
    )
    .bind(event_id)
    .bind(format!("account:{account_id}"))
    .bind(account_id.to_string())
    .bind(account_id.to_string())
    .bind(i64::try_from(revision).map_err(|_| ApiError::internal_error())?)
    .bind(Json(&summary))
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|error| database_error(&error))?;

    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(StoredPreferences {
        document,
        revision,
        updated_at: Some(updated_at),
    })
}
