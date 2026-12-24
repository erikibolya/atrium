//! AT-S02 pure tests: model call estimates preserve explicit zero vs unknown price, whole-run
//! estimates include the reviewer, and project settings parsing stays deterministic.

use atrium_core::budget::{
    AiBudgetConfig, ModelCallPhase, ModelPrice, ReportedUsage, TokenEstimate, estimate_model_call,
    estimate_run_budget, parse_ai_budget_config,
};
use serde_json::json;

#[test]
fn zero_price_is_known_zero_and_missing_price_stays_unknown() {
    let tokens = TokenEstimate::new(1_000, 500);
    let unknown = estimate_model_call(ModelCallPhase::Agent, tokens, None);
    assert_eq!(unknown.cost_micros, None);
    assert!(!unknown.cost_known());
    assert_eq!(unknown.reservation_amount().cost_micros, 0);
    assert_eq!(unknown.reservation_amount().total_tokens(), 1_500);

    let free = estimate_model_call(ModelCallPhase::Agent, tokens, Some(ModelPrice::FREE));
    assert_eq!(free.cost_micros, Some(0));
    assert!(free.cost_known());
    assert_eq!(free.reservation_amount().cost_micros, 0);

    let price = ModelPrice::new(2_000_000, 4_000_000);
    let priced = estimate_model_call(ModelCallPhase::Reviewer, tokens, Some(price));
    assert_eq!(priced.cost_micros, Some(4_000));
    assert!(priced.cost_known());
}

#[test]
fn run_estimate_includes_reviewer_and_combines_known_and_unknown() {
    let agent = TokenEstimate::new(8_000, 4_000);
    let reviewer = TokenEstimate::new(2_000, 1_000);
    let price = ModelPrice::new(1_000_000, 2_000_000);
    // agent: 8000 + 8000 = 16000; reviewer: 2000 + 2000 = 4000; total 20000.
    let with_review = estimate_run_budget(agent, Some(reviewer), Some(price));
    assert_eq!(with_review.cost_micros, Some(20_000));
    assert!(with_review.cost_known);
    assert_eq!(with_review.reservation_amount().cost_micros, 20_000);
    assert_eq!(with_review.reservation_amount().total_tokens(), 15_000);
    assert!(with_review.reviewer.is_some());

    let audit = estimate_run_budget(agent, None, Some(price));
    assert_eq!(audit.cost_micros, Some(16_000));
    assert!(audit.reviewer.is_none());

    let unknown = estimate_run_budget(agent, Some(reviewer), None);
    assert_eq!(unknown.cost_micros, None);
    assert!(!unknown.cost_known);
    assert_eq!(unknown.reservation_amount().cost_micros, 0);
    assert_eq!(unknown.reservation_amount().total_tokens(), 15_000);

    let free = estimate_run_budget(agent, Some(reviewer), Some(ModelPrice::FREE));
    assert_eq!(free.cost_micros, Some(0));
    assert!(free.cost_known);
}

#[test]
fn settings_parser_distinguishes_missing_and_zero_pricing() {
    let missing = parse_ai_budget_config(&json!({}));
    assert_eq!(missing, AiBudgetConfig::default());
    assert_eq!(missing.price, None);

    let zero = parse_ai_budget_config(&json!({
        "ai_budget": {
            "pricing": {
                "input_micros_per_million_tokens": 0,
                "output_micros_per_million_tokens": 0
            }
        }
    }));
    assert_eq!(zero.price, Some(ModelPrice::FREE));

    let configured = parse_ai_budget_config(&json!({
        "budget": {
            "agent_input_tokens": 100,
            "agent_output_tokens": 50,
            "reviewer_input_tokens": 40,
            "reviewer_output_tokens": 10,
            "input_micros_per_token": 2,
            "output_micros_per_token": 3
        }
    }));
    assert_eq!(configured.agent_tokens, TokenEstimate::new(100, 50));
    assert_eq!(configured.reviewer_tokens, TokenEstimate::new(40, 10));
    assert_eq!(
        configured.price,
        Some(ModelPrice::new(2_000_000, 3_000_000))
    );
}

#[test]
fn reported_usage_preserves_unknown_vs_explicit_zero() {
    let unknown = ReportedUsage::UNKNOWN;
    assert!(!unknown.cost_known());
    assert!(!unknown.tokens_known());
    assert_eq!(unknown.total_tokens(), None);
    let zero = ReportedUsage::known(0, 0, 0);
    assert!(zero.cost_known());
    assert!(zero.tokens_known());
    assert_eq!(zero.total_tokens(), Some(0));
    let combined = ReportedUsage::known(10, 5, 100).combine(ReportedUsage::known(0, 0, 0));
    assert_eq!(combined, ReportedUsage::known(10, 5, 100));
    let partial = ReportedUsage::known(10, 5, 100).combine(ReportedUsage::UNKNOWN);
    assert_eq!(partial, ReportedUsage::UNKNOWN);
}
