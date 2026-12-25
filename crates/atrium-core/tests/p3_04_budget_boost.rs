//! P3-04 pure core tests: budget scope boundaries, UTC day buckets/rollover, reservations,
//! unknown-usage policy, overflow safety and temporary boost windows/caps/release decisions.

#![allow(clippy::too_many_lines)]

use atrium_core::boost::{
    BoostKind, BoostReleaseDecision, BoostReleaseReason, BoostSnapshot, BoostStatus,
    BoostValidationError, MAX_BOOST_DURATION_MS, MAX_BOOST_SLOTS_PER_BOOST,
    MAX_COMBINED_BOOST_SLOTS, combine_boost_capacity, evaluate_boost, evaluate_boost_release,
    projected_boost_slots, validate_boost_grant, validate_combined_boost_capacity,
};
use atrium_core::budget::{
    BudgetDay, BudgetGateDecision, BudgetLimit, BudgetLimits, BudgetMetric, BudgetReasonCode,
    BudgetRemaining, BudgetScopeKind, BudgetSpendSnapshot, SpendAmount, UnknownCostPolicy,
    evaluate_budget, evaluate_budget_gate, next_utc_day_rollover_millis, utc_day_bounds_millis,
    utc_day_bucket,
};
use atrium_core::{BudgetEvaluation, evaluate_budget as evaluate_budget_reexport};

fn ms(year: i32, month: u8, day: u8, hour: i64, minute: i64, second: i64, millis: i64) -> i64 {
    let day_start = BudgetDay::new(year, month, day)
        .expect("valid day")
        .start_unix_millis();
    day_start + hour * 3_600_000 + minute * 60_000 + second * 1_000 + millis
}

fn at(year: i32, month: u8, day: u8) -> i64 {
    ms(year, month, day, 12, 0, 0, 0)
}

#[test]
fn legacy_budget_api_is_preserved_and_boundary_is_inclusive() {
    let evaluation: BudgetEvaluation = evaluate_budget(100, 100);
    assert_eq!(evaluation, evaluate_budget_reexport(100, 100));
    assert!(evaluation.is_within_budget());
    assert!(!evaluation.is_over_budget());
    assert_eq!(evaluation.over_by_micros(), 0);
    assert_eq!(evaluation.remaining_micros(), 0);

    let over = evaluate_budget(101, 100);
    assert!(over.is_over_budget());
    assert_eq!(over.over_by_micros(), 1);
    assert_eq!(over.remaining_micros(), 0);

    let under = evaluate_budget(40, 100);
    assert_eq!(under.remaining_micros(), 60);
    assert_eq!(under.over_by_micros(), 0);
}

#[test]
fn utc_day_buckets_are_exact_around_midnight_and_leap_days() {
    let epoch_start = utc_day_bucket(0);
    assert_eq!(epoch_start.to_string(), "1970-01-01");
    assert_eq!(BudgetDay::parse("1970-01-01"), Some(epoch_start));
    assert_eq!(epoch_start.start_unix_millis(), 0);
    assert_eq!(epoch_start.end_unix_millis(), 86_400_000);

    let late = ms(1970, 1, 1, 23, 59, 59, 999);
    assert_eq!(utc_day_bucket(late).to_string(), "1970-01-01");
    assert_eq!(next_utc_day_rollover_millis(late), 86_400_000);
    assert_eq!(utc_day_bounds_millis(late), (0, 86_400_000));

    let next_day = ms(1970, 1, 2, 0, 0, 0, 0);
    assert_eq!(utc_day_bucket(next_day).to_string(), "1970-01-02");
    assert_ne!(utc_day_bucket(late), utc_day_bucket(next_day));
    assert_eq!(next_utc_day_rollover_millis(late), next_day);

    let leap = BudgetDay::parse("2024-02-29").expect("leap day");
    assert_eq!(utc_day_bucket(ms(2024, 2, 29, 12, 0, 0, 0)), leap);
    assert_eq!(
        next_utc_day_rollover_millis(ms(2024, 2, 29, 23, 59, 59, 999)),
        ms(2024, 3, 1, 0, 0, 0, 0)
    );

    let year_end = ms(2026, 12, 31, 23, 59, 59, 999);
    assert_eq!(
        next_utc_day_rollover_millis(year_end),
        ms(2027, 1, 1, 0, 0, 0, 0)
    );
    assert_eq!(utc_day_bucket(year_end).to_string(), "2026-12-31");
    assert_eq!(
        utc_day_bucket(next_utc_day_rollover_millis(year_end)).to_string(),
        "2027-01-01"
    );

    // Pre-epoch instants floor correctly instead of truncating toward zero.
    let before_epoch = -1;
    assert_eq!(utc_day_bucket(before_epoch).to_string(), "1969-12-31");
    assert_eq!(next_utc_day_rollover_millis(before_epoch), 0);
    assert_eq!(utc_day_bounds_millis(before_epoch), (-86_400_000, 0));

    for invalid in [
        "",
        "2026-1-01",
        "2026-13-01",
        "2026-02-29",
        "2026-00-10",
        "2026-04-31",
        "2026-12-15T",
        "2026/12/15",
    ] {
        assert!(BudgetDay::parse(invalid).is_none(), "{invalid} should fail");
    }
    assert!(BudgetDay::new(2024, 2, 29).is_some());
    assert!(BudgetDay::new(2025, 2, 29).is_none());
}

