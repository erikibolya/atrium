//! Read-only projection of completed task receipts. A later reviewer, merge or
//! configuration failure does not describe the outcome of the verify command.

use std::collections::HashMap;

use atrium_contracts::common::TokenUsage;
use atrium_contracts::runs::{RunUsageStatus, VerifyResultView};
use atrium_core::FailureReason;
use serde::Deserialize;
use serde_json::Value;
use sqlx::PgExecutor;
use sqlx::types::Json;
use tokio_stream::StreamExt;
use uuid::Uuid;

use super::evidence::{redact_bounded, runtime_model_evidence, verify_output};
use crate::queue::{MAX_VERIFY_OUTPUT_CHARS, RunRecord};

mod usage;

pub(crate) struct RunProjection {
    pub verify: Option<VerifyResultView>,
    pub usage: Option<TokenUsage>,
    pub usage_status: Option<RunUsageStatus>,
}

// Read every billed observation for this attempt. A published receipt can
// confirm only one of several same-phase model calls; late deliveries can
// settle after server cancellation without publishing a receipt.
const RUN_SOURCES: &str = "
    SELECT selected.id, latest.result,
        (
            SELECT jsonb_agg(jsonb_build_object(
                'source', s.source, 'tokens_in', s.tokens_in,
                'tokens_out', s.tokens_out, 'cost_micros', s.cost_micros,
                'tokens_known', s.tokens_known, 'cost_known', s.cost_known)
                ORDER BY s.created_at, s.id)
            FROM spend_ledger s JOIN runs r ON r.id=s.run_id
            WHERE s.run_id=selected.id AND s.task_id=r.task_id AND s.attempt=r.attempt_number
              AND s.source IN ('run_usage','reviewer_usage')
            HAVING count(*) > 0
        ) AS ledger_usage
    FROM unnest($1::uuid[]) AS selected(id)
    LEFT JOIN LATERAL (
        SELECT result FROM worker_commands
        WHERE run_id=selected.id AND kind='run_task' AND result IS NOT NULL
        ORDER BY created_at DESC, id DESC LIMIT 1
    ) latest ON true";

/// One billed model-call or phase observation stored for this attempt.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct LedgerUsage {
    pub source: String,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cost_micros: u64,
    pub tokens_known: bool,
    pub cost_known: bool,
}

#[derive(sqlx::FromRow)]
struct RunSource {
    id: Uuid,
    result: Option<Value>,
    ledger_usage: Option<Json<Vec<LedgerUsage>>>,
}

impl RunSource {
    fn project(&self, run: &RunRecord, output_limit: usize) -> RunProjection {
        let receipt = self.result.as_ref();
        // Synthetic historical fixtures store just the inner payload. Real
        // worker receipts carry lease_id; server recovery receipts carry only
        // the lease failure. Both use the settled ledger for this attempt.
        let use_ledger = receipt.is_none_or(|value| {
            value.get("lease_id").is_some_and(|id| !id.is_null())
                || (!value
                    .as_object()
                    .is_some_and(|obj| obj.contains_key("lease_id"))
                    && matches!(
                        value.get("failure_reason").and_then(Value::as_str),
                        Some("lease_expired" | "lease_lost")
                    ))
        });
        let ledger = if use_ledger {
            self.ledger_usage
                .as_ref()
                .map_or(&[][..], |Json(rows)| rows.as_slice())
        } else {
            &[]
        };
        let (usage, usage_status) = usage::project(run, receipt, ledger).unzip();
        RunProjection {
            verify: verify_result(run, receipt, output_limit),
            usage,
            usage_status,
        }
    }
}

pub(crate) async fn load_run(
    conn: impl PgExecutor<'_>,
    run: &RunRecord,
    output_limit: usize,
) -> Result<(RunProjection, Option<Value>), sqlx::Error> {
    let source = sqlx::query_as::<_, RunSource>(RUN_SOURCES)
        .bind([run.id].as_slice())
        .fetch_one(conn)
        .await?;
    Ok((source.project(run, output_limit), source.result))
}

/// Only fetch receipts for the authorized page. Stream the rows so a page of
/// large results does not keep every agent report and Git list in memory.
pub(crate) async fn page_results(
    conn: impl PgExecutor<'_>,
    runs: &[RunRecord],
    output_limit: usize,
) -> Result<HashMap<Uuid, RunProjection>, sqlx::Error> {
    let selected: HashMap<_, _> = runs.iter().map(|run| (run.id, run)).collect();
    let mut projections = HashMap::with_capacity(runs.len());
    if selected.is_empty() {
        return Ok(projections);
    }
    let mut rows = sqlx::query_as::<_, RunSource>(RUN_SOURCES)
        .bind(selected.keys().copied().collect::<Vec<_>>())
        .fetch(conn);
    while let Some(source) = rows.try_next().await? {
        if let Some(run) = selected.get(&source.id) {
            projections.insert(source.id, source.project(run, output_limit));
        }
    }
    Ok(projections)
}

