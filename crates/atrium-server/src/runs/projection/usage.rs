//! Project the same billed observations used by the ledger. A missing
//! counter contributes no amount, but makes the other observations a subtotal.

use atrium_contracts::common::TokenUsage;
use atrium_contracts::runs::{RunUsageStatus, UsageCompleteness};
use serde_json::Value;

use super::LedgerUsage;
use crate::budgets::hook::{
    billed_phase_values, legacy_usage, parse_reported_usage_with_flags, token_completeness,
};
use crate::queue::RunRecord;

#[derive(Default)]
struct Counter {
    amount: Option<u64>,
    incomplete: bool,
}

impl Counter {
    fn add(&mut self, value: Option<u64>, complete: bool) {
        self.incomplete |= !complete || value.is_none();
        if let Some(value) = value {
            let total = self.amount.unwrap_or_default();
            self.incomplete |= total.checked_add(value).is_none();
            self.amount = Some(total.saturating_add(value));
        }
    }

    fn status(&self) -> UsageCompleteness {
        match (self.amount, self.incomplete) {
            (None, _) => UsageCompleteness::Unknown,
            (Some(_), true) => UsageCompleteness::Partial,
            (Some(_), false) => UsageCompleteness::Known,
        }
    }
}

#[derive(Default)]
struct Counters {
    input: Counter,
    output: Counter,
    cost: Counter,
}

impl Counters {
    fn observe(&mut self, raw: &Value) {
        let (usage, cost_complete, _) = parse_reported_usage_with_flags(raw);
        // A legacy false flag did not say which side was incomplete. A
        // numeric zero still counts as a reported subtotal on that side.
        let (input_complete, output_complete) = token_completeness(raw);
        self.input.add(usage.input_tokens, input_complete);
        self.output.add(usage.output_tokens, output_complete);
        self.cost.add(usage.cost_micros, cost_complete);
    }

    /// Ledger rows keep only a combined token flag. An incomplete zero can be
    /// a missing-side placeholder; positive subtotals and known zeroes are
    /// real observations. A matching receipt restores per-side precision.
    fn observe_ledger(&mut self, row: &LedgerUsage) {
        let observed = |amount: u64, known: bool| (known || amount > 0).then_some(amount);
        self.input
            .add(observed(row.tokens_in, row.tokens_known), row.tokens_known);
        self.output
            .add(observed(row.tokens_out, row.tokens_known), row.tokens_known);
        self.cost
            .add(observed(row.cost_micros, row.cost_known), row.cost_known);
    }

    fn finish(self) -> (TokenUsage, RunUsageStatus) {
        (
            TokenUsage {
                input_tokens: self.input.amount.unwrap_or_default(),
                output_tokens: self.output.amount.unwrap_or_default(),
                cost_micros: self.cost.amount.unwrap_or_default(),
            },
            RunUsageStatus {
                input_tokens: self.input.status(),
                output_tokens: self.output.status(),
                cost_micros: self.cost.status(),
            },
        )
    }
}

pub(super) fn project(
    run: &RunRecord,
    receipt: Option<&Value>,
    ledger: &[LedgerUsage],
) -> Option<(TokenUsage, RunUsageStatus)> {
    if !ledger.is_empty() {
        let mut counters = Counters::default();
        let mut matched = vec![false; ledger.len()];
        let has_source: std::collections::BTreeSet<&str> =
            ledger.iter().map(|row| row.source.as_str()).collect();
        if let Some(receipt) = receipt {
            let phases: Vec<_> = billed_phase_values(receipt).collect();
            let legacy = phases.is_empty().then(|| legacy_usage(receipt)).flatten();
            for (source, raw) in phases
                .into_iter()
                .chain(legacy.map(|raw| ("run_usage", raw)))
            {
                let (usage, cost_complete, tokens_complete) = parse_reported_usage_with_flags(raw);
                let index = ledger.iter().enumerate().position(|(index, row)| {
                    !matched[index]
                        && row.source == source
                        && row.tokens_in == usage.input_tokens.unwrap_or(0)
                        && row.tokens_out == usage.output_tokens.unwrap_or(0)
                        && row.cost_micros == usage.cost_micros.unwrap_or(0)
                        && row.tokens_known == tokens_complete
                        && row.cost_known == cost_complete
                });
                if let Some(index) = index {
                    matched[index] = true;
                    counters.observe(raw);
                } else if !has_source.contains(source) {
                    counters.observe(raw);
                }
            }
        }
        for (index, row) in ledger.iter().enumerate() {
            if !matched[index] {
                counters.observe_ledger(row);
            }
        }
        return Some(counters.finish());
    }
    if let Some(receipt) = receipt {
        let mut counters = Counters::default();
        let mut phases = billed_phase_values(receipt).peekable();
        if phases.peek().is_some() {
            for (_, phase) in phases {
                counters.observe(phase);
            }
            return Some(counters.finish());
        }
        if let Some(usage) = legacy_usage(receipt) {
            counters.observe(usage);
            return Some(counters.finish());
        }
    }
    from_columns(run.tokens_in, run.tokens_out, run.cost_usd)
}

// Historical rows can predate worker receipts or have only some columns set.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn from_columns(
    input: Option<i64>,
    output: Option<i64>,
    cost_usd: Option<f64>,
) -> Option<(TokenUsage, RunUsageStatus)> {
    if input.is_none() && output.is_none() && cost_usd.is_none() {
        return None;
    }
    let mut counters = Counters::default();
    counters
        .input
        .add(input.and_then(|v| v.try_into().ok()), true);
    counters
        .output
        .add(output.and_then(|v| v.try_into().ok()), true);
    let cost = cost_usd
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| (value * 1_000_000.0).round() as u64);
    counters.cost.add(cost, true);
    Some(counters.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use UsageCompleteness::{Known, Partial, Unknown};
    use serde_json::json;

    #[test]
    fn legacy_zero_missing_and_partial_counters_remain_distinct() {
        assert!(from_columns(None, None, None).is_none());
        let (usage, status) = from_columns(Some(0), None, Some(0.0)).unwrap();
        assert_eq!(usage, TokenUsage::default());
        assert_eq!(status.input_tokens, Known);
        assert_eq!(status.output_tokens, Unknown);
        assert_eq!(status.cost_micros, Known);
        let mut counters = Counters::default();
        counters.observe(
            &json!({"input_tokens":0,"output_tokens":9,"tokens_known":false,
            "cost_known":true,"cost_micros":"unknown"}),
        );
        let (usage, status) = counters.finish();
        assert_eq!(usage.output_tokens, 9);
        assert_eq!(status.input_tokens, Partial);
        assert_eq!(status.output_tokens, Partial);
        assert_eq!(status.cost_micros, Unknown);
    }

    #[test]
    fn completeness_is_independent_for_each_side_and_across_all_phases() {
        let mut counters = Counters::default();
        counters.observe(&json!({"input_tokens":10,"output_tokens":4,"tokens_known":false,
            "input_tokens_known":false,"output_tokens_known":true,"cost_micros":3,"cost_known":false}));
        counters.observe(&json!({"input_tokens":0,"output_tokens":7,"cost_micros":5}));
        let (usage, status) = counters.finish();
        assert_eq!(usage.input_tokens, 10);
        assert_eq!(usage.output_tokens, 11);
        assert_eq!(usage.cost_micros, 8);
        assert_eq!(status.input_tokens, Partial);
        assert_eq!(status.output_tokens, Known);
        assert_eq!(status.cost_micros, Partial);
    }
}
