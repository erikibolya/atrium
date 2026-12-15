//! Simple spend-limit evaluation over integer micro-units.
//!
//! Money is represented as integer micro-units (`cost_micros`) rather than floating point. This
//! module intentionally covers a single spend limit; project/daily/task budgets compose it.

use serde::{Deserialize, Serialize};

/// Result of comparing spend with a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetEvaluation {
    /// Spend observed so far, in integer micro-units.
    pub spent_micros: u64,
    /// Configured limit, in integer micro-units.
    pub limit_micros: u64,
}

impl BudgetEvaluation {
    /// True when spend is within the limit (`spent <= limit`).
    #[must_use]
    pub const fn is_within_budget(&self) -> bool {
        self.spent_micros <= self.limit_micros
    }

    /// True when spend exceeds the limit (`spent > limit`).
    #[must_use]
    pub const fn is_over_budget(&self) -> bool {
        self.spent_micros > self.limit_micros
    }

    /// Amount by which spend exceeds the limit, or zero when still within budget.
    #[must_use]
    pub const fn over_by_micros(&self) -> u64 {
        self.spent_micros.saturating_sub(self.limit_micros)
    }

    /// Remaining spend before the limit is exceeded (zero when over budget).
    #[must_use]
    pub const fn remaining_micros(&self) -> u64 {
        self.limit_micros.saturating_sub(self.spent_micros)
    }
}

/// Evaluates spend against a limit.
///
/// Spending exactly up to the limit is still within budget; exceeding it is over budget.
#[must_use]
pub const fn evaluate_budget(spent_micros: u64, limit_micros: u64) -> BudgetEvaluation {
    BudgetEvaluation {
        spent_micros,
        limit_micros,
    }
}
