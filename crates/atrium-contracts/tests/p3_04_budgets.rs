//! P3-04 additive contract tests: strict JSON round-trips, schema derivation, validation issues
//! and rejection of invalid money/boost inputs.

#![allow(clippy::too_many_lines)]

use std::sync::atomic::{AtomicU64, Ordering};

use atrium_contracts::budgets::{
    BoostId, BoostKind, BoostListQuery, BoostPage, BoostReleaseReason, BoostStatus, BoostView,
    BudgetGateDecision, BudgetGateReasonCode, BudgetGateReasonView, BudgetGateView,
    BudgetLimitView, BudgetLimitsView, BudgetMetric, BudgetSpendRecordedPayload,
    BudgetWaitClearedPayload, BudgetWaitStartedPayload, CreateBoostRequest, EVENT_BUDGET_UPDATED,
    MAX_BOOST_REASON_CHARS, MAX_BUDGET_LIMIT_VALUE, MAX_TASK_BUDGET_LIMITS, RevokeBoostRequest,
    SpendBucketDate, SpendLedgerEntryId, SpendLedgerEntryView, SpendLedgerPage, SpendLedgerQuery,
    TaskBudgetLimitInput, TaskBudgetLimitView, UpdateBudgetLimitsRequest,
};
use atrium_contracts::common::CursorPage;
use atrium_contracts::ids::{AccountId, ProjectId, RunId, TaskId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationLocation};
use schemars::schema_for;
use serde_json::{Value, json};
use uuid::Uuid;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn id() -> Uuid {
    let suffix = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    Uuid::from_u128(0x0193_b7a2_5c1e_7f30_9a44_2b8f_1c6d_0000 | u128::from(suffix))
}

fn ts(value: &str) -> Timestamp {
    Timestamp::parse(value).expect("timestamp")
}

#[test]
fn budget_limits_dtos_round_trip_and_validate() {
    let project_id = ProjectId::from_uuid(id());
    let task_a = TaskId::from_uuid(id());
    let task_b = TaskId::from_uuid(id());
    let view = BudgetLimitsView {
        project_id,
        project: BudgetLimitView {
            limit_micros: Some(5_000_000),
            limit_tokens: Some(50_000),
        },
        daily: BudgetLimitView {
            limit_micros: Some(1_000_000),
            limit_tokens: None,
        },
        tasks: vec![
            TaskBudgetLimitView {
                task_id: task_a,
                limit_micros: Some(250_000),
                limit_tokens: None,
            },
            TaskBudgetLimitView {
                task_id: task_b,
                limit_micros: None,
                limit_tokens: Some(2_000),
            },
        ],
        revision: 4,
        updated_at: ts("2026-12-15T12:34:56.789Z"),
    };
    let json = serde_json::to_value(&view).expect("serialize view");
    assert_eq!(json["project"]["limit_micros"], 5_000_000);
    assert!(json["daily"].get("limit_tokens").is_none());
    assert_eq!(json["revision"], 4);
    let decoded: BudgetLimitsView = serde_json::from_value(json).expect("deserialize view");
    assert_eq!(decoded, view);

    let request = UpdateBudgetLimitsRequest {
        project_limit_micros: Some(5_000_000),
        project_limit_tokens: None,
        daily_limit_micros: Some(1_000_000),
        daily_limit_tokens: Some(10_000),
        task_limits: vec![
            TaskBudgetLimitInput {
                task_id: task_a,
                limit_micros: Some(250_000),
                limit_tokens: None,
            },
            TaskBudgetLimitInput {
                task_id: task_b,
                limit_micros: None,
                limit_tokens: Some(2_000),
            },
        ],
        expected_revision: Some(3),
    };
    assert!(request.validate().is_ok());
    let value = serde_json::to_value(&request).expect("serialize request");
    let decoded: UpdateBudgetLimitsRequest = serde_json::from_value(value).expect("deserialize");
    assert_eq!(decoded, request);

    // Unknown fields are rejected on strict request DTOs.
    let unknown_error = serde_json::from_value::<UpdateBudgetLimitsRequest>(json!({
        "project_limit_micros": 10,
        "unexpected": true
    }))
    .expect_err("unknown field must fail");
    assert!(unknown_error.to_string().contains("unknown"));

    // Omitted fields default; explicit null clears a limit dimension.
    let minimal: UpdateBudgetLimitsRequest =
        serde_json::from_value(json!({ "project_limit_micros": null })).expect("minimal");
    assert_eq!(minimal.project_limit_micros, None);
    assert!(minimal.daily_limit_tokens.is_none());
    assert_eq!(minimal.task_limits.len(), 0);

    // Negative money cannot deserialize into u64.
    assert!(
        serde_json::from_value::<UpdateBudgetLimitsRequest>(json!({ "project_limit_micros": -1 }))
            .is_err()
    );
}

