//! Read-only, project-scoped diagnostics. A live probe is advisory: a worker can start
//! `OpenCode` on demand, and `design.generate` has its own static output verifier.
use atrium_contracts::design::{DesignGenerationJobState, DesignGenerationJobView};
use serde_json::json;
use sqlx::{Postgres, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::AppState;
use crate::api::http::database_error;
use crate::error::ApiResult;
use crate::queue::error::QueueError;

// Design commands are project-wide. A team-limited token must not influence
// the decision to use a worker default, even on a legacy task-linked study.
const ELIGIBLE_WORKERS: &str = r"
    SELECT w.capabilities, w.capability_tags, w.stale_build,
           NULLIF(w.capabilities->'command_kinds', '[]'::jsonb) AS kinds
    FROM workers w
    WHERE w.revoked_at IS NULL AND w.status IN ('idle','busy','degraded')
      AND w.last_heartbeat_at >= $3
      AND EXISTS (
          SELECT 1 FROM agent_tokens t
          JOIN agent_token_projects tp ON tp.token_id = t.id
          WHERE t.worker_id = w.id AND tp.project_id = $1 AND t.revoked_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM agent_token_teams tt WHERE tt.token_id = t.id)
            AND (t.expires_at IS NULL OR t.expires_at > $2)
            AND ('worker:claim' = ANY(t.scopes) OR 'worker:*' = ANY(t.scopes))
      )";

/// No workers is an availability issue, not evidence of a missing model. Older
/// workers may still supply a configured default, including in a mixed fleet.
pub(super) async fn requires_explicit_model(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
    threshold: OffsetDateTime,
) -> Result<bool, QueueError> {
    let sql = format!(
        "SELECT coalesce(bool_and('explicit-model-required-v1' = ANY(capability_tags)),false)
         FROM ({ELIGIBLE_WORKERS}) w WHERE kinds IS NULL OR kinds ? 'design.generate'"
    );
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(now)
        .bind(threshold)
        .fetch_one(tx.as_mut())
        .await?)
}

// Shared between claim selection and the read-only queue diagnostic. Use aliases
// `c` (command) and `w` (worker). An omitted catalogue is unknown; an empty one
// explicitly offers no models. A bare model covers all variants of that model.
pub(super) const OFFERS_DESIGN_MODEL: &str = r"(
    c.payload->>'model' IS NULL OR (
        'design-model-v1' = ANY(w.capability_tags) AND (
            w.capabilities #>> '{opencode,models}' IS NULL
            OR (w.capabilities #> '{opencode,models}') ? (c.payload->>'model')
            OR (w.capabilities #> '{opencode,models}') ? split_part(c.payload->>'model', '#', 1)
        )
    )
)";

type Availability = (
    String,
    bool,
    Option<String>,
    Option<i64>,
    Option<Uuid>,
    Vec<Uuid>,
);

pub(super) async fn annotate(
    state: &AppState,
    project_id: Uuid,
    jobs: &mut [DesignGenerationJobView],
) -> ApiResult<()> {
    let relevant = |job: &DesignGenerationJobView| {
        matches!(
            job.state,
            DesignGenerationJobState::Queued | DesignGenerationJobState::Failed
        )
    };
    if !jobs.iter().any(relevant) {
        return Ok(());
    }
    let now = state.auth().now();
    let offline_ms = i64::try_from(state.config().worker_offline_after_ms()).unwrap_or(i64::MAX);
    let threshold = now.saturating_sub(Duration::milliseconds(offline_ms));
    // Keep claim eligibility aligned with the worker API. An empty command list is the
    // legacy wildcard. Renderer registration additionally requires protocol compatibility.
    let commands: Vec<_> = jobs
        .iter()
        .filter_map(|job| job.command_id.map(atrium_contracts::CommandId::as_uuid))
        .collect();
    let sql = format!(
        r"WITH eligible AS ({ELIGIBLE_WORKERS})
        SELECT CASE
            WHEN count(*) FILTER (WHERE kinds IS NULL OR kinds ? 'design.generate') = 0
                THEN 'no_generation_worker'
            WHEN bool_and((capabilities #>> '{{opencode_live,online}}') IS NOT DISTINCT FROM 'false')
                 FILTER (WHERE kinds IS NULL OR kinds ? 'design.generate')
                THEN 'opencode_offline'
            ELSE 'awaiting_claim' END,
            coalesce(bool_or(NOT stale_build AND (kinds IS NULL OR kinds ? 'design.render')
                AND capabilities->'renderers' @> jsonb_build_array(jsonb_build_object(
                    'name','static-html','protocol_versions',jsonb_build_array($4::bigint)))), false),
            (SELECT CASE WHEN state <> 'active' THEN 'loop_paused'
                         WHEN only_task_id IS NOT NULL THEN 'task_only' END
             FROM project_loops WHERE project_id = $1),
            (SELECT revision FROM project_loops WHERE project_id=$1
                AND state IN ('paused','stopped') AND NOT paused_by_schedule
                AND only_task_id IS NULL),
            (SELECT only_generation_job_id FROM project_loops WHERE project_id=$1 AND state='active'),
            ARRAY(SELECT c.id FROM worker_commands c
                  WHERE c.project_id=$1 AND c.id=ANY($5) AND c.status='queued'
                    AND c.payload->>'model' IS NOT NULL AND NOT EXISTS (
                       SELECT 1 FROM eligible w
                       WHERE (w.kinds IS NULL OR w.kinds ? 'design.generate')
                         AND {OFFERS_DESIGN_MODEL}))
        FROM eligible"
    );
    let (generation, renderer, gate, revision, selected, missing): Availability =
        sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(project_id)
            .bind(now)
            .bind(threshold)
            .bind(i64::from(
                atrium_contracts::renderer::RENDERER_PROTOCOL_VERSION,
            ))
            .bind(commands)
            .fetch_one(state.pool())
            .await
            .map_err(|error| database_error(&error))?;
    for job in jobs.iter_mut().filter(|job| relevant(job)) {
        let queued = job.state == DesignGenerationJobState::Queued;
        let reason = if queued && selected.is_some_and(|id| id != job.id.as_uuid()) {
            "generation_only"
        } else if queued {
            let unavailable = generation != "no_generation_worker"
                && job
                    .command_id
                    .is_some_and(|id| missing.contains(&id.as_uuid()));
            gate.as_deref().unwrap_or(if unavailable {
                "designer_model_unavailable"
            } else {
                &generation
            })
        } else {
            &generation
        };
        let mut availability = json!({"generation": reason, "static_html_renderer": renderer});
        if queued && let Some(revision) = revision {
            availability["loop_revision"] = json!(revision);
        }
        if queued && selected == Some(job.id.as_uuid()) {
            availability["selected"] = json!(true);
        }
        job.metadata.insert("availability".into(), availability);
    }
    Ok(())
}
