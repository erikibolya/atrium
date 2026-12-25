//! Subscription observations. Units are Unix milliseconds and hundredths of a percentage point.
//! One conservative shared pool per project plus the separate `OpenCode` Go subscription.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

/// Stable non-identifying key together with the project ID. Never key by worker or model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pool {
    /// Operator-confirmed shared subscription (e.g. ChatGPT/Codex).
    Shared,
    /// `OpenCode` Go subscription.
    Go,
}

/// Independently resetting provider meters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Window {
    /// Five hours.
    Rolling,
    /// Weekly allowance.
    Weekly,
    /// Billing month.
    Monthly,
}

/// One reading. Precision is the scale of the actual display, not an inferred uncertainty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    /// Independent quota window.
    pub window: Window,
    /// Observed percentage used, in basis points.
    pub used_bp: u16,
    /// Manual display increment or fixed automatic storage resolution, in basis points.
    /// Automatic resolution makes no assertion about the provider's rounding error.
    pub step_bp: u16,
    /// Actual time the value was seen.
    pub observed_ms: i64,
    /// Next reset if known.
    pub reset_ms: Option<i64>,
}
impl Reading {
    /// Validate precision and safe timestamp ranges, independently of pair eligibility.
    #[must_use]
    pub fn valid(self, now: i64) -> bool {
        (1..=now).contains(&self.observed_ms)
            && self.used_bp <= 10000
            && matches!(self.step_bp, 1 | 10 | 100)
            && self.used_bp.is_multiple_of(self.step_bp)
            && self
                .reset_ms
                .is_none_or(|t| t > self.observed_ms && t - self.observed_ms <= 32 * 86_400_000)
    }
}

/// Result of automatic collection. Only Available carries automatic readings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// V2 Go meters.
    Available,
    /// Provider has no supported adapter.
    UnsupportedProvider,
    /// Unknown or legacy runtime.
    UnsupportedVersion,
    /// Source unreachable, missing or malformed.
    Unavailable,
    /// Time limit reached.
    Timeout,
    /// Session ended without a complete result.
    Interrupted,
}

/// Boundary of the actual prompt session. If automatic capture failed, readings are manual.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Boundary {
    /// Phase time, distinct from observation/upload time.
    pub at_ms: i64,
    /// Automatic collection outcome, preserved on manual entry.
    pub status: Status,
    /// One per observed window; empty means unknown.
    pub readings: Vec<Reading>,
}

/// Server-derived work type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Aria planning.
    Orchestration,
    /// Independent reviewer after verification.
    Review,
}

/// One subscription measurement per run: the planner for goals, the reviewer for other work.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Phase {
    /// Run bounds constrain possible overlap for dropped boundary reports.
    pub created_ms: i64,
    /// Terminal run time if known.
    pub finished_ms: Option<i64>,
    /// Project scope.
    pub project_id: Uuid,
    /// Task to aggregate across retries.
    pub task_id: Uuid,
    /// Stable phase identity.
    pub run_id: Uuid,
    /// Prompt role.
    pub role: Role,
    /// Dispatched selector, absent when using runtime default.
    pub model: Option<String>,
    /// Shared subscription.
    pub pool: Pool,
    /// May be missing due to upload failure.
    pub before: Option<Boundary>,
    /// May be missing after interruption.
    pub after: Option<Boundary>,
}

/// Account snapshot and estimated task deltas for a single window.
#[derive(Debug, Serialize, Deserialize)]
pub struct Summary {
    /// Project scope.
    pub project_id: Uuid,
    /// Subscription alias.
    pub pool: Pool,
    /// Window represented.
    pub window: Window,
    /// Latest observation, unknown if expired or conflicting.
    pub used_bp: Option<u16>,
    /// Last actual observation.
    pub observed_ms: i64,
    /// Last reported reset.
    pub reset_ms: Option<i64>,
    /// Whether latest source was the Go API.
    pub automatic: bool,
    /// Sum of comparable orchestration deltas.
    pub orchestration_bp: Option<u64>,
    /// Sum of comparable independent review deltas.
    pub review_bp: Option<u64>,
    /// Complete tasks only.
    pub samples: usize,
    /// Median complete task consumption, if supported by at least three tasks.
    pub typical_bp: Option<u64>,
    /// Number of phases excluded from role totals.
    pub excluded: usize,
    /// Number of reset crossings.
    pub resets: usize,
}

fn reading(edge: Option<&Boundary>, window: Window, now: i64) -> Option<Reading> {
    edge?
        .readings
        .iter()
        .find(|r| r.window == window && r.valid(now))
        .copied()
}

fn delta(p: &Phase, a: Reading, b: Reading) -> Option<u64> {
    let start = p.before.as_ref()?;
    let end = p.after.as_ref()?;
    if start.status == Status::Interrupted
        || end.status == Status::Interrupted
        || start.at_ms >= end.at_ms
        || a.observed_ms > start.at_ms
        || b.observed_ms < end.at_ms
        || start.at_ms.abs_diff(a.observed_ms) > 300_000
        || end.at_ms.abs_diff(b.observed_ms) > 300_000
        || a.reset_ms? != b.reset_ms?
        || a.reset_ms? <= b.observed_ms
    {
        return None;
    }
    let diff = b.used_bp.checked_sub(a.used_bp)?;
    let step = a.step_bp.max(b.step_bp);
    (diff >= step).then(|| u64::from(diff / step) * u64::from(step))
}