fn mk_limits(project: BudgetLimit, daily: BudgetLimit, task: BudgetLimit) -> BudgetLimits {
    BudgetLimits::new(project, daily, task)
}

#[test]
fn budget_gate_exact_boundaries_for_cost_and_tokens_across_scopes() {
    let now = at(2026, 12, 16);
    let day = utc_day_bucket(now);

    // Exactly at the limit is within budget for cost and tokens in every scope.
    let exact_limits = mk_limits(
        BudgetLimit::new(Some(1_000), Some(300)),
        BudgetLimit::new(Some(500), Some(150)),
        BudgetLimit::new(Some(200), Some(80)),
    );
    let exact_spend = BudgetSpendSnapshot {
        project_total: SpendAmount::new(1_000, 200, 100),
        daily: SpendAmount::new(500, 80, 70),
        task_total: SpendAmount::new(200, 50, 30),
        in_flight_reservation: SpendAmount::ZERO,
        task_in_flight_reservation: None,
        unknown_cost_entries: 0,
        unknown_token_entries: 0,
    };
    let evaluation = evaluate_budget_gate(
        now,
        &exact_limits,
        &exact_spend,
        UnknownCostPolicy::default(),
    );
    assert_eq!(evaluation.decision, BudgetGateDecision::Allow);
    assert_eq!(evaluation.violations.len(), 0);
    assert!(evaluation.is_allowed());
    assert!(!evaluation.is_waiting());
    assert!(!evaluation.is_blocked());
    assert_eq!(evaluation.day_bucket, day);
    assert_eq!(evaluation.wake_at_unix_millis, None);
    assert_eq!(
        evaluation.next_utc_day_rollover_unix_millis,
        next_utc_day_rollover_millis(now)
    );
    assert_eq!(
        evaluation.remaining,
        BudgetRemaining {
            project_micros: Some(0),
            project_tokens: Some(0),
            daily_micros: Some(0),
            daily_tokens: Some(0),
            task_micros: Some(0),
            task_tokens: Some(0),
        }
    );

    // One micro over the project limit is a project violation (Wait).
    let mut spend = exact_spend;
    spend.project_total.cost_micros = 1_001;
    let evaluation = evaluate_budget_gate(now, &exact_limits, &spend, UnknownCostPolicy::default());
    assert_eq!(evaluation.decision, BudgetGateDecision::Wait);
    assert_eq!(evaluation.violations.len(), 1);
    let violation = evaluation.violations[0];
    assert_eq!(violation.scope, BudgetScopeKind::Project);
    assert_eq!(violation.metric, BudgetMetric::CostMicros);
    assert_eq!(violation.reason, BudgetReasonCode::ProjectBudgetExceeded);
    assert_eq!(violation.spent, 1_001);
    assert_eq!(violation.limit, 1_000);
    assert_eq!(violation.over_by, 1);
    assert_eq!(evaluation.remaining.project_micros, Some(0));
    // Project overage cannot clear on UTC rollover alone.
    assert_eq!(evaluation.wake_at_unix_millis, None);

    // One token over the daily token limit is a daily-only wait that wakes at UTC midnight.
    let mut spend = exact_spend;
    spend.daily.output_tokens = 71;
    let evaluation = evaluate_budget_gate(now, &exact_limits, &spend, UnknownCostPolicy::default());
    assert_eq!(evaluation.decision, BudgetGateDecision::Wait);
    assert_eq!(evaluation.violations.len(), 1);
    assert_eq!(evaluation.violations[0].scope, BudgetScopeKind::Daily);
    assert_eq!(evaluation.violations[0].metric, BudgetMetric::Tokens);
    assert_eq!(
        evaluation.violations[0].reason,
        BudgetReasonCode::DailyBudgetExceeded
    );
    assert_eq!(evaluation.violations[0].spent, 151);
    assert_eq!(evaluation.violations[0].limit, 150);
    assert_eq!(evaluation.violations[0].over_by, 1);
    assert_eq!(
        evaluation.wake_at_unix_millis,
        Some(next_utc_day_rollover_millis(now))
    );

    // Daily + project overage keeps Wait but loses the automatic rollover wake (project still over).
    spend.project_total.cost_micros = 2_000;
    let evaluation = evaluate_budget_gate(now, &exact_limits, &spend, UnknownCostPolicy::default());
    assert_eq!(evaluation.decision, BudgetGateDecision::Wait);
    assert_eq!(evaluation.violations.len(), 2);
    assert_eq!(evaluation.wake_at_unix_millis, None);

    // Task overage (cost or tokens) blocks and reports all violations.
    let mut spend = exact_spend;
    spend.task_total.cost_micros = 201;
    spend.task_total.input_tokens = 60;
    spend.task_total.output_tokens = 21;
    let evaluation = evaluate_budget_gate(now, &exact_limits, &spend, UnknownCostPolicy::default());
    assert_eq!(evaluation.decision, BudgetGateDecision::Block);
    assert!(evaluation.is_blocked());
    let task_reasons: Vec<_> = evaluation
        .violations
        .iter()
        .filter(|violation| violation.scope == BudgetScopeKind::Task)
        .collect();
    assert_eq!(task_reasons.len(), 2);
    assert!(task_reasons.iter().all(|violation| {
        violation.reason == BudgetReasonCode::TaskBudgetExceeded && violation.over_by >= 1
    }));
    assert!(
        task_reasons
            .iter()
            .any(|v| v.metric == BudgetMetric::CostMicros)
    );
    assert!(
        task_reasons
            .iter()
            .any(|v| v.metric == BudgetMetric::Tokens)
    );
    assert_eq!(evaluation.wake_at_unix_millis, None);
}

