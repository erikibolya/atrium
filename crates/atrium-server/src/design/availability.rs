//! Read-only, project-scoped diagnostics. A live probe is advisory: a worker can start
//! `OpenCode` on demand, and `design.generate` has its own static output verifier.
use atrium_contracts::design::{DesignGenerationJobState, DesignGenerationJobView};
use serde_json::json;
use time::Duration;
use uuid::Uuid;

use crate::AppState;
use crate::api::http::database_error;
use crate::error::ApiResult;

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
    let (generation, renderer, gate): (String, bool, Option<String>) = sqlx::query_as(
        r"WITH eligible AS (
            SELECT w.capabilities AS caps, w.stale_build,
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
              )
        )
        SELECT CASE
            WHEN count(*) FILTER (WHERE kinds IS NULL OR kinds ? 'design.generate') = 0
                THEN 'no_generation_worker'
            WHEN bool_and((caps #>> '{opencode_live,online}') IS NOT DISTINCT FROM 'false')
                 FILTER (WHERE kinds IS NULL OR kinds ? 'design.generate')
                THEN 'opencode_offline'
            ELSE 'awaiting_claim' END,
            coalesce(bool_or(NOT stale_build AND (kinds IS NULL OR kinds ? 'design.render')
                AND caps->'renderers' @> jsonb_build_array(jsonb_build_object(
                    'name','static-html','protocol_versions',jsonb_build_array($4::bigint)))), false),
            (SELECT CASE WHEN state <> 'active' THEN 'loop_paused'
                         WHEN only_task_id IS NOT NULL THEN 'task_only' END
             FROM project_loops WHERE project_id = $1)
        FROM eligible",
    )
    .bind(project_id)
    .bind(now)
    .bind(threshold)
    .bind(i64::from(atrium_contracts::renderer::RENDERER_PROTOCOL_VERSION))
    .fetch_one(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    for job in jobs.iter_mut().filter(|job| relevant(job)) {
        let reason = if job.state == DesignGenerationJobState::Queued {
            gate.as_deref().unwrap_or(&generation)
        } else {
            &generation
        };
        job.metadata.insert(
            "availability".into(),
            json!({"generation": reason, "static_html_renderer": renderer}),
        );
    }
    Ok(())
}
