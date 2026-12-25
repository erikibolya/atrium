//! Deterministic hiring recommendation calculator.
//!
//! The calculator is a pure function over persisted role evidence (active agents, active runs,
//! ready queue depth and windowed run outcomes). It never reads a clock, database, random source
//! or model output, so the same evidence always yields the same recommendation, rationale,
//! suggested extra agents and confidence.

/// Utilization percentage at or above which a role with queued work is treated as saturated.
pub const HIRING_UTILIZATION_THRESHOLD_PERCENT: f64 = 85.0;
/// Conservative upper bound for suggested extra agents in one recommendation.
pub const MAX_SUGGESTED_EXTRA_AGENTS: u32 = 4;

/// Recommendation outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HiringRecommendationKind {
    /// Sustained demand exceeds current role capacity; adding agents is justified.
    Hire,
    /// Current capacity covers the queue, or there is no queued work.
    NoHire,
}

impl HiringRecommendationKind {
    /// Wire value (`hire` or `no_hire`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hire => "hire",
            Self::NoHire => "no_hire",
        }
    }
}

/// Deterministic confidence label derived from the available evidence sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HiringConfidence {
    /// Little or no observed work.
    Low,
    /// Some capacity or history evidence exists.
    Medium,
    /// Multiple queued tasks, active agents and completed work support the recommendation.
    High,
}

impl HiringConfidence {
    /// Wire value (`low`, `medium` or `high`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// Persisted evidence for one role over the metrics window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HiringEvidence {
    /// Enabled agents assigned to the role.
    pub active_agents: u32,
    /// Active runs (`starting`/`running`/`waiting_for_approval`) for the role.
    pub active_runs: u32,
    /// Ready tasks that still have attempts remaining.
    pub queue_depth: u32,
    /// Succeeded runs in the window.
    pub runs_succeeded: u32,
    /// Failed runs in the window.
    pub runs_failed: u32,
    /// Active runs divided by active agents as a percentage, when known.
    pub utilization_percent: Option<f64>,
}

/// Calculator output.
#[derive(Debug, Clone, PartialEq)]
pub struct HiringRecommendation {
    /// Recommendation outcome.
    pub kind: HiringRecommendationKind,
    /// Fixed English rationale (safe to render directly).
    pub rationale: &'static str,
    /// Suggested extra agents for the role (0 when no hire is recommended).
    pub suggested_extra_agents: u32,
    /// Deterministic confidence label.
    pub confidence: HiringConfidence,
}

fn confidence_for(
    active_agents: u32,
    queue_depth: u32,
    runs_succeeded: u32,
    runs_failed: u32,
) -> HiringConfidence {
    if active_agents > 0 && queue_depth >= 2 && runs_succeeded >= 2 {
        HiringConfidence::High
    } else if active_agents > 0 || runs_succeeded.saturating_add(runs_failed) > 0 {
        HiringConfidence::Medium
    } else {
        HiringConfidence::Low
    }
}