#[test]
fn in_flight_reservation_counts_against_every_scope() {
    let now = at(2026, 12, 16);
    let limits = mk_limits(
        BudgetLimit::new(Some(100), None),
        BudgetLimit::new(Some(100), None),
        BudgetLimit::new(Some(100), None),
    );
    let base = BudgetSpendSnapshot {
        project_total: SpendAmount::new(30, 0, 0),
        daily: SpendAmount::new(30, 0, 0),
        task_total: SpendAmount::new(30, 0, 0),
        in_flight_reservation: SpendAmount::new(70, 0, 0),
        task_in_flight_reservation: None,
        unknown_cost_entries: 0,
        unknown_token_entries: 0,
    };
    let evaluation = evaluate_budget_gate(now, &limits, &base, UnknownCostPolicy::default());
    assert_eq!(evaluation.decision, BudgetGateDecision::Allow);
    assert_eq!(evaluation.reservation.cost_micros, 70);
    assert_eq!(evaluation.effective_project.cost_micros, 100);
    assert_eq!(evaluation.effective_daily.cost_micros, 100);
    assert_eq!(evaluation.effective_task.cost_micros, 100);

    let mut over = base;
    over.in_flight_reservation.cost_micros = 71;
    let evaluation = evaluate_budget_gate(now, &limits, &over, UnknownCostPolicy::default());
    assert_eq!(evaluation.decision, BudgetGateDecision::Block);
    assert_eq!(evaluation.violations.len(), 3);
    assert!(
        evaluation
            .violations
            .iter()
            .all(|v| v.over_by == 1 && v.spent == 101)
    );

    // Reservations for other tasks count against project/daily but not this task's task limit.
    let mut separate = base;
    separate.in_flight_reservation = SpendAmount::new(80, 0, 0);
    separate.task_in_flight_reservation = Some(SpendAmount::ZERO);
    let evaluation = evaluate_budget_gate(now, &limits, &separate, UnknownCostPolicy::default());
    assert_eq!(evaluation.decision, BudgetGateDecision::Wait);
    assert_eq!(evaluation.violations.len(), 2);
    assert!(
        evaluation
            .violations
            .iter()
            .all(|violation| violation.scope != BudgetScopeKind::Task)
    );
    assert_eq!(evaluation.effective_task.cost_micros, 30);
}

