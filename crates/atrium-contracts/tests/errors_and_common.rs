//! Error envelope, validation issue, ID/timestamp and pagination contract tests.

mod common;

use atrium_contracts::Validate;
use atrium_contracts::auth::LoginRequest;
use atrium_contracts::common::{CursorPage, PageQuery, SnapshotEnvelope, TokenUsage, weak_etag};
use atrium_contracts::errors::{ApiErrorBody, ApiErrorEnvelope, ErrorCode, ErrorDetails};
use atrium_contracts::ids::{ProjectId, RequestId, Sha256Hash, WireIdError, is_canonical_uuid_v7};
use atrium_contracts::time::{Timestamp, TimestampError};
use atrium_contracts::validation::{ValidationIssue, ValidationLocation, sort_issues};
use common::*;
use serde_json::{Value, json};

#[test]
fn error_validation_failed_golden_fixture() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/error_validation_failed.json")).unwrap();
    let envelope: ApiErrorEnvelope = serde_json::from_value(fixture.clone()).unwrap();
    assert_eq!(envelope.error.code, ErrorCode::ValidationFailed);
    assert_eq!(envelope.http_status(), 422);
    assert!(!envelope.error.retryable);
    assert_eq!(envelope.error.message, "Request validation failed.");
    assert_eq!(
        envelope
            .error
            .details
            .as_ref()
            .unwrap()
            .issues
            .as_ref()
            .unwrap()[0]
            .code,
        "too_long"
    );
    assert_eq!(serde_json::to_value(&envelope).unwrap(), fixture);

    let constructed = ApiErrorEnvelope::validation_failed(
        id::<RequestId>(REQUEST_ID),
        vec![ValidationIssue::body(
            "/title",
            "too_long",
            "Must be at most 200 characters.",
        )],
    );
    assert_eq!(serde_json::to_value(&constructed).unwrap(), fixture);
}

#[test]
fn error_code_status_and_retryable_registry() {
    let expected = [
        (
            ErrorCode::MalformedRequest,
            "malformed_request",
            Some(400),
            false,
        ),
        (
            ErrorCode::ValidationFailed,
            "validation_failed",
            Some(422),
            false,
        ),
        (ErrorCode::InvalidCursor, "invalid_cursor", Some(400), false),
        (ErrorCode::NotFound, "not_found", Some(404), false),
        (ErrorCode::AuthRequired, "auth_required", Some(401), false),
        (
            ErrorCode::InvalidCredentials,
            "invalid_credentials",
            Some(401),
            false,
        ),
        (
            ErrorCode::SessionExpired,
            "session_expired",
            Some(401),
            false,
        ),
        (ErrorCode::InvalidToken, "invalid_token", Some(401), false),
        (ErrorCode::CsrfFailed, "csrf_failed", Some(403), false),
        (ErrorCode::Forbidden, "forbidden", Some(403), false),
        (
            ErrorCode::InsufficientScope,
            "insufficient_scope",
            Some(403),
            false,
        ),
        (
            ErrorCode::RevisionConflict,
            "revision_conflict",
            Some(409),
            false,
        ),
        (
            ErrorCode::IdempotencyConflict,
            "idempotency_conflict",
            Some(409),
            false,
        ),
        (ErrorCode::LeaseLost, "lease_lost", Some(409), false),
        (ErrorCode::Conflict, "conflict", Some(409), false),
        (
            ErrorCode::PayloadTooLarge,
            "payload_too_large",
            Some(413),
            false,
        ),
        (
            ErrorCode::UnsupportedMediaType,
            "unsupported_media_type",
            Some(415),
            false,
        ),
        (ErrorCode::RateLimited, "rate_limited", Some(429), true),
        (
            ErrorCode::ProtocolUnsupported,
            "protocol_unsupported",
            Some(426),
            false,
        ),
        (ErrorCode::InternalError, "internal_error", Some(500), false),
        (
            ErrorCode::DependencyUnavailable,
            "dependency_unavailable",
            Some(503),
            true,
        ),
    ];
    assert_eq!(ErrorCode::KNOWN.len(), expected.len());
    for (code, wire, status, retryable) in expected {
        assert_eq!(code.as_str(), wire);
        assert_eq!(ErrorCode::from_wire(wire), code);
        assert_eq!(code.known_http_status(), status);
        assert_eq!(code.http_status(), status.unwrap());
        assert_eq!(code.default_retryable(), retryable, "{wire}");
        assert!(ErrorCode::KNOWN.contains(&code));
        let json_value = serde_json::to_value(&code).unwrap();
        assert_eq!(json_value, Value::String(wire.to_owned()));
        let parsed: ErrorCode = serde_json::from_value(json_value).unwrap();
        assert_eq!(parsed, code);
    }
}