#[test]
fn budget_limits_validation_reports_bounds_duplicates_and_empty_task_limits() {
    let task = TaskId::from_uuid(id());
    let request = UpdateBudgetLimitsRequest {
        project_limit_micros: Some(MAX_BUDGET_LIMIT_VALUE + 1),
        project_limit_tokens: Some(MAX_BUDGET_LIMIT_VALUE),
        daily_limit_micros: None,
        daily_limit_tokens: Some(u64::MAX),
        task_limits: vec![
            TaskBudgetLimitInput {
                task_id: task,
                limit_micros: None,
                limit_tokens: None,
            },
            TaskBudgetLimitInput {
                task_id: task,
                limit_micros: Some(MAX_BUDGET_LIMIT_VALUE + 5),
                limit_tokens: None,
            },
        ],
        expected_revision: None,
    };
    let issues = request.validate().expect_err("must fail validation");
    assert!(
        issues
            .iter()
            .all(|issue| issue.location == ValidationLocation::Body)
    );
    for path in [
        "/project_limit_micros",
        "/daily_limit_tokens",
        "/task_limits/0",
        "/task_limits/1/task_id",
        "/task_limits/1/limit_micros",
    ] {
        assert!(
            issues.iter().any(|issue| issue.path == path),
            "missing issue for {path}: {issues:?}"
        );
    }
    assert!(issues.iter().all(|issue| issue.code != "unknown"));
    let out_of_range = issues
        .iter()
        .find(|issue| issue.path == "/project_limit_micros")
        .expect("project issue");
    assert_eq!(out_of_range.code, "out_of_range");
    let duplicate = issues
        .iter()
        .find(|issue| issue.path == "/task_limits/1/task_id")
        .expect("duplicate issue");
    assert_eq!(duplicate.code, "duplicate");

    let too_many = UpdateBudgetLimitsRequest {
        task_limits: (0..=MAX_TASK_BUDGET_LIMITS)
            .map(|_| TaskBudgetLimitInput {
                task_id: TaskId::from_uuid(id()),
                limit_micros: Some(1),
                limit_tokens: None,
            })
            .collect(),
        ..UpdateBudgetLimitsRequest::default()
    };
    let issues = too_many.validate().expect_err("too many task limits");
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/task_limits" && issue.code == "too_long")
    );

    let unlimited = UpdateBudgetLimitsRequest::default();
    assert!(unlimited.validate().is_ok());
}