#[test]
fn unknown_usage_policy_is_explicit_and_never_silently_zero() {
    let now = at(2026, 12, 16);
    let limits = mk_limits(
        BudgetLimit::new(Some(100), Some(50)),
        BudgetLimit::UNLIMITED,
        BudgetLimit::UNLIMITED,
    );
    let spend = BudgetSpendSnapshot {
        project_total: SpendAmount::new(10, 5, 5),
        daily: SpendAmount::ZERO,
        task_total: SpendAmount::new(10, 5, 5),
        in_flight_reservation: SpendAmount::ZERO,
        task_in_flight_reservation: None,
        unknown_cost_entries: 2,
        unknown_token_entries: 0,
    };

    let warning = evaluate_budget_gate(now, &limits, &spend, UnknownCostPolicy::AllowWithWarning);
    assert_eq!(warning.decision, BudgetGateDecision::Allow);
    assert_eq!(warning.unknown_reasons, vec![BudgetReasonCode::UnknownCost]);
    assert_eq!(warning.unknown_cost_entries, 2);
    assert_eq!(warning.unknown_token_entries, 0);

    let wait = evaluate_budget_gate(now, &limits, &spend, UnknownCostPolicy::Wait);
    assert_eq!(wait.decision, BudgetGateDecision::Wait);
    assert_eq!(wait.unknown_reasons, vec![BudgetReasonCode::UnknownCost]);
    // Unknown wait needs an external correction, not a day rollover.
    assert_eq!(wait.wake_at_unix_millis, None);

    let block = evaluate_budget_gate(now, &limits, &spend, UnknownCostPolicy::Block);
    assert_eq!(block.decision, BudgetGateDecision::Block);

    let both_unknown = BudgetSpendSnapshot {
        unknown_cost_entries: 1,
        unknown_token_entries: 1,
        ..spend
    };
    let warning = evaluate_budget_gate(
        now,
        &limits,
        &both_unknown,
        UnknownCostPolicy::AllowWithWarning,
    );
    assert_eq!(
        warning.unknown_reasons,
        vec![
            BudgetReasonCode::UnknownCost,
            BudgetReasonCode::UnknownTokens
        ]
    );
    assert_eq!(BudgetReasonCode::UnknownTokens.as_str(), "unknown_tokens");
    assert_eq!(
        BudgetReasonCode::TaskBudgetExceeded.to_string(),
        "task_budget_exceeded"
    );
}