#[test]
fn unknown_error_code_is_preserved_and_falls_back() {
    let code: ErrorCode = serde_json::from_value(json!("future_rate_limit")).unwrap();
    assert_eq!(code, ErrorCode::Unknown("future_rate_limit".to_owned()));
    assert!(!code.is_known());
    assert_eq!(code.known_http_status(), None);
    assert_eq!(code.http_status(), 500);
    assert_eq!(code.as_str(), "future_rate_limit");
    assert_eq!(
        serde_json::to_value(&code).unwrap(),
        json!("future_rate_limit")
    );
    assert_eq!(ErrorCode::from_str("future_rate_limit").unwrap(), code);
}

use std::str::FromStr;

#[test]
fn error_envelope_details_and_helpers() {
    let request_id = id::<RequestId>(REQUEST_ID);

    let limited = ApiErrorEnvelope::rate_limited(request_id.clone(), 1500);
    assert_eq!(limited.http_status(), 429);
    assert!(limited.error.retryable);
    assert_eq!(
        limited.error.details.as_ref().unwrap().retry_after_ms,
        Some(1500)
    );
    let value = serde_json::to_value(&limited).unwrap();
    assert_eq!(value["error"]["code"], "rate_limited");
    assert_eq!(value["error"]["retryable"], true);
    assert_eq!(value["error"]["details"]["retry_after_ms"], 1500);

    let large = ApiErrorEnvelope::payload_too_large(request_id.clone(), 25 * 1024 * 1024);
    assert_eq!(large.http_status(), 413);
    assert_eq!(
        large.error.details.as_ref().unwrap().max_bytes,
        Some(25 * 1024 * 1024)
    );

    let conflict = ApiErrorEnvelope::revision_conflict(request_id.clone(), 7);
    assert_eq!(conflict.http_status(), 409);
    assert_eq!(conflict.error.code, ErrorCode::RevisionConflict);
    assert_eq!(conflict.error.details.as_ref().unwrap().revision, Some(7));

    let not_found = ApiErrorEnvelope::not_found(request_id.clone());
    assert_eq!(not_found.http_status(), 404);
    assert_eq!(not_found.error.message, "Resource not found.");
    assert!(not_found.error.details.is_none());

    let malformed = ApiErrorEnvelope::malformed_request(
        request_id.clone(),
        vec![ValidationIssue::body(
            "/extra",
            "unknown_field",
            "Unknown field.",
        )],
    );
    assert_eq!(malformed.http_status(), 400);
    assert_eq!(
        malformed
            .error
            .details
            .as_ref()
            .unwrap()
            .issues
            .as_ref()
            .unwrap()[0]
            .location,
        ValidationLocation::Body
    );

    let envelope = ApiErrorEnvelope::new(ErrorCode::Forbidden, "Not allowed.", request_id)
        .with_retryable(true)
        .with_details(ErrorDetails {
            issues: None,
            retry_after_ms: None,
            max_bytes: None,
            revision: Some(3),
        });
    assert!(envelope.error.retryable);
    let value = serde_json::to_value(&envelope).unwrap();
    assert_eq!(value["error"]["details"]["revision"], 3);
    assert!(value["error"]["details"].get("issues").is_none());
}