/// Evaluates one role's hiring recommendation from persisted evidence.
#[must_use]
pub fn evaluate_hiring(evidence: &HiringEvidence) -> HiringRecommendation {
    let confidence = confidence_for(
        evidence.active_agents,
        evidence.queue_depth,
        evidence.runs_succeeded,
        evidence.runs_failed,
    );
    if evidence.queue_depth == 0 {
        return HiringRecommendation {
            kind: HiringRecommendationKind::NoHire,
            rationale: "No queued work for this role.",
            suggested_extra_agents: 0,
            confidence,
        };
    }
    if evidence.active_agents == 0 {
        let extra = evidence
            .queue_depth
            .div_ceil(2)
            .clamp(1, MAX_SUGGESTED_EXTRA_AGENTS);
        return HiringRecommendation {
            kind: HiringRecommendationKind::Hire,
            rationale: "Queued work exists for a role with no active agents.",
            suggested_extra_agents: extra,
            confidence: confidence_for(
                0,
                evidence.queue_depth,
                evidence.runs_succeeded,
                evidence.runs_failed,
            ),
        };
    }
    let saturated = evidence.active_runs >= evidence.active_agents
        || evidence
            .utilization_percent
            .is_some_and(|value| value >= HIRING_UTILIZATION_THRESHOLD_PERCENT);
    let queue_exceeds_agents = evidence.queue_depth > evidence.active_agents;
    if saturated || queue_exceeds_agents {
        let extra = evidence
            .queue_depth
            .div_ceil(evidence.active_agents)
            .clamp(1, MAX_SUGGESTED_EXTRA_AGENTS);
        return HiringRecommendation {
            kind: HiringRecommendationKind::Hire,
            rationale: "Queued work exceeds the role's active agent capacity.",
            suggested_extra_agents: extra,
            confidence,
        };
    }
    HiringRecommendation {
        kind: HiringRecommendationKind::NoHire,
        rationale: "Active agent capacity covers the current queue.",
        suggested_extra_agents: 0,
        confidence,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evidence(
        active_agents: u32,
        active_runs: u32,
        queue_depth: u32,
        runs_succeeded: u32,
        runs_failed: u32,
        utilization_percent: Option<f64>,
    ) -> HiringEvidence {
        HiringEvidence {
            active_agents,
            active_runs,
            queue_depth,
            runs_succeeded,
            runs_failed,
            utilization_percent,
        }
    }

    #[test]
    fn empty_queue_is_no_hire_even_without_agents() {
        let result = evaluate_hiring(&evidence(0, 0, 0, 0, 0, None));
        assert_eq!(result.kind, HiringRecommendationKind::NoHire);
        assert_eq!(result.kind.as_str(), "no_hire");
        assert_eq!(result.rationale, "No queued work for this role.");
        assert_eq!(result.suggested_extra_agents, 0);
        assert_eq!(result.confidence, HiringConfidence::Low);
    }

    #[test]
    fn queued_work_without_agents_requests_conservative_extra_agents() {
        let single = evaluate_hiring(&evidence(0, 0, 1, 0, 0, None));
        assert_eq!(single.kind, HiringRecommendationKind::Hire);
        assert_eq!(
            single.rationale,
            "Queued work exists for a role with no active agents."
        );
        assert_eq!(single.suggested_extra_agents, 1);
        assert_eq!(single.confidence, HiringConfidence::Low);

        let many = evaluate_hiring(&evidence(0, 0, 3, 0, 1, None));
        assert_eq!(many.suggested_extra_agents, 2);
        assert_eq!(many.confidence, HiringConfidence::Medium);

        let capped = evaluate_hiring(&evidence(0, 0, 20, 2, 2, None));
        assert_eq!(capped.suggested_extra_agents, MAX_SUGGESTED_EXTRA_AGENTS);
    }

    #[test]
    fn saturated_agent_or_queue_above_agents_recommends_hire() {
        let saturated = evaluate_hiring(&evidence(1, 1, 1, 1, 0, Some(100.0)));
        assert_eq!(saturated.kind, HiringRecommendationKind::Hire);
        assert_eq!(
            saturated.rationale,
            "Queued work exceeds the role's active agent capacity."
        );
        assert_eq!(saturated.suggested_extra_agents, 1);
        assert_eq!(saturated.confidence, HiringConfidence::Medium);

        let strong = evaluate_hiring(&evidence(1, 1, 2, 2, 0, Some(100.0)));
        assert_eq!(strong.confidence, HiringConfidence::High);
        assert_eq!(strong.suggested_extra_agents, 2);

        let high_utilization = evaluate_hiring(&evidence(2, 1, 1, 0, 0, Some(90.0)));
        assert_eq!(high_utilization.kind, HiringRecommendationKind::Hire);

        let queue_only = evaluate_hiring(&evidence(2, 1, 3, 0, 0, Some(50.0)));
        assert_eq!(queue_only.kind, HiringRecommendationKind::Hire);
        assert_eq!(queue_only.suggested_extra_agents, 2);
    }

    #[test]
    fn capacity_covering_queue_is_no_hire_with_medium_confidence() {
        let result = evaluate_hiring(&evidence(2, 1, 1, 4, 0, Some(50.0)));
        assert_eq!(result.kind, HiringRecommendationKind::NoHire);
        assert_eq!(
            result.rationale,
            "Active agent capacity covers the current queue."
        );
        assert_eq!(result.suggested_extra_agents, 0);
        assert_eq!(result.confidence, HiringConfidence::Medium);
    }
}
