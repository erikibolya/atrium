//! Persist run usage inside the worker result transaction.
//!
//! Settle the original receipt before any hook can replace a malformed payload,
//! finish an orchestrator plan, or reserve capacity for a retry or child task.

use atrium_core::ReviewFeedbackLimits;
use atrium_core::budget::ReportedUsage;
use serde_json::Value;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::audit::AuditActor;
use crate::budgets::error::BudgetActor;
use crate::budgets::ledger::{RunPhaseUsage, record_run_phase_usage_in_tx};
use crate::queue::{
    CommandCompletionHook, CommandKind, CompletionContext, CompletionHookFuture, QueueActor,
    QueueError,
};
use crate::runs::RunsCompletionHook;

/// Transactional completion hook that wraps P2-06's run/review lifecycle and records spend.
#[derive(Debug, Clone, Default)]
pub struct BudgetSpendCompletionHook<H = RunsCompletionHook> {
    inner: H,
}

impl<H> BudgetSpendCompletionHook<H> {
    pub(crate) const fn wrapping(inner: H) -> Self {
        Self { inner }
    }
}

impl BudgetSpendCompletionHook {
    /// Creates the hook with default P2-06 review limits.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: RunsCompletionHook::new(),
        }
    }

    /// Overrides the review-feedback limits forwarded to the wrapped P2-06 hook.
    #[must_use]
    pub const fn with_review_limits(mut self, limits: ReviewFeedbackLimits) -> Self {
        self.inner = self.inner.with_review_limits(limits);
        self
    }

    /// Returns the wrapped P2-06 hook configuration.
    #[must_use]
    pub const fn config(&self) -> crate::review::policy::ReviewPolicyConfig {
        self.inner.config()
    }
}

fn parse_optional_u64(value: Option<&Value>) -> Option<u64> {
    value.and_then(Value::as_u64)
}

/// Older clients sent only the combined flag, or no flags. A newer client
/// can identify a complete side of a partial observation. A malformed flag
/// or contradictory claim cannot turn a subtotal into a known total.
pub(crate) fn token_completeness(value: &Value) -> (bool, bool) {
    let combined = value.get("tokens_known");
    if combined.is_some_and(|flag| !flag.is_boolean()) {
        return (false, false);
    }
    let side = |field: &str| value.get(field).or(combined).is_none_or(|v| v == true);
    let input = side("input_tokens_known");
    let output = side("output_tokens_known");
    if input && output && combined.is_some_and(|v| v == false) {
        return (false, false);
    }
    (input, output)
}

pub(crate) fn parse_reported_usage_with_flags(value: &Value) -> (ReportedUsage, bool, bool) {
    let Some(object) = value.as_object() else {
        return (ReportedUsage::UNKNOWN, false, false);
    };
    // Explicit numeric values (including zero) are known consumption subtotals. Missing/null/
    // malformed values stay `None` (unknown) even when a legacy/conflicting boolean flag claims
    // otherwise. Completeness is tracked independently so a partial subtotal with one missing
    // step/side is retained with its incomplete flag instead of being discarded.
    let cost_micros = parse_optional_u64(object.get("cost_micros"));
    let cost_complete = cost_micros.is_some() && object.get("cost_known").is_none_or(|v| v == true);
    // Numeric token fields are known consumption subtotals independently of the completeness
    // flag (including an explicit numeric zero); missing/null values stay `None`. The flag only
    // records whether both token counters are complete totals.
    let input_tokens = parse_optional_u64(object.get("input_tokens"));
    let output_tokens = parse_optional_u64(object.get("output_tokens"));
    let tokens_complete = input_tokens.is_some()
        && output_tokens.is_some()
        && token_completeness(value) == (true, true);
    (
        ReportedUsage {
            input_tokens,
            output_tokens,
            cost_micros,
        },
        cost_complete,
        tokens_complete,
    )
}

#[cfg(test)]
fn parse_reported_usage_object(value: &Value) -> ReportedUsage {
    parse_reported_usage_with_flags(value).0
}

// Both settlement and read models use exactly these billed sources. Other
// statistics in ai_usage must never create a charge or inflate a subtotal.
pub(crate) fn billed_phase_values(value: &Value) -> impl Iterator<Item = (&'static str, &Value)> {
    value
        .pointer("/result/agent/stats/ai_usage")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(_, raw)| raw.is_object())
        .filter_map(|(phase, raw)| match phase.as_str() {
            "agent" => Some(("run_usage", raw)),
            "reviewer" => Some(("reviewer_usage", raw)),
            _ => None,
        })
}