#[test]
fn arithmetic_is_overflow_safe_and_saturating_not_wrapping() {
    let now = at(2026, 12, 16);
    let limits = mk_limits(
        BudgetLimit::new(Some(u64::MAX), Some(u64::MAX)),
        BudgetLimit::new(Some(u64::MAX), Some(u64::MAX)),
        BudgetLimit::new(Some(u64::MAX), Some(u64::MAX)),
    );
    let max_spend = BudgetSpendSnapshot {
        project_total: SpendAmount::new(u64::MAX, 0, 0),
        daily: SpendAmount::new(u64::MAX, 0, 0),
        task_total: SpendAmount::new(u64::MAX, 0, 0),
        in_flight_reservation: SpendAmount::ZERO,
        task_in_flight_reservation: None,
        unknown_cost_entries: 0,
        unknown_token_entries: 0,
    };
    // `u64::MAX + 0 <= u64::MAX` is within budget.
    let evaluation = evaluate_budget_gate(now, &limits, &max_spend, UnknownCostPolicy::default());
    assert_eq!(evaluation.decision, BudgetGateDecision::Allow);
    assert_eq!(
        evaluation.effective_project,
        SpendAmount::new(u64::MAX, 0, 0)
    );

    // `u64::MAX + 1` must not wrap to zero: it exceeds the u64::MAX limit by exactly one.
    let mut overflow_spend = max_spend;
    overflow_spend.in_flight_reservation = SpendAmount::new(1, 0, 0);
    let evaluation =
        evaluate_budget_gate(now, &limits, &overflow_spend, UnknownCostPolicy::default());
    assert_eq!(evaluation.decision, BudgetGateDecision::Block);
    assert_eq!(evaluation.violations.len(), 3);
    assert!(
        evaluation
            .violations
            .iter()
            .all(|violation| violation.spent == u64::MAX && violation.over_by == 1)
    );

    // Token totals use the same 128-bit accumulator: input MAX + output 1 exceeds MAX by one.
    let token_limits = mk_limits(
        BudgetLimit::new(None, Some(u64::MAX)),
        BudgetLimit::new(None, Some(u64::MAX)),
        BudgetLimit::new(None, Some(u64::MAX)),
    );
    let token_spend = BudgetSpendSnapshot {
        project_total: SpendAmount::new(0, u64::MAX, 1),
        daily: SpendAmount::new(0, u64::MAX, 1),
        task_total: SpendAmount::new(0, u64::MAX, 1),
        in_flight_reservation: SpendAmount::ZERO,
        task_in_flight_reservation: None,
        unknown_cost_entries: 0,
        unknown_token_entries: 0,
    };
    let evaluation = evaluate_budget_gate(
        now,
        &token_limits,
        &token_spend,
        UnknownCostPolicy::default(),
    );
    assert_eq!(evaluation.decision, BudgetGateDecision::Block);
    assert_eq!(evaluation.violations.len(), 3);
    assert!(
        evaluation
            .violations
            .iter()
            .all(|violation| violation.metric == BudgetMetric::Tokens
                && violation.spent == u64::MAX
                && violation.over_by == 1)
    );

    // Component-wise SpendAmount addition saturates instead of panicking in debug builds.
    let saturated =
        SpendAmount::new(u64::MAX, u64::MAX, u64::MAX).saturating_add(SpendAmount::new(1, 1, 1));
    assert_eq!(saturated, SpendAmount::new(u64::MAX, u64::MAX, u64::MAX));
    assert_eq!(saturated.total_tokens(), u64::MAX);
    assert_eq!(SpendAmount::new(1, 2, 3).total_tokens(), 5);
    assert!(SpendAmount::ZERO.is_zero());
    assert!(!saturated.is_zero());

    // A zero limit allows only zero spend.
    let zero_limits = mk_limits(
        BudgetLimit::new(Some(0), Some(0)),
        BudgetLimit::UNLIMITED,
        BudgetLimit::UNLIMITED,
    );
    let zero_spend = BudgetSpendSnapshot::default();
    assert_eq!(
        evaluate_budget_gate(now, &zero_limits, &zero_spend, UnknownCostPolicy::default()).decision,
        BudgetGateDecision::Allow
    );
    let one_spend = BudgetSpendSnapshot {
        project_total: SpendAmount::new(0, 1, 0),
        ..zero_spend
    };
    let evaluation =
        evaluate_budget_gate(now, &zero_limits, &one_spend, UnknownCostPolicy::default());
    assert_eq!(evaluation.decision, BudgetGateDecision::Wait);
    assert_eq!(evaluation.violations[0].metric, BudgetMetric::Tokens);
    assert_eq!(evaluation.violations[0].over_by, 1);
}

fn snapshot(
    slots: u32,
    starts_at_ms: i64,
    expires_at_ms: i64,
    revoked_at_ms: Option<i64>,
    released_at_ms: Option<i64>,
    released_reason: Option<BoostReleaseReason>,
) -> BoostSnapshot {
    BoostSnapshot {
        slots,
        starts_at_ms,
        expires_at_ms,
        revoked_at_ms,
        released_at_ms,
        released_reason,
    }
}