fn span(p: &Phase, w: Window, now: i64) -> (i64, i64) {
    let start = p.before.as_ref().map_or(p.created_ms, |e| e.at_ms);
    let end = p
        .after
        .as_ref()
        .map_or(p.finished_ms.unwrap_or(i64::MAX), |e| e.at_ms);
    (
        reading(p.before.as_ref(), w, now).map_or(start, |r| start.min(r.observed_ms)),
        reading(p.after.as_ref(), w, now).map_or(end, |r| end.max(r.observed_ms)),
    )
}

// Merge overlapping [observation, reset) intervals in observation order. Even a
// single valid reading can extend a cycle, regardless of phase attribution.
fn cycle_starts<'a>(readings: impl Iterator<Item = &'a Reading>) -> Vec<i64> {
    let mut forecasts: Vec<_> = readings
        .filter_map(|r| Some((r.observed_ms, r.reset_ms?)))
        .collect();
    forecasts.sort_unstable();
    let mut starts = Vec::new();
    let mut end = i64::MIN;
    for (observed, reset) in forecasts {
        if observed >= end {
            starts.push(observed);
        }
        end = end.max(reset);
    }
    starts
}

fn window_summary(mut phases: Vec<&Phase>, window: Window, now: i64) -> Option<Summary> {
    let mut observations = phases
        .iter()
        .flat_map(|p| [&p.before, &p.after])
        .flatten()
        .flat_map(|b| b.readings.iter().map(|r| (r, b.status)))
        .filter(|(r, _)| r.window == window && r.valid(now));
    let (latest, status) = observations.clone().max_by_key(|(r, _)| r.observed_ms)?;
    let cycles = cycle_starts(observations.clone().map(|(r, _)| r));
    let conflict = observations.any(|(r, _)| {
        r.observed_ms == latest.observed_ms
            && (r.used_bp != latest.used_bp || r.reset_ms != latest.reset_ms)
    });
    let mut row = Summary {
        project_id: phases[0].project_id,
        pool: phases[0].pool,
        window,
        used_bp: (!conflict && latest.reset_ms.is_none_or(|t| t > now)).then_some(latest.used_bp),
        observed_ms: latest.observed_ms,
        reset_ms: latest.reset_ms,
        automatic: status == Status::Available,
        orchestration_bp: None,
        review_bp: None,
        samples: 0,
        typical_bp: None,
        excluded: 0,
        resets: 0,
    };
    // An earlier span with a long tail can cover many shorter phases. Look both ways.
    phases.sort_by_key(|p| span(p, window, now));
    let mut previous_end = i64::MIN;
    let mut accounted = vec![0; cycles.len()];
    let mut tasks = BTreeMap::<Uuid, u64>::new();
    let mut incomplete = BTreeSet::new();
    for (i, p) in phases.iter().enumerate() {
        let (start, end) = span(p, window, now);
        let overlap = start < previous_end
            || phases
                .get(i + 1)
                .is_some_and(|next| span(next, window, now).0 < end);
        previous_end = previous_end.max(end);
        let pair =
            reading(p.before.as_ref(), window, now).zip(reading(p.after.as_ref(), window, now));
        if pair.is_some_and(|(a, b)| {
            a.reset_ms.zip(b.reset_ms).is_some_and(|(a, b)| a != b) || b.used_bp < a.used_bp
        }) {
            row.resets += 1;
        }
        let Some(value) = pair.filter(|_| !overlap).and_then(|(a, b)| {
            let value = delta(p, a, b)?;
            // Both readings of an eligible pair contributed the same reset.
            let cycle = cycles
                .partition_point(|&start| start <= a.observed_ms)
                .checked_sub(1)?;
            if a.used_bp < accounted[cycle] {
                return None;
            }
            accounted[cycle] = b.used_bp;
            Some(value)
        }) else {
            row.excluded += 1;
            incomplete.insert(p.task_id);
            continue;
        };
        let total = match p.role {
            Role::Orchestration => &mut row.orchestration_bp,
            Role::Review => &mut row.review_bp,
        };
        *total.get_or_insert(0) += value;
        *tasks.entry(p.task_id).or_default() += value;
    }
    let mut values: Vec<_> = tasks
        .into_iter()
        .filter_map(|(id, v)| (!incomplete.contains(&id)).then_some(v))
        .collect();
    values.sort_unstable();
    row.samples = values.len();
    if values.len() >= 3 {
        row.typical_bp = Some(values[(values.len() - 1) / 2].midpoint(values[values.len() / 2]));
    }
    Some(row)
}

/// Deduplicate run deliveries, then summarize per project, subscription and window.
#[must_use]
pub fn summarize(phases: &[Phase], now: i64) -> Vec<Summary> {
    let mut groups = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for p in phases {
        if seen.insert((p.project_id, p.run_id)) {
            groups
                .entry((p.project_id, p.pool))
                .or_insert_with(Vec::new)
                .push(p);
        }
    }
    groups
        .into_values()
        .flat_map(|group| {
            [Window::Rolling, Window::Weekly, Window::Monthly]
                .into_iter()
                .filter_map(move |w| window_summary(group.clone(), w, now))
        })
        .collect()
}