#[test]
fn spend_ledger_and_gate_dtos_round_trip_with_utc_bucket_dates() {
    let bucket = SpendBucketDate::parse("2026-12-15").expect("bucket");
    assert_eq!(bucket.as_str(), "2026-12-15");
    assert!(SpendBucketDate::parse("2026-02-30").is_err());
    assert!(SpendBucketDate::parse("2026-12-15T00:00:00Z").is_err());
    assert!(serde_json::from_value::<SpendBucketDate>(json!("2025-02-29")).is_err());

    let entry = SpendLedgerEntryView {
        id: SpendLedgerEntryId::from_uuid(id()),
        project_id: ProjectId::from_uuid(id()),
        task_id: Some(TaskId::from_uuid(id())),
        run_id: Some(RunId::from_uuid(id())),
        attempt: Some(2),
        source: "run_usage".to_owned(),
        bucket_date: bucket.clone(),
        cost_micros: 123_456,
        tokens_in: 1_000,
        tokens_out: 500,
        cost_known: true,
        tokens_known: true,
        occurred_at: ts("2026-12-15T12:34:56.789Z"),
        created_at: ts("2026-12-15T12:34:57.000Z"),
    };
    let value = serde_json::to_value(&entry).expect("serialize entry");
    assert_eq!(value["bucket_date"], "2026-12-15");
    assert_eq!(value["cost_micros"], 123_456);
    assert!(value.get("cost_usd").is_none());
    let decoded: SpendLedgerEntryView = serde_json::from_value(value).expect("deserialize entry");
    assert_eq!(decoded, entry);

    let page: SpendLedgerPage = CursorPage::from_items(vec![entry]);
    let decoded: SpendLedgerPage =
        serde_json::from_value(serde_json::to_value(&page).expect("page")).expect("page decode");
    assert_eq!(decoded.items.len(), 1);

    assert!(
        serde_json::from_value::<SpendLedgerQuery>(json!({
            "limit": 25,
            "task_id": "not-a-uuid"
        }))
        .is_err()
    );

    let task_id = TaskId::from_uuid(id());
    let query = SpendLedgerQuery {
        limit: Some(25),
        cursor: Some("opaque".to_owned()),
        task_id: Some(task_id),
        run_id: Some(RunId::from_uuid(id())),
        bucket_date: Some(bucket),
        source: Some("run_usage".to_owned()),
    };
    assert!(query.validate().is_ok());
    let decoded: SpendLedgerQuery =
        serde_json::from_value(serde_json::to_value(&query).expect("query")).expect("query decode");
    assert_eq!(decoded, query);
    assert!(serde_json::from_value::<SpendLedgerQuery>(json!({ "unknown": 1 })).is_err());

    let bad_limit = SpendLedgerQuery {
        limit: Some(0),
        ..SpendLedgerQuery::default()
    };
    let issues = bad_limit.validate().expect_err("limit 0");
    assert_eq!(issues[0].code, "out_of_range");
    let blank_source = SpendLedgerQuery {
        source: Some("   ".to_owned()),
        ..SpendLedgerQuery::default()
    };
    assert!(blank_source.validate().is_err());
    let long_source = SpendLedgerQuery {
        source: Some("x".repeat(65)),
        ..SpendLedgerQuery::default()
    };
    assert!(long_source.validate().is_err());

    let gate = BudgetGateView {
        project_id: ProjectId::from_uuid(id()),
        task_id: Some(TaskId::from_uuid(id())),
        decision: BudgetGateDecision::Wait,
        reasons: vec![
            BudgetGateReasonView {
                code: BudgetGateReasonCode::DailyBudgetExceeded,
                metric: Some(BudgetMetric::CostMicros),
                spent: Some(1_000_001),
                limit: Some(1_000_000),
                over_by: Some(1),
            },
            BudgetGateReasonView {
                code: BudgetGateReasonCode::UnknownCost,
                metric: None,
                spent: None,
                limit: None,
                over_by: None,
            },
        ],
        project_spent_micros: 2_500_000,
        project_spent_tokens: 50_000,
        daily_spent_micros: 1_000_001,
        daily_spent_tokens: 20_000,
        task_spent_micros: 10_000,
        task_spent_tokens: 500,
        project_remaining_micros: None,
        project_remaining_tokens: Some(0),
        daily_remaining_micros: Some(0),
        daily_remaining_tokens: Some(10),
        task_remaining_micros: Some(5_000),
        task_remaining_tokens: None,
        reserved_micros: 300,
        reserved_tokens: 0,
        unknown_cost_entries: 1,
        unknown_token_entries: 0,
        active_boost_slots: 3,
        active_boost_count: 1,
        next_boost_expiry: Some(ts("2026-12-16T00:00:00.000Z")),
        bucket_date: SpendBucketDate::parse("2026-12-15").expect("bucket"),
        next_utc_day_rollover: ts("2026-12-16T00:00:00.000Z"),
        wake_at: Some(ts("2026-12-16T00:00:00.000Z")),
        evaluated_at: ts("2026-12-15T23:59:59.999Z"),
    };
    let value = serde_json::to_value(&gate).expect("gate");
    assert_eq!(value["decision"], "wait");
    assert_eq!(value["reasons"][0]["code"], "daily_budget_exceeded");
    let decoded: BudgetGateView = serde_json::from_value(value).expect("gate decode");
    assert_eq!(decoded, gate);
    assert_eq!(
        BudgetGateReasonCode::TaskBudgetExceeded.as_str(),
        "task_budget_exceeded"
    );
    assert_eq!(
        BudgetGateReasonCode::UnknownTokens.as_str(),
        "unknown_tokens"
    );
    assert_eq!(BudgetGateDecision::Block, BudgetGateDecision::Block);
}