#[test]
fn boost_windows_are_start_inclusive_and_expiry_exclusive() {
    let start = ms(2026, 12, 16, 10, 0, 0, 0);
    let end = start + 3_600_000;
    let boost = snapshot(4, start, end, None, None, None);

    let before = evaluate_boost(&boost, start - 1);
    assert_eq!(before.status, BoostStatus::Scheduled);
    assert_eq!(before.effective_slots, 0);
    assert_eq!(before.next_transition_at_ms, Some(start));
    assert!(!before.should_release);

    let at_start = evaluate_boost(&boost, start);
    assert_eq!(at_start.status, BoostStatus::Active);
    assert_eq!(at_start.effective_slots, 4);
    assert_eq!(at_start.next_transition_at_ms, Some(end));
    assert!(!at_start.should_release);

    let last_active = evaluate_boost(&boost, end - 1);
    assert_eq!(last_active.status, BoostStatus::Active);
    assert_eq!(last_active.effective_slots, 4);

    let at_end = evaluate_boost(&boost, end);
    assert_eq!(at_end.status, BoostStatus::Expired);
    assert_eq!(at_end.effective_slots, 0);
    assert!(at_end.should_release);
    assert_eq!(at_end.release_reason, Some(BoostReleaseReason::Expired));
    assert_eq!(at_end.next_transition_at_ms, None);

    let release = evaluate_boost_release(&boost, end);
    assert!(release.should_release);
    assert_eq!(release.reason, Some(BoostReleaseReason::Expired));
    assert_eq!(release.released_slots, 4);

    // Once persisted as released, the release decision is idempotent and one-shot.
    let released = snapshot(
        4,
        start,
        end,
        None,
        Some(end),
        Some(BoostReleaseReason::Expired),
    );
    let release_again = evaluate_boost_release(&released, end + 60_000);
    assert_eq!(release_again, BoostReleaseDecision::NONE);
    let evaluation = evaluate_boost(&released, end + 60_000);
    assert_eq!(evaluation.status, BoostStatus::Expired);
    assert_eq!(evaluation.effective_slots, 0);
    assert!(!evaluation.should_release);
}

#[test]
fn revoked_and_released_boosts_never_affect_allocation() {
    let start = ms(2026, 12, 16, 10, 0, 0, 0);
    let end = start + 7_200_000;
    let now = start + 600_000;

    let active = snapshot(2, start, end, None, None, None);
    let revoked = snapshot(5, start, end, Some(now - 1), None, None);
    let revoked_released = snapshot(
        5,
        start,
        end,
        Some(now - 1),
        Some(now - 1),
        Some(BoostReleaseReason::Revoked),
    );
    let future = snapshot(3, end, end + 3_600_000, None, None, None);
    let expired = snapshot(4, start - 7_200_000, start - 3_600_000, None, None, None);
    let expired_released = snapshot(
        4,
        start - 7_200_000,
        start - 3_600_000,
        None,
        Some(start - 3_600_000),
        Some(BoostReleaseReason::Expired),
    );

    let revoked_eval = evaluate_boost(&revoked, now);
    assert_eq!(revoked_eval.status, BoostStatus::Revoked);
    assert_eq!(revoked_eval.effective_slots, 0);
    assert!(revoked_eval.should_release);
    assert_eq!(
        revoked_eval.release_reason,
        Some(BoostReleaseReason::Revoked)
    );
    let revoked_release = evaluate_boost_release(&revoked, now);
    assert!(revoked_release.should_release);
    assert_eq!(revoked_release.reason, Some(BoostReleaseReason::Revoked));
    assert_eq!(revoked_release.released_slots, 5);
    assert_eq!(
        evaluate_boost(&revoked_released, now).status,
        BoostStatus::Revoked
    );
    assert_eq!(evaluate_boost(&expired_released, now).effective_slots, 0);

    let boosts = [
        active,
        revoked,
        revoked_released,
        future,
        expired,
        expired_released,
    ];
    let allocation = combine_boost_capacity(3, 10, &boosts, now);
    assert_eq!(allocation.base_capacity, 3);
    assert_eq!(allocation.active_slots, 2);
    assert_eq!(allocation.active_boost_count, 1);
    assert_eq!(allocation.total_capacity, 5);
    assert_eq!(allocation.granted_slots, 2);
    assert!(!allocation.capped);
    assert_eq!(allocation.next_expiry_at_ms, Some(end));
    assert_eq!(allocation.next_start_at_ms, Some(end));
    assert_eq!(allocation.next_transition_at_ms, Some(end));

    // Input order is irrelevant for the combined result.
    let reversed: Vec<_> = boosts.iter().rev().copied().collect();
    assert_eq!(combine_boost_capacity(3, 10, &reversed, now), allocation);

    assert_eq!(projected_boost_slots(&boosts, now), 5);
}

