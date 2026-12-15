//! P1-08 pure tests: audit action catalog, record builders, read-model serialization and
//! redacted structured logging. These tests do not require a database.

use std::collections::BTreeSet;
use std::io::Write;
use std::sync::{Arc, Mutex};

use atrium_core::redaction::REDACTED;
use atrium_server::audit::{
    AuditAction, AuditActor, AuditActorType, AuditEventRow, AuditOutcome, AuditQuery, AuditRecord,
    AuditTarget, MAX_LOG_FIELD_CHARS, redact_log_field, redact_log_message,
};
use serde_json::{Value, json};
use time::{Date, Month, PrimitiveDateTime, Time};
use tracing_subscriber::fmt::MakeWriter;
use uuid::Uuid;

#[test]
fn action_catalog_covers_required_p1_events_and_round_trips() {
    let required = [
        "auth.login.succeeded",
        "auth.login.failed",
        "auth.logout",
        "auth.password_changed",
        "auth.csrf_rejected",
        "auth.rate_limited",
        "account.created",
        "account.updated",
        "account.disabled",
        "account.enabled",
        "invite.created",
        "invite.accepted",
        "invite.revoked",
        "password_reset.requested",
        "password_reset.completed",
        "project.created",
        "project.updated",
        "project.archived",
        "membership.added",
        "membership.changed",
        "membership.removed",
        "role.created",
        "role.updated",
        "role.disabled",
        "agent.created",
        "agent.updated",
        "agent.disabled",
        "token.created",
        "token.rotated",
        "token.revoked",
        "token.auth_failed",
        "agent_token.route_denied",
    ];
    let catalog: BTreeSet<&str> = AuditAction::ALL
        .iter()
        .map(|action| action.as_str())
        .collect();
    assert_eq!(
        catalog.len(),
        AuditAction::ALL.len(),
        "action keys are unique"
    );
    for action in required {
        assert!(catalog.contains(action), "missing catalog action {action}");
        let parsed = AuditAction::parse(action).expect("required action parses");
        assert_eq!(parsed.as_str(), action);
        assert_eq!(parsed.to_string(), action);
    }
    for action in AuditAction::ALL {
        let parsed = AuditAction::parse(action.as_str()).expect("catalog action parses");
        assert_eq!(parsed, *action);
        assert!(!action.as_str().contains(char::is_whitespace));
    }
    assert!(AuditAction::parse("custom.future.action").is_none());
}

#[test]
fn actor_outcome_target_and_record_builders_set_typed_fields() {
    let account_id = Uuid::now_v7();
    let token_id = Uuid::now_v7();
    let project_id = Uuid::now_v7();
    let request_id = Uuid::now_v7();

    let user = AuditActor::user(account_id).with_token_id(token_id);
    assert_eq!(user.actor_type(), AuditActorType::User);
    assert_eq!(user.actor_id(), Some(account_id));
    assert_eq!(user.account_id(), Some(account_id));
    assert_eq!(user.token_id(), Some(token_id));

    let agent = AuditActor::agent_token(token_id);
    assert_eq!(agent.actor_type(), AuditActorType::Agent);
    assert_eq!(agent.actor_id(), None);
    assert_eq!(agent.token_id(), Some(token_id));

    assert_eq!(AuditActor::agent(account_id).actor_id(), Some(account_id));
    assert_eq!(AuditActor::worker(account_id).actor_id(), Some(account_id));
    assert_eq!(AuditActor::system().actor_type(), AuditActorType::System);
    assert_eq!(
        AuditActor::anonymous().actor_type(),
        AuditActorType::Anonymous
    );

    for (actor_type, expected) in [
        (AuditActorType::User, "user"),
        (AuditActorType::Agent, "agent"),
        (AuditActorType::Worker, "worker"),
        (AuditActorType::System, "system"),
        (AuditActorType::Anonymous, "anonymous"),
    ] {
        assert_eq!(actor_type.as_str(), expected);
        assert_eq!(actor_type.to_string(), expected);
        assert_eq!(AuditActorType::parse(expected), Some(actor_type));
    }
    for (outcome, expected) in [
        (AuditOutcome::Success, "success"),
        (AuditOutcome::Failure, "failure"),
        (AuditOutcome::Denied, "denied"),
    ] {
        assert_eq!(outcome.as_str(), expected);
        assert_eq!(outcome.to_string(), expected);
        assert_eq!(AuditOutcome::parse(expected), Some(outcome));
    }
    assert!(AuditActorType::parse("unknown").is_none());
    assert!(AuditOutcome::parse("unknown").is_none());

    let target = AuditTarget::new("token", token_id);
    assert_eq!(target.target_type(), "token");
    assert_eq!(target.target_id(), token_id);

    let record = AuditRecord::new(user, AuditAction::TokenCreated)
        .with_outcome(AuditOutcome::Denied)
        .with_project_id(project_id)
        .with_target(target)
        .with_request_id(request_id)
        .with_metadata_field("safe", "visible")
        .with_details(json!({"reason": "test"}))
        .with_ip_address("203.0.113.10")
        .with_user_agent("AtriumTest/1.0");

    assert_eq!(record.actor().actor_type(), AuditActorType::User);
    assert_eq!(record.action(), "token.created");
    assert_eq!(record.outcome(), AuditOutcome::Denied);
    assert_eq!(record.project_id(), Some(project_id));
    assert_eq!(record.request_id(), Some(request_id));
    assert_eq!(record.target().map(AuditTarget::target_type), Some("token"));
    assert_eq!(record.metadata()["safe"], "visible");
    assert_eq!(record.metadata()["details"]["reason"], "test");
    assert_eq!(record.ip_address(), Some("203.0.113.10"));
    assert_eq!(record.user_agent(), Some("AtriumTest/1.0"));

    let custom = AuditRecord::custom(AuditActor::system(), "future.action")
        .with_target_ref("worker", account_id)
        .with_metadata_field("count", 3);
    assert_eq!(custom.action(), "future.action");
    assert_eq!(
        custom.target().map(AuditTarget::target_type),
        Some("worker")
    );
    assert_eq!(custom.metadata()["count"], 3);
}