#[test]
fn boost_dtos_round_trip_and_strict_queries_validate() {
    let created_by = AccountId::from_uuid(id());
    let boost = BoostView {
        id: BoostId::from_uuid(id()),
        project_id: ProjectId::from_uuid(id()),
        kind: BoostKind::CapacitySlots,
        slots: 4,
        reason: Some("Release crunch".to_owned()),
        starts_at: ts("2026-12-15T10:00:00.000Z"),
        expires_at: ts("2026-12-15T12:00:00.000Z"),
        status: BoostStatus::Active,
        effective_slots: 4,
        revoked_at: None,
        revoke_reason: None,
        released_at: None,
        released_reason: None,
        created_by: Some(created_by),
        created_at: ts("2026-12-15T09:59:00.000Z"),
        updated_at: ts("2026-12-15T09:59:00.000Z"),
    };
    let value = serde_json::to_value(&boost).expect("boost");
    assert_eq!(value["kind"], "capacity_slots");
    assert_eq!(value["status"], "active");
    let decoded: BoostView = serde_json::from_value(value).expect("boost decode");
    assert_eq!(decoded, boost);

    let page: BoostPage = CursorPage::from_items(vec![boost]);
    assert_eq!(
        serde_json::to_value(&page).expect("page")["has_more"],
        false
    );

    let release = serde_json::from_value::<BoostReleaseReason>(json!("expired")).expect("reason");
    assert_eq!(release, BoostReleaseReason::Expired);
    assert_eq!(BoostKind::CapacitySlots.as_str(), "capacity_slots");

    let create: CreateBoostRequest = serde_json::from_value(json!({
        "slots": 4,
        "starts_at": "2026-12-15T10:00:00.000Z",
        "expires_at": "2026-12-15T12:00:00.000Z",
        "reason": "Release crunch"
    }))
    .expect("create boost");
    assert_eq!(create.kind, BoostKind::CapacitySlots);
    assert!(create.validate().is_ok());
    assert!(
        serde_json::from_value::<CreateBoostRequest>(json!({
            "slots": 4,
            "starts_at": "2026-12-15T10:00:00.000Z",
            "expires_at": "2026-12-15T12:00:00.000Z",
            "extra": 1
        }))
        .is_err()
    );

    let invalid = CreateBoostRequest {
        kind: BoostKind::CapacitySlots,
        slots: 17,
        starts_at: ts("2026-12-15T12:00:00.000Z"),
        expires_at: ts("2026-12-15T10:00:00.000Z"),
        reason: Some("x".repeat(MAX_BOOST_REASON_CHARS + 1)),
    };
    let issues = invalid.validate().expect_err("invalid boost");
    for path in ["/slots", "/expires_at", "/reason"] {
        assert!(
            issues.iter().any(|issue| issue.path == path),
            "missing {path}"
        );
    }
    let too_long = CreateBoostRequest {
        slots: 1,
        starts_at: ts("2026-12-15T10:00:00.000Z"),
        expires_at: ts("2026-12-15T11:00:00.000Z"),
        reason: None,
        kind: BoostKind::CapacitySlots,
    };
    assert!(too_long.validate().is_ok());
    let mut zero_slots = too_long.clone();
    zero_slots.slots = 0;
    assert!(zero_slots.validate().is_err());
    let mut long_window = too_long;
    long_window.expires_at = ts("2026-12-23T10:00:00.001Z");
    let issues = long_window.validate().expect_err("window too long");
    assert_eq!(issues[0].path, "/expires_at");

    let revoke = RevokeBoostRequest {
        reason: "Capacity no longer needed".to_owned(),
    };
    assert!(revoke.validate().is_ok());
    assert_eq!(
        serde_json::from_value::<RevokeBoostRequest>(json!({ "reason": "ok" })).expect("revoke"),
        RevokeBoostRequest {
            reason: "ok".to_owned()
        }
    );
    assert!(
        serde_json::from_value::<RevokeBoostRequest>(json!({ "reason": "ok", "x": 1 })).is_err()
    );
    assert!(
        RevokeBoostRequest {
            reason: " ".to_owned()
        }
        .validate()
        .is_err()
    );
    assert!(
        RevokeBoostRequest {
            reason: "x".repeat(MAX_BOOST_REASON_CHARS + 1)
        }
        .validate()
        .is_err()
    );

    let list = BoostListQuery {
        limit: Some(50),
        cursor: None,
        status: Some(BoostStatus::Revoked),
    };
    assert!(list.validate().is_ok());
    let decoded: BoostListQuery =
        serde_json::from_value(serde_json::to_value(&list).expect("list")).expect("list decode");
    assert_eq!(decoded, list);
    assert!(serde_json::from_value::<BoostListQuery>(json!({ "extra": 1 })).is_err());
    assert!(
        BoostListQuery {
            limit: Some(201),
            ..BoostListQuery::default()
        }
        .validate()
        .is_err()
    );
}