fn phase_usage_from_stored_result(value: &Value) -> Option<Vec<RunPhaseUsage>> {
    let mut usages = Vec::new();
    for (source, raw) in billed_phase_values(value) {
        let (usage, cost_complete, tokens_complete) = parse_reported_usage_with_flags(raw);
        usages.push(RunPhaseUsage {
            source: source.to_owned(),
            usage,
            cost_complete,
            tokens_complete,
        });
    }
    (!usages.is_empty()).then_some(usages)
}

pub(crate) fn legacy_usage(value: &Value) -> Option<&Value> {
    value
        .get("usage")
        .filter(|value| !value.is_null())
        .or_else(|| {
            value
                .pointer("/result/agent/usage")
                .filter(|value| !value.is_null())
        })
}

fn legacy_reported_phase_usage(value: &Value, source: &str) -> Option<RunPhaseUsage> {
    let raw = legacy_usage(value)?;
    let (usage, cost_complete, tokens_complete) = parse_reported_usage_with_flags(raw);
    Some(RunPhaseUsage {
        source: source.to_owned(),
        usage,
        cost_complete,
        tokens_complete,
    })
}

/// Records run usage spend for a completed `run_task` command inside the completion transaction.
///
/// Supports both the legacy single `usage` envelope and richer per-phase `ai_usage` metadata
/// (agent + reviewer) that preserves explicit zero values versus missing/unknown values.
///
/// Returns the stored ledger entry ids/outcomes for new or replayed entries. Non-run-task
/// commands and commands without a run id are ignored.
///
/// # Errors
///
/// Returns [`QueueError`] when handoff, task/run consistency or ledger persistence fails.
pub async fn record_spend_after_run_completion(
    tx: &mut Transaction<'_, Postgres>,
    context: &CompletionContext,
) -> Result<Option<(Uuid, bool)>, QueueError> {
    if context.kind != CommandKind::RunTask {
        return Ok(None);
    }
    let Some(run_id) = context.run_id else {
        return Ok(None);
    };
    let attempt: Option<i32> = sqlx::query_scalar("SELECT attempt_number FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(attempt) = attempt else {
        return Ok(None);
    };
    let attempt =
        u32::try_from(attempt).map_err(|_| QueueError::CorruptRow("run attempt number"))?;
    let actor = context
        .worker_id
        .map_or_else(BudgetActor::system, |id| BudgetActor {
            audit_actor: AuditActor::worker(id),
            queue_actor: QueueActor::Worker(id),
            request_context: None,
        });
    if let Some(usages) = phase_usage_from_stored_result(&context.stored_result) {
        let outcomes = record_run_phase_usage_in_tx(
            tx,
            context.project_id,
            context.task_id,
            run_id,
            attempt,
            &usages,
            context.recorded_at,
            Some(actor),
        )
        .await?;
        let first = outcomes.first().map(|outcome| {
            (
                outcome.entry.id,
                outcomes.iter().all(|entry| entry.replayed),
            )
        });
        return Ok(first);
    }
    // Unknown usage is reserved for a call that could have happened. A worker
    // can explicitly confirm that no session started. Always prefer reported
    // counters or a session over that assertion, including on legacy workers.
    let result = &context.stored_result["result"];
    if confirmed_no_session(&context.stored_result)
        || (no_session_evidence(&context.stored_result)
            && result["reviewer"].is_null()
            && result["failure"]["diagnostics"]
                .get("model_session_started")
                .is_none()
            && crate::queue::tx::verified_existing_head(tx, run_id)
                .await?
                .is_some())
    {
        crate::budgets::release_reservations_for_run_in_tx(
            tx,
            run_id,
            "completed",
            context.recorded_at,
        )
        .await
        .map_err(QueueError::from)?;
        return Ok(None);
    }
    let usage = legacy_reported_phase_usage(&context.stored_result, "run_usage")
        .unwrap_or_else(|| RunPhaseUsage::from_usage("run_usage", ReportedUsage::UNKNOWN));
    let outcomes = record_run_phase_usage_in_tx(
        tx,
        context.project_id,
        context.task_id,
        run_id,
        attempt,
        &[usage],
        context.recorded_at,
        Some(actor),
    )
    .await?;
    let outcome = outcomes
        .into_iter()
        .next()
        .ok_or(QueueError::CorruptRow("spend ledger outcome"))?;
    Ok(Some((outcome.entry.id, outcome.replayed)))
}