#[test]
fn record_debug_output_redacts_metadata_and_client_fields() {
    let account_id = Uuid::now_v7();
    let record = AuditRecord::new(AuditActor::user(account_id), AuditAction::AuthLoginFailed)
        .with_outcome(AuditOutcome::Failure)
        .with_metadata(json!({
            "password": "TEST_DebugPassword",
            "note": "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz"
        }))
        .with_ip_address("203.0.113.9 password=TEST_DebugIp")
        .with_user_agent("Bearer TEST_DebugBearer");
    let debug = format!("{record:?}");
    for secret in [
        "TEST_DebugPassword",
        "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz",
        "TEST_DebugIp",
        "TEST_DebugBearer",
    ] {
        assert!(!debug.contains(secret), "debug leaked {secret}: {debug}");
    }
    assert!(debug.contains("<redacted>"));
}

#[test]
fn audit_query_defaults_are_empty_and_serialized_read_model_is_stable() {
    let query = AuditQuery::new();
    assert_eq!(query, AuditQuery::default());
    assert_eq!(query.limit, None);
    assert_eq!(query.before_seq, None);
    assert!(query.project_id.is_none());

    let id = Uuid::parse_str("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01").expect("uuid");
    let account_id = Uuid::parse_str("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02").expect("uuid");
    let created_at = PrimitiveDateTime::new(
        Date::from_calendar_date(2026, Month::December, 15).expect("date"),
        Time::from_hms_milli(12, 34, 56, 789).expect("time"),
    )
    .assume_utc();
    let row = AuditEventRow {
        id,
        seq: 42,
        actor_type: AuditActorType::User,
        actor_id: Some(account_id),
        actor_account_id: Some(account_id),
        actor_token_id: None,
        project_id: None,
        action: "token.created".to_owned(),
        target_type: Some("token".to_owned()),
        target_id: Some(id),
        outcome: AuditOutcome::Success,
        request_id: None,
        metadata: json!({"token_id": id.to_string(), "password": REDACTED}),
        ip_address: Some("203.0.113.10".to_owned()),
        user_agent: Some("AtriumTest/1.0".to_owned()),
        created_at,
    };
    let value: Value = serde_json::to_value(&row).expect("serialize row");
    assert_eq!(value["id"], id.to_string());
    assert_eq!(value["seq"], 42);
    assert_eq!(value["actor_type"], "user");
    assert_eq!(value["actor_id"], account_id.to_string());
    assert_eq!(value["action"], "token.created");
    assert_eq!(value["target_type"], "token");
    assert_eq!(value["outcome"], "success");
    assert_eq!(value["created_at"], "2026-12-15T12:34:56.789Z");
    assert_eq!(value["metadata"]["password"], REDACTED);
    assert!(value.get("ip_address").is_some());
    assert!(value.get("user_agent").is_some());
}

#[derive(Clone, Default)]
struct CaptureWriter {
    buffer: Arc<Mutex<Vec<u8>>>,
}

impl<'a> MakeWriter<'a> for CaptureWriter {
    type Writer = CaptureHandle;

    fn make_writer(&'a self) -> Self::Writer {
        CaptureHandle(Arc::clone(&self.buffer))
    }
}

struct CaptureHandle(Arc<Mutex<Vec<u8>>>);

impl Write for CaptureHandle {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .expect("capture buffer lock")
            .extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn log_helpers_redact_sensitive_fields_and_messages() {
    let message = redact_log_message(
        "login failed for alice@example.test password=TEST_LogPassword Bearer TEST_LogBearer atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz",
    );
    assert!(!message.contains("TEST_LogPassword"));
    assert!(!message.contains("TEST_LogBearer"));
    assert!(!message.contains("atr_pat_TEST_"));
    assert!(message.contains("alice@example.test"));
    assert!(message.contains(REDACTED));

    assert_eq!(redact_log_field("password", "plain-value"), REDACTED);
    assert_eq!(
        redact_log_field("Authorization", "Bearer TEST_Header"),
        REDACTED
    );
    assert_eq!(
        redact_log_field("email", "alice@example.test"),
        "alice@example.test"
    );
    let note = redact_log_field("note", "token=TEST_NoteToken");
    assert!(!note.contains("TEST_NoteToken"));

    let long = format!(
        "token atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz {}",
        "x".repeat(MAX_LOG_FIELD_CHARS + 500)
    );
    let bounded = redact_log_message(&long);
    assert!(bounded.chars().count() <= MAX_LOG_FIELD_CHARS);
    assert!(!bounded.contains("atr_pat_TEST_"));
}

#[test]
fn structured_tracing_log_capture_contains_no_secrets() {
    let writer = CaptureWriter::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(writer.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        tracing::warn!(
            email = "alice@example.test",
            reason = %redact_log_message("login failed password=TEST_TracePassword"),
            password = %redact_log_field("password", "TEST_TracePlain"),
            "login failure"
        );
    });
    let bytes = writer.buffer.lock().expect("capture buffer lock").clone();
    let output = String::from_utf8(bytes).expect("UTF-8 log output");
    assert!(output.contains("login failure"));
    assert!(output.contains("alice@example.test"));
    assert!(output.contains(REDACTED));
    assert!(!output.contains("TEST_TracePassword"));
    assert!(!output.contains("TEST_TracePlain"));
}