#[test]
fn error_envelope_tolerates_unknown_fields_and_rejects_bad_request_id() {
    let value = json!({
        "error": {
            "code": "not_found",
            "message": "Resource not found.",
            "request_id": REQUEST_ID,
            "retryable": false,
            "future_field": true
        },
        "trace": "ignored"
    });
    let parsed: ApiErrorEnvelope = serde_json::from_value(value).unwrap();
    assert_eq!(parsed.error.code, ErrorCode::NotFound);

    let bad = json!({
        "error": {
            "code": "not_found",
            "message": "Resource not found.",
            "request_id": "bad id with spaces",
            "retryable": false
        }
    });
    assert!(serde_json::from_value::<ApiErrorEnvelope>(bad).is_err());

    let body = ApiErrorBody {
        code: ErrorCode::AuthRequired,
        message: "Authentication required.".to_owned(),
        request_id: id(REQUEST_ID),
        retryable: false,
        details: None,
    };
    let value = serde_json::to_value(&body).unwrap();
    assert_eq!(
        value.as_object().unwrap().keys().collect::<Vec<_>>(),
        vec!["code", "message", "request_id", "retryable"]
    );
}

#[test]
fn validation_issue_sorting_is_deterministic() {
    let mut issues = vec![
        ValidationIssue::query("/limit", "out_of_range", "Must be between 1 and 200."),
        ValidationIssue::body("/z", "too_long", "Too long."),
        ValidationIssue::body("/a", "required", "Required."),
        ValidationIssue::new(
            ValidationLocation::Header,
            "/X-CSRF-Token",
            "required",
            "Required.",
        ),
        ValidationIssue::path("/project_id", "invalid_format", "Bad id."),
        ValidationIssue::body("/a", "invalid_format", "Bad."),
        ValidationIssue::body("/a", "required", "Required."),
    ];
    sort_issues(&mut issues);
    let keys: Vec<(ValidationLocation, &str, &str)> = issues
        .iter()
        .map(|issue| (issue.location, issue.path.as_str(), issue.code.as_str()))
        .collect();
    assert_eq!(
        keys,
        vec![
            (ValidationLocation::Body, "/a", "invalid_format"),
            (ValidationLocation::Body, "/a", "required"),
            (ValidationLocation::Body, "/z", "too_long"),
            (ValidationLocation::Query, "/limit", "out_of_range"),
            (ValidationLocation::Path, "/project_id", "invalid_format"),
            (ValidationLocation::Header, "/X-CSRF-Token", "required"),
        ]
    );
    assert_eq!(ValidationLocation::Body.as_str(), "body");
    assert_eq!(
        serde_json::to_value(ValidationLocation::Header).unwrap(),
        "header"
    );
}

#[test]
fn request_id_validation() {
    assert_eq!(RequestId::parse(REQUEST_ID).unwrap().as_str(), REQUEST_ID);
    assert_eq!(
        RequestId::parse("req:123_abc-XYZ").unwrap().as_str(),
        "req:123_abc-XYZ"
    );
    assert_eq!(
        RequestId::parse("").unwrap_err(),
        WireIdError::InvalidRequestId
    );
    assert_eq!(
        RequestId::parse("has space").unwrap_err(),
        WireIdError::InvalidRequestId
    );
    assert_eq!(
        RequestId::parse(&"a".repeat(129)).unwrap_err(),
        WireIdError::InvalidRequestId
    );
    let generated = RequestId::from_uuid(id::<ProjectId>(PROJECT_ID).as_uuid());
    assert_eq!(generated.as_str(), PROJECT_ID);
    assert_eq!(generated.to_string(), PROJECT_ID);
    let json_value = serde_json::to_string(&generated).unwrap();
    assert_eq!(json_value, format!("\"{PROJECT_ID}\""));
}