#[test]
fn combined_capacity_never_exceeds_global_or_worker_cap() {
    let start = ms(2026, 12, 16, 10, 0, 0, 0);
    let end = start + 3_600_000;
    let now = start + 1;
    let boosts = [
        snapshot(6, start, end, None, None, None),
        snapshot(5, start, end, None, None, None),
    ];
    let allocation = combine_boost_capacity(2, 6, &boosts, now);
    assert_eq!(allocation.base_capacity, 2);
    assert_eq!(allocation.active_slots, 11);
    assert_eq!(allocation.total_capacity, 6);
    assert_eq!(allocation.granted_slots, 4);
    assert!(allocation.capped);

    // Base already above the cap is clamped; no boost allocation is possible beyond the cap.
    let allocation = combine_boost_capacity(9, 4, &boosts, now);
    assert_eq!(allocation.base_capacity, 4);
    assert_eq!(allocation.total_capacity, 4);
    assert_eq!(allocation.granted_slots, 0);
    assert!(allocation.capped);

    // Zero cap always yields zero capacity.
    let allocation = combine_boost_capacity(3, 0, &boosts, now);
    assert_eq!(allocation.base_capacity, 0);
    assert_eq!(allocation.total_capacity, 0);
    assert_eq!(allocation.granted_slots, 0);
}

#[test]
fn boost_grant_validation_enforces_slot_window_and_combined_bounds() {
    let now = ms(2026, 12, 16, 10, 0, 0, 0);
    let start = now;
    let end = start + 3_600_000;

    assert_eq!(BoostKind::CapacitySlots.as_str(), "capacity_slots");
    assert!(validate_boost_grant(1, start, end, now).is_ok());
    assert!(validate_boost_grant(MAX_BOOST_SLOTS_PER_BOOST, start, end, now).is_ok());
    assert_eq!(
        validate_boost_grant(0, start, end, now),
        Err(BoostValidationError::InvalidSlots)
    );
    assert_eq!(
        validate_boost_grant(MAX_BOOST_SLOTS_PER_BOOST + 1, start, end, now),
        Err(BoostValidationError::InvalidSlots)
    );
    assert_eq!(
        validate_boost_grant(2, end, start, now),
        Err(BoostValidationError::InvalidWindow)
    );
    assert_eq!(
        validate_boost_grant(2, start, start, now),
        Err(BoostValidationError::InvalidWindow)
    );
    assert_eq!(
        validate_boost_grant(2, start, start + MAX_BOOST_DURATION_MS + 1, now),
        Err(BoostValidationError::WindowTooLong)
    );
    assert!(validate_boost_grant(2, start, start + MAX_BOOST_DURATION_MS, now).is_ok());
    assert_eq!(
        validate_boost_grant(2, now - 7_200_000, now, now),
        Err(BoostValidationError::AlreadyExpired)
    );
    // A boost that started in the past but has not expired is still valid.
    assert!(validate_boost_grant(2, now - 60_000, now + 60_000, now).is_ok());

    let existing = [
        snapshot(MAX_BOOST_SLOTS_PER_BOOST, start, end, None, None, None),
        snapshot(
            MAX_BOOST_SLOTS_PER_BOOST,
            end,
            end + 3_600_000,
            None,
            None,
            None,
        ),
        snapshot(
            MAX_BOOST_SLOTS_PER_BOOST,
            start - 7_200_000,
            start - 3_600_000,
            None,
            None,
            None,
        ),
    ];
    // Active + scheduled count; expired does not.
    assert_eq!(projected_boost_slots(&existing, now), 32);
    assert!(
        validate_combined_boost_capacity(&existing, MAX_COMBINED_BOOST_SLOTS - 32, now).is_ok()
    );
    assert_eq!(
        validate_combined_boost_capacity(&existing, MAX_COMBINED_BOOST_SLOTS - 31, now),
        Err(BoostValidationError::CombinedCapacityExceeded)
    );
}