#[test]
fn additive_event_payloads_and_schemas_are_derivable() {
    let project_id = ProjectId::from_uuid(id());
    let task_id = TaskId::from_uuid(id());
    let payload = BudgetWaitStartedPayload {
        project_id,
        task_id,
        reason_codes: vec![BudgetGateReasonCode::ProjectBudgetExceeded],
        wake_at: None,
    };
    let decoded: BudgetWaitStartedPayload =
        serde_json::from_value(serde_json::to_value(&payload).expect("wait")).expect("wait decode");
    assert_eq!(decoded, payload);
    let cleared = BudgetWaitClearedPayload {
        project_id,
        task_id,
        decision: BudgetGateDecision::Allow,
    };
    assert_eq!(
        serde_json::to_value(&cleared).expect("cleared")["decision"],
        "allow"
    );
    let recorded = BudgetSpendRecordedPayload {
        project_id,
        task_id: Some(task_id),
        run_id: Some(RunId::from_uuid(id())),
        attempt: Some(1),
        bucket_date: SpendBucketDate::parse("2026-12-15").expect("bucket"),
        cost_micros: 250,
        tokens_in: 10,
        tokens_out: 5,
        cost_known: true,
        tokens_known: true,
    };
    assert_eq!(
        serde_json::to_value(&recorded).expect("recorded")["cost_micros"],
        250
    );
    assert_eq!(EVENT_BUDGET_UPDATED, "budget.updated");

    for schema in [
        serde_json::to_value(schema_for!(BudgetLimitsView)).expect("schema"),
        serde_json::to_value(schema_for!(UpdateBudgetLimitsRequest)).expect("schema"),
        serde_json::to_value(schema_for!(SpendLedgerEntryView)).expect("schema"),
        serde_json::to_value(schema_for!(BudgetGateView)).expect("schema"),
        serde_json::to_value(schema_for!(CreateBoostRequest)).expect("schema"),
        serde_json::to_value(schema_for!(BoostView)).expect("schema"),
        serde_json::to_value(schema_for!(SpendBucketDate)).expect("schema"),
        serde_json::to_value(schema_for!(BoostId)).expect("schema"),
    ] {
        let text = schema.to_string();
        assert!(text.contains("\"type\""));
        assert!(!text.contains("\"f64\""));
    }
    let schema: Value = serde_json::to_value(schema_for!(BudgetLimitsView)).expect("schema");
    assert!(schema.to_string().contains("limit_micros"));
    assert!(schema.to_string().contains("ProjectId"));
}