#[test]
fn uuid_v7_identifiers_are_strict() {
    assert!(is_canonical_uuid_v7(PROJECT_ID));
    let project: ProjectId = PROJECT_ID.parse().unwrap();
    assert_eq!(project.to_string(), PROJECT_ID);
    assert_eq!(
        serde_json::to_string(&project).unwrap(),
        format!("\"{PROJECT_ID}\"")
    );
    assert_eq!(
        serde_json::from_str::<ProjectId>(&format!("\"{PROJECT_ID}\"")).unwrap(),
        project
    );
    assert_eq!(
        PROJECT_ID.parse::<ProjectId>().unwrap().to_string(),
        PROJECT_ID
    );

    for bad in [
        PROJECT_ID.to_uppercase().as_str(),
        "0193b7a25c1e7f309a442b8f1c6d9e00",
        "0193b7a2-5c1e-4f30-9a44-2b8f1c6d9e00",
        "0193b7a2-5c1e-7f30-ca44-2b8f1c6d9e00",
        "00000000-0000-0000-0000-000000000000",
        "{0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00}",
    ] {
        assert!(!is_canonical_uuid_v7(bad), "{bad}");
        assert!(bad.parse::<ProjectId>().is_err(), "{bad}");
        assert!(
            serde_json::from_value::<ProjectId>(Value::String(bad.to_owned())).is_err(),
            "{bad}"
        );
    }

    let core_project: atrium_core::ProjectId = project.into();
    assert_eq!(ProjectId::from(core_project), project);
    let core_task: atrium_core::TaskId = id::<atrium_contracts::TaskId>(TASK_ID).into();
    assert_eq!(
        atrium_contracts::TaskId::from(core_task).to_string(),
        TASK_ID
    );
    let core_run: atrium_core::RunId = id::<atrium_contracts::RunId>(RUN_ID).into();
    assert_eq!(atrium_contracts::RunId::from(core_run).to_string(), RUN_ID);
}

#[test]
fn sha256_hash_validation() {
    let hash_value = hash(HASH);
    assert_eq!(hash_value.as_str(), HASH);
    assert_eq!(hash_value.hex().len(), 64);
    assert_eq!(hash_value.to_string(), HASH);
    assert_eq!(
        serde_json::to_string(&hash_value).unwrap(),
        format!("\"{HASH}\"")
    );
    for bad in [
        "sha256:short",
        "sha256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "sha256:zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
    ] {
        assert_eq!(
            bad.parse::<Sha256Hash>().unwrap_err(),
            WireIdError::InvalidSha256,
            "{bad}"
        );
    }
}

#[test]
fn timestamps_are_strict_rfc3339_utc_millis() {
    let timestamp = ts(CREATED_AT);
    assert_eq!(timestamp.as_rfc3339(), CREATED_AT);
    assert_eq!(
        serde_json::to_string(&timestamp).unwrap(),
        format!("\"{CREATED_AT}\"")
    );
    assert_eq!(
        serde_json::from_str::<Timestamp>(&format!("\"{CREATED_AT}\"")).unwrap(),
        timestamp
    );
    assert_eq!(
        ts(CREATED_AT).unix_millis(),
        ts(UPDATED_AT).unix_millis() - 60_000
    );
    assert!(ts(CREATED_AT) < ts(UPDATED_AT));

    assert_eq!(
        Timestamp::parse("2024-02-29T23:59:59.999Z")
            .unwrap()
            .to_string(),
        "2024-02-29T23:59:59.999Z"
    );
    for bad in [
        "2023-02-29T00:00:00.000Z",
        "2026-12-15T12:34:56.78Z",
        "2026-12-15T12:34:56.7890Z",
        "2026-12-15T12:34:56.789+00:00",
        "2026-12-15T12:34:56Z",
        "2026-12-15T24:00:00.000Z",
        "2026-12-15 12:34:56.789Z",
        "2026-13-01T00:00:00.000Z",
        "2026-12-15T12:34:60.000Z",
        "not-a-timestamp",
    ] {
        assert!(Timestamp::parse(bad).is_err(), "{bad}");
    }
    assert_eq!(
        Timestamp::parse("2026-12-15T12:34:56.78Z").unwrap_err(),
        TimestampError::InvalidFormat
    );
    assert_eq!(
        Timestamp::parse("2023-02-29T00:00:00.000Z").unwrap_err(),
        TimestampError::InvalidDate
    );
    assert_eq!(
        Timestamp::from_unix_millis(0).unwrap().to_string(),
        "1970-01-01T00:00:00.000Z"
    );
    assert_eq!(
        Timestamp::parse("1969-12-31T23:59:59.999Z")
            .unwrap()
            .unix_millis(),
        -1
    );
    assert!(
        Timestamp::from_unix_millis(253_402_300_800_000).is_err(),
        "year 10000 out of range"
    );
    assert!(Timestamp::now().is_ok());
}