/// Read only known envelope shapes. Never search arbitrary agent statistics,
/// error details or other nested objects for evidence of verification.
pub(super) fn task_result(value: &Value) -> &Value {
    let mut inner = value;
    while let Some(next) = ["result", "run_task", "payload"]
        .into_iter()
        .filter_map(|key| inner.get(key))
        .find(|child| child.is_object())
    {
        inner = next;
    }
    inner
}

#[derive(Default)]
pub(crate) struct ResultFields {
    pub changed_files: Vec<String>,
    pub diff_stat: Option<String>,
    pub summary: Option<String>,
    pub reviewer_summary: Option<String>,
    pub agent_model: Option<String>,
    pub reviewer_model: Option<String>,
}

pub(crate) fn result_fields(result: &Value) -> ResultFields {
    let inner = task_result(result);
    let summary = |value: &Value| {
        value
            .get("summary")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| redact_bounded(text, 4_000))
    };
    let model = |role: &str| runtime_model_evidence(inner.get(role)?.get("model")?.as_str());
    ResultFields {
        changed_files: inner
            .get("changed_files")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .take(200)
            .map(|item| redact_bounded(item, 512))
            .collect(),
        diff_stat: inner
            .get("diff_stat")
            .or_else(|| inner.get("diff_summary"))
            .and_then(Value::as_str)
            .map(|text| redact_bounded(text, 4_000)),
        summary: summary(inner),
        reviewer_summary: inner.get("reviewer").and_then(summary),
        agent_model: model("agent"),
        reviewer_model: model("reviewer"),
    }
}

/// The receipt survives pre-fix transitions which overwrote `runs.verify_output`
/// with a diagnostic. Recover even an explicitly empty output without changing
/// the stored receipt or the verification/review gates.
pub(crate) fn verify_result(
    run: &RunRecord,
    result: Option<&Value>,
    output_limit: usize,
) -> Option<VerifyResultView> {
    let inner = result.map(task_result);
    let nested = inner.and_then(|value| value.get("verify"));
    let verify = nested.filter(|value| value.is_object());
    let has_step =
        verify.is_some() || run.verify_command.is_some() || run.verify_exit_code.is_some();
    if !has_step
        && (run.verify_output.is_none()
            || run.failure_reason.is_some_and(|reason| {
                !matches!(
                    reason,
                    FailureReason::VerifyFailed | FailureReason::VerificationUnavailable
                )
            }))
    {
        return None;
    }
    // Historical receipts used flat timing fields. A nested step is authoritative
    // even if some of its fields are missing; never mix timings from other phases.
    let metadata = nested.or(inner);
    let flag = |name: &str| metadata?.get(name)?.as_bool();
    let timed_out = flag("timed_out");
    let duration_ms = metadata.and_then(|m| m.get("duration_ms")?.as_u64());
    let command = run
        .verify_command
        .as_deref()
        .or_else(|| verify?.get("command")?.as_str())
        .map(|text| redact_bounded(text.trim(), 4_000));
    let exit_code = run
        .verify_exit_code
        .or_else(|| i32::try_from(verify?.get("exit_code")?.as_i64()?).ok());
    // A partial step in a failed receipt cannot establish what the command
    // printed: older transitions wrote a later diagnostic into the column.
    // Flat receipts relied on the column, as did verify-only failures.
    let column_output = match (nested, run.failure_reason) {
        (Some(_), Some(reason))
            if !matches!(
                reason,
                FailureReason::VerifyFailed | FailureReason::VerificationUnavailable
            ) =>
        {
            None
        }
        _ => run.verify_output.as_deref(),
    };
    let mut output_truncated = flag("output_truncated");
    let output = verify
        .and_then(|v| v.get("output")?.as_str())
        .or(column_output)
        .filter(|_| output_limit > 0)
        .map(|text| {
            let (output, truncated) =
                verify_output(text, output_limit.min(MAX_VERIFY_OUTPUT_CHARS));
            if truncated {
                output_truncated = Some(true);
            }
            output
        });
    Some(VerifyResultView {
        command,
        exit_code,
        output,
        passed: exit_code == Some(0) && timed_out != Some(true),
        timed_out,
        duration_ms,
        output_truncated,
    })
}
