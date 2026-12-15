//! Append-only audit log repository, action catalog, read queries and log redaction helpers.
//!
//! This module owns the `audit_events` persistence path introduced by P1-01 and the P1-08 action
//! catalog. P1-02..P1-05 handlers record security events through [`AuditRepository`]:
//!
//! - use [`AuditRepository::record_in_tx`] alongside a domain mutation so audit and state commit
//!   or roll back together;
//! - use [`AuditRepository::record`] for standalone events such as failed logins or rate limits;
//! - put only non-secret context in metadata (ids, prefixes, reason codes); metadata, action,
//!   target kind, IP address and user agent are still passed through `atrium-core` redaction before
//!   insert, and the database triggers reject `UPDATE`, `DELETE` and `TRUNCATE`.
//!
//! Route wiring for the P1-08 owner/admin read API (`GET /api/v1/audit-events`): after the P1-02
//! auth extractor and P1-04 `AccessPolicy` exist, the handler must require an authenticated
//! session or PAT principal with global role `owner` or `admin` (agent tokens denied), parse the
//! P1-07 `AuditEventListQuery` (including its opaque cursor), call [`AuditRepository::list`] with
//! the matching [`AuditQuery`] filters, and serialize the redacted [`AuditEventRow`] values
//! through the P1-07 `AuditEventView`/`AuditEventPage` DTOs. The repository itself is deliberately
//! authorization-agnostic and returns only redacted rows.

pub mod actions;
pub mod logging;
pub mod model;
pub mod query;
pub mod repository;

pub use actions::AuditAction;
pub use logging::{
    MAX_LOG_FIELD_CHARS, log_redaction_config, redact_log_field, redact_log_message,
};
pub use model::{AuditActor, AuditActorType, AuditOutcome, AuditRecord, AuditTarget};
pub use query::{AuditEventRow, AuditPage, AuditQuery, DEFAULT_AUDIT_LIMIT, MAX_AUDIT_LIMIT};
pub use repository::{
    AuditError, AuditRepository, MAX_ACTION_CHARS, MAX_IP_ADDRESS_CHARS, MAX_TARGET_TYPE_CHARS,
    MAX_USER_AGENT_CHARS,
};