#[test]
fn pagination_and_snapshot_envelopes() {
    let empty: CursorPage<String> = CursorPage::empty();
    assert!(!empty.has_more);
    assert_eq!(
        serde_json::to_value(&empty).unwrap(),
        json!({"items": [], "has_more": false})
    );

    let page = CursorPage::new(vec!["a".to_owned()], Some("eyJ2IjoxfQ".to_owned()));
    assert!(page.has_more);
    assert_eq!(
        serde_json::to_value(&page).unwrap(),
        json!({"items": ["a"], "next_cursor": "eyJ2IjoxfQ", "has_more": true})
    );
    let final_page = CursorPage::from_items(vec![1, 2]);
    assert!(!final_page.has_more);
    assert!(final_page.next_cursor.is_none());

    let query = PageQuery {
        limit: Some(200),
        cursor: Some("abc".to_owned()),
    };
    assert_eq!(query.effective_limit().unwrap(), 200);
    assert_eq!(
        PageQuery::default().effective_limit().unwrap(),
        atrium_contracts::common::DEFAULT_PAGE_LIMIT
    );
    let issue = PageQuery {
        limit: Some(201),
        cursor: None,
    }
    .effective_limit()
    .unwrap_err();
    assert_eq!(issue.location, ValidationLocation::Query);
    assert_eq!(issue.path, "/limit");
    assert_eq!(issue.code, "out_of_range");

    let snapshot = SnapshotEnvelope {
        data: json!({"revision": 3}),
        as_of_seq: 42,
        server_time: ts(CREATED_AT),
    };
    let value = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(value["as_of_seq"], 42);
    assert_eq!(value["server_time"], CREATED_AT);
    let parsed: SnapshotEnvelope<Value> = serde_json::from_value(value).unwrap();
    assert_eq!(parsed, snapshot);

    assert_eq!(weak_etag(7), "W/\"7\"");
    let usage = TokenUsage {
        input_tokens: 120,
        output_tokens: 80,
        cost_micros: 4200,
    };
    assert_eq!(
        serde_json::to_value(usage).unwrap(),
        json!({"input_tokens": 120, "output_tokens": 80, "cost_micros": 4200})
    );
}

#[test]
fn strict_request_rejects_unknown_fields() {
    let valid = json!({"email": "user@example.test", "password": "not-a-real-password"});
    let request: LoginRequest = serde_json::from_value(valid).unwrap();
    assert!(request.validate().is_ok());

    let unknown = json!({
        "email": "user@example.test",
        "password": "not-a-real-password",
        "remember_me": true
    });
    let error = serde_json::from_value::<LoginRequest>(unknown).unwrap_err();
    assert!(error.to_string().contains("unknown field"));

    let bad = LoginRequest {
        email: "not-an-email".to_owned(),
        password: String::new(),
    };
    let issues = bad.validate().unwrap_err();
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].location, ValidationLocation::Body);
    assert_eq!(issues[0].path, "/email");
    assert_eq!(issues[0].code, "invalid_format");
    assert_eq!(issues[1].path, "/password");
    assert_eq!(issues[1].code, "required");
}