// A failure can carry diagnostics at the run, command and reviewer levels.
// The copies may have been produced at different phases of the same run.
pub(crate) fn no_session_evidence(envelope: &Value) -> bool {
    envelope["status"] == "failed"
        && envelope["usage"].is_null()
        && envelope["result"]["agent"].is_null()
        && [
            &envelope["result"]["failure"]["diagnostics"],
            &envelope["error"]["details"],
            &envelope["result"]["reviewer"]["failure"]["details"],
        ]
        .into_iter()
        .all(|details| {
            details
                .get("model_session_started")
                .is_none_or(|started| started == false)
                && ["session_id", "reviewer_session_id", "usage", "ai_usage"]
                    .iter()
                    .all(|name| details[*name].is_null())
                && details
                    .get("reviewer_attempts")
                    .is_none_or(|value| value.as_u64() == Some(0))
                && details
                    .get("reviewer_session_ids")
                    .is_none_or(|ids| ids.as_array().is_some_and(Vec::is_empty))
        })
}

fn confirmed_no_session(envelope: &Value) -> bool {
    let result = &envelope["result"];
    let reviewer = &result["reviewer"];
    result["failure"]["diagnostics"]["model_session_started"] == false
        && no_session_evidence(envelope)
        && (reviewer.is_null()
            || (reviewer["failure"].is_object()
                && ["session_id", "model", "verdict", "feedback", "summary"]
                    .iter()
                    .all(|field| reviewer[*field].is_null())
                && reviewer
                    .get("findings")
                    .is_none_or(|items| items.as_array().is_some_and(Vec::is_empty))))
}

/// Settles usage carried by a late/rejected worker result that can no longer complete its
/// command (lease expired or command was cancelled), preserving consumption without double count.
///
/// Only entries with actual reported usage metadata are appended; a result without usage does not
/// fabricate an unknown row on a rejected delivery. Replaying the same late delivery is idempotent
/// through the shared ledger keys and consumes no active reservation twice.
///
/// # Errors
///
/// Returns validation, conflict, not-found or database errors.
pub(crate) async fn settle_late_run_usage_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Option<Uuid>,
    stored_result: &Value,
    occurred_at: OffsetDateTime,
    worker_id: Option<Uuid>,
) -> Result<bool, crate::budgets::error::BudgetError> {
    let Some(run_id) = run_id else {
        return Ok(false);
    };
    let usages = if let Some(usages) = phase_usage_from_stored_result(stored_result) {
        usages
    } else if let Some(usage) = legacy_reported_phase_usage(stored_result, "run_usage") {
        vec![usage]
    } else {
        return Ok(false);
    };
    let attempt: Option<i32> =
        sqlx::query_scalar("SELECT attempt_number FROM runs WHERE id = $1 AND task_id = $2")
            .bind(run_id)
            .bind(task_id)
            .fetch_optional(tx.as_mut())
            .await?;
    let Some(attempt) = attempt else {
        return Ok(false);
    };
    let attempt =
        u32::try_from(attempt).map_err(|_| crate::budgets::error::BudgetError::CorruptRow)?;
    let actor = worker_id.map_or_else(BudgetActor::system, |id| BudgetActor {
        audit_actor: AuditActor::worker(id),
        queue_actor: QueueActor::Worker(id),
        request_context: None,
    });
    record_run_phase_usage_in_tx(
        tx,
        project_id,
        task_id,
        run_id,
        attempt,
        &usages,
        occurred_at,
        Some(actor),
    )
    .await?;
    Ok(true)
}

impl<H: CommandCompletionHook> CommandCompletionHook for BudgetSpendCompletionHook<H> {
    fn on_completed<'a>(
        &'a self,
        context: &'a CompletionContext,
        tx: &'a mut Transaction<'_, Postgres>,
    ) -> CompletionHookFuture<'a> {
        Box::pin(async move {
            // Settle actual usage and consume the run reservation before the run/review lifecycle
            // evaluates any retry admission. Retries requeue through `enqueue_run_task_in_tx`
            // inside `inner`, and its budget gate must observe the newly recorded spend plus the
            // released reservation instead of admitting based on stale pre-settlement totals.
            let _ = record_spend_after_run_completion(tx, context).await?;
            self.inner.on_completed(context, tx).await?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn no_session_requires_explicit_consistent_failure_evidence() {
        let failed = json!({
            "status":"failed",
            "error":{"details":{"model_session_started":false}},
            "result":{
                "failure":{"diagnostics":{"model_session_started":false}},
                "reviewer":{"failure":{"code":"reviewer_config_failed","details":{}},"findings":[]}
            }
        });
        assert!(confirmed_no_session(&failed));
        for (path, value) in [
            ("/status", json!("succeeded")),
            (
                "/result/failure/diagnostics/model_session_started",
                json!(null),
            ),
            (
                "/result/failure/diagnostics/model_session_started",
                json!("false"),
            ),
            ("/result/reviewer/session_id", json!("session")),
            ("/result/reviewer/model", json!("actual/model")),
            ("/result/reviewer/verdict", json!("approve")),
            (
                "/result/reviewer/findings",
                json!([{"message":"a real review"}]),
            ),
            ("/result/reviewer/feedback", json!("changes requested")),
            ("/result/reviewer/summary", json!("finished")),
            ("/result/failure/diagnostics/session_id", json!("session")),
            ("/error/details/session_id", json!("session")),
            ("/error/details/model_session_started", json!(true)),
            ("/error/details/reviewer_attempts", json!(1)),
            ("/error/details/usage", json!({"cost_micros": 0})),
            (
                "/result/reviewer/failure/details/session_id",
                json!("session"),
            ),
            (
                "/result/reviewer/failure/details/reviewer_session_ids",
                json!(["session"]),
            ),
            (
                "/result/reviewer/failure/details/model_session_started",
                json!(true),
            ),
            ("/result/failure/diagnostics/reviewer_attempts", json!(1)),
            (
                "/result/failure/diagnostics/reviewer_session_ids",
                json!(["session"]),
            ),
            ("/result/agent", json!({"session_id":"session"})),
            ("/usage", json!({"cost_micros":0})),
        ] {
            let mut other = failed.clone();
            let (parent, field) = path.rsplit_once('/').unwrap();
            other.pointer_mut(parent).unwrap()[field] = value;
            assert!(!confirmed_no_session(&other), "conflicting field {path}");
        }
    }

    #[test]
    fn parse_reported_usage_keeps_zero_and_missing_cost_distinct() {
        let missing = parse_reported_usage_object(&json!({
            "input_tokens": 10,
            "output_tokens": 5,
            "cost_micros": null,
            "cost_known": false,
            "tokens_known": true
        }));
        assert_eq!(
            missing,
            ReportedUsage {
                input_tokens: Some(10),
                output_tokens: Some(5),
                cost_micros: None,
            }
        );

        let flagged_missing = parse_reported_usage_object(&json!({
            "input_tokens": 10,
            "output_tokens": 5,
            "cost_micros": null,
            "cost_known": true
        }));
        assert_eq!(
            flagged_missing.cost_micros, None,
            "missing cost must not be fabricated as known zero"
        );

        let malformed = parse_reported_usage_object(&json!({
            "input_tokens": 10,
            "output_tokens": 5,
            "cost_micros": "unknown",
            "cost_known": true
        }));
        assert_eq!(malformed.cost_micros, None);

        let zero = parse_reported_usage_object(&json!({
            "input_tokens": 0,
            "output_tokens": 0,
            "cost_micros": 0,
            "cost_known": true,
            "tokens_known": true
        }));
        assert_eq!(zero, ReportedUsage::known(0, 0, 0));

        let partial = parse_reported_usage_object(&json!({
            "input_tokens": 10,
            "output_tokens": null,
            "tokens_known": false,
            "cost_micros": 0
        }));
        assert_eq!(
            (
                partial.input_tokens,
                partial.output_tokens,
                partial.cost_micros
            ),
            (Some(10), None, Some(0)),
            "known partial token consumption is preserved while the missing side stays unknown"
        );
        assert!(!partial.tokens_known());
        assert_eq!(partial.total_tokens(), None);

        let (known_zero_subtotal, _, tokens_complete) = parse_reported_usage_with_flags(&json!({
            "input_tokens": 10,
            "output_tokens": 0,
            "tokens_known": false,
            "cost_micros": 5
        }));
        assert_eq!(
            (
                known_zero_subtotal.input_tokens,
                known_zero_subtotal.output_tokens,
                known_zero_subtotal.cost_micros
            ),
            (Some(10), Some(0), Some(5)),
            "a reported numeric zero subtotal survives independently of the incomplete flag"
        );
        assert!(!tokens_complete);

        let (known_zero_both, _, tokens_complete) = parse_reported_usage_with_flags(&json!({
            "input_tokens": 0,
            "output_tokens": 0,
            "tokens_known": false
        }));
        assert_eq!(known_zero_both.input_tokens, Some(0));
        assert_eq!(known_zero_both.output_tokens, Some(0));
        assert!(!tokens_complete);

        let missing_tokens = parse_reported_usage_object(&json!({
            "input_tokens": null,
            "output_tokens": null,
            "tokens_known": false
        }));
        assert_eq!(missing_tokens.input_tokens, None);
        assert_eq!(missing_tokens.output_tokens, None);
    }

    #[test]
    fn legacy_usage_keeps_known_subtotals_separate_from_completeness_flags() {
        let phase = legacy_reported_phase_usage(
            &json!({
                "usage": {
                    "input_tokens": 140,
                    "output_tokens": 20,
                    "cost_micros": 30,
                    "cost_known": false,
                    "tokens_known": false
                }
            }),
            "run_usage",
        )
        .expect("legacy usage");
        assert_eq!(
            (
                phase.usage.input_tokens,
                phase.usage.output_tokens,
                phase.usage.cost_micros
            ),
            (Some(140), Some(20), Some(30))
        );
        assert!(!phase.cost_complete);
        assert!(!phase.tokens_complete);
        assert_eq!(phase.source, "run_usage");

        let agent_phase = legacy_reported_phase_usage(
            &json!({
                "result": {
                    "agent": {
                        "usage": {
                            "input_tokens": 0,
                            "output_tokens": 0,
                            "cost_micros": 0,
                            "cost_known": true,
                            "tokens_known": true
                        }
                    }
                }
            }),
            "run_usage",
        )
        .expect("legacy agent usage");
        assert_eq!(agent_phase.usage, ReportedUsage::known(0, 0, 0));
        assert!(agent_phase.cost_complete);
        assert!(agent_phase.tokens_complete);
    }

    #[test]
    fn parse_reported_usage_keeps_known_subtotals_separate_from_completeness() {
        let (usage, cost_complete, tokens_complete) = parse_reported_usage_with_flags(&json!({
            "input_tokens": 140,
            "output_tokens": 20,
            "cost_micros": 30,
            "cost_known": false,
            "tokens_known": false
        }));
        assert_eq!(
            (usage.input_tokens, usage.output_tokens, usage.cost_micros),
            (Some(140), Some(20), Some(30)),
            "known consumption subtotals must survive incomplete flags"
        );
        assert!(!cost_complete);
        assert!(!tokens_complete);
    }

    #[test]
    fn incomplete_side_or_invalid_flag_never_confirms_a_complete_ledger_entry() {
        let known = json!({"input_tokens":100, "output_tokens":3, "cost_micros":0});
        for field in [
            "input_tokens_known",
            "output_tokens_known",
            "tokens_known",
            "cost_known",
        ] {
            for flag in [json!(false), json!("yes"), Value::Null] {
                let mut raw = known.clone();
                raw[field] = flag;
                let (usage, cost, tokens) = parse_reported_usage_with_flags(&raw);
                assert_eq!(usage.input_tokens, Some(100));
                assert_eq!(usage.output_tokens, Some(3));
                assert_eq!(usage.cost_micros, Some(0));
                assert_eq!(
                    (cost, tokens),
                    (field != "cost_known", field == "cost_known"),
                    "{raw}"
                );
            }
        }
    }

    #[test]
    fn phase_usage_ignores_unknown_non_usage_metadata_keys() {
        let usages = phase_usage_from_stored_result(&json!({
            "result": {
                "agent": {
                    "stats": {
                        "ai_usage": {
                            "agent": {
                                "input_tokens": 140,
                                "output_tokens": 20,
                                "cost_micros": null,
                                "cost_known": false,
                                "tokens_known": true
                            },
                            "reviewer": {
                                "input_tokens": 30,
                                "output_tokens": 10,
                                "cost_micros": 0,
                                "cost_known": true,
                                "tokens_known": true
                            },
                            "metadata": {
                                "input_tokens": 999_999,
                                "output_tokens": 999_999,
                                "cost_micros": 999_999,
                                "cost_known": true,
                                "tokens_known": true
                            },
                            "notes": "not a usage phase"
                        }
                    }
                }
            }
        }))
        .expect("phase usage");
        assert_eq!(usages.len(), 2);
        assert_eq!(usages[0].source, "run_usage");
        assert_eq!(usages[0].usage.input_tokens, Some(140));
        assert!(!usages[0].cost_complete);
        assert!(usages[0].tokens_complete);
        assert_eq!(usages[1].source, "reviewer_usage");
        assert_eq!(usages[1].usage.cost_micros, Some(0));
        assert!(usages[1].cost_complete);
    }
}
