//! Read-only, project-scoped diagnostics. A live probe is advisory: a worker can start
//! `OpenCode` on demand, and `design.generate` has its own static output verifier.
use atrium_contracts::design::{
    DesignGenerationJobState, DesignGenerationJobView, DesignRenderAvailability,
};
use atrium_contracts::renderer::RENDERER_PROTOCOL_VERSION;
use atrium_contracts::updates::PlatformExpectation;
use atrium_core::budget::{BudgetGateDecision, UnknownCostPolicy};
use serde_json::json;
use sqlx::types::Json;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::http::database_error;
use crate::budgets::{BudgetError, estimate_design_generation_in_tx, gate::compute_gate_in_tx};
use crate::error::ApiResult;
use crate::queue::error::QueueError;

// Use the last assessment only for the build it checked. After a server
// policy change, wait for a heartbeat or an authorized refresh. A renderer
// mismatch excludes manual renders only: static generation is independent.
const CURRENT_BUILDS: &str = r"
    SELECT w.id, w.status, w.revoked_at, w.last_heartbeat_at,
           w.capabilities, w.capability_tags,
           b.design_render_allowed AND NOT b.stale_renderer
           AND b.expected_renderers = policy->'expected_renderers'
           AND b.renderers = w.capabilities->'renderers'
           AND (policy->'expected_renderers' = '[]'::jsonb OR (
               b.renderer_status = 'current' AND b.renderers @> (policy->'expected_renderers')
           )) AS can_render
    FROM workers w
    LEFT JOIN worker_build_status b ON b.worker_id=w.id
    CROSS JOIN (SELECT $1::jsonb AS policy) platform
    WHERE NOT w.stale_build AND NOT coalesce(b.stale_build, false)
      AND (policy->>'expected_commit' IS NULL OR (
          b.expected_commit = policy->>'expected_commit' AND b.reported_build_commit = w.build_commit
          AND b.build_status = 'current'))
      AND (policy->>'expected_version' IS NULL OR (
          b.expected_version = policy->>'expected_version' AND b.reported_version = w.version
          AND b.build_status = 'current'))";

/// Read in a new statement after taking the worker lock: the heartbeat
/// which held it may have committed a different assessment while we waited.
pub(super) async fn build_permits_claim(
    tx: &mut Transaction<'_, Postgres>,
    expected: &PlatformExpectation,
    worker: Uuid,
    kind: &str,
) -> Result<bool, QueueError> {
    let sql = format!(
        "SELECT EXISTS(SELECT FROM ({CURRENT_BUILDS}) w WHERE id=$2 AND ($3 OR can_render))"
    );
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(Json(expected))
        .bind(worker)
        .bind(kind == "design.generate")
        .fetch_one(tx.as_mut())
        .await?)
}

// Design commands are project-wide. A team-limited token must not influence
// the decision to use a worker default, even on a legacy task-linked study.
const ELIGIBLE_WORKERS: &str = r"
    SELECT w.capabilities, w.capability_tags, w.can_render,
           NULLIF(w.capabilities->'command_kinds', '[]'::jsonb) AS kinds
    FROM current_builds w
    WHERE w.revoked_at IS NULL AND w.status IN ('idle','busy','degraded')
      AND NOT EXISTS (SELECT FROM active_worker_updates u WHERE u.worker_id=w.id)
      AND w.last_heartbeat_at > $4
      AND EXISTS (
          SELECT 1 FROM agent_tokens t
          JOIN agent_token_projects tp ON tp.token_id = t.id
          WHERE t.worker_id = w.id AND tp.project_id = $2 AND t.revoked_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM agent_token_teams tt WHERE tt.token_id = t.id)
            AND (t.expires_at IS NULL OR t.expires_at > $3)
            AND ('worker:claim' = ANY(t.scopes) OR 'worker:*' = ANY(t.scopes))
      )";

fn heartbeat_threshold(state: &AppState, now: OffsetDateTime) -> OffsetDateTime {
    now.saturating_sub(state.config().worker_offline_after())
}

// Keep the project-wide restrictions in step with loop_permits_work_in_tx.
// The selected generation itself is allowed through the generation-only gate.
const PROJECT_GATE: &str = r"(SELECT CASE
    WHEN p.status <> 'active' OR p.deleted_at IS NOT NULL THEN 'project_inactive'
    WHEN ps.enabled AND NOT atrium_schedule_open(ps.timezone,ps.windows,ps.manual_override_until,$3)
        THEN 'outside_schedule'
    WHEN pl.state <> 'active' OR pl.deadline_at <= $3 THEN 'loop_paused'
    WHEN pl.only_task_id IS NOT NULL THEN 'task_only'
    WHEN pl.only_generation_job_id IS NOT NULL THEN 'generation_only'
    END FROM projects p
    LEFT JOIN project_loops pl ON pl.project_id=p.id
    LEFT JOIN project_schedules ps ON ps.project_id=p.id
    WHERE p.id=$2)";

/// Report only the supported names in stable order, regardless of how many
/// workers advertise the same adapter. A busy worker still supports its adapters.
pub(crate) async fn manual_render<'a>(
    executor: impl sqlx::Executor<'a, Database = Postgres>,
    state: &AppState,
    project_id: Uuid,
) -> ApiResult<DesignRenderAvailability> {
    let now = state.auth().now();
    let sql = format!(
        r"WITH current_builds AS ({CURRENT_BUILDS}), eligible AS ({ELIGIBLE_WORKERS})
          SELECT jsonb_build_object('gate', {PROJECT_GATE}, 'adapters', ARRAY(
            SELECT a.name FROM unnest(ARRAY['static-html','playwright-web','blazor-static'])
              WITH ORDINALITY AS a(name, pos)
            WHERE EXISTS (
              SELECT 1 FROM eligible w
               WHERE w.can_render AND (w.kinds IS NULL OR w.kinds ? 'design.render')
                AND w.capabilities->'renderers' @> jsonb_build_array(jsonb_build_object(
                  'name',a.name,'protocol_versions',jsonb_build_array($5::bigint)))
            ) ORDER BY a.pos))"
    );
    let Json(snapshot) = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(Json(state.config().expected_platform()))
        .bind(project_id)
        .bind(now)
        .bind(heartbeat_threshold(state, now))
        .bind(i64::from(RENDERER_PROTOCOL_VERSION))
        .fetch_one(executor)
        .await
        .map_err(|error| database_error(&error))?;
    Ok(snapshot)
}

/// No workers is an availability issue, not evidence of a missing model. Older
/// workers may still supply a configured default, including in a mixed fleet.
pub(super) async fn requires_explicit_model(
    tx: &mut Transaction<'_, Postgres>,
    expected: &PlatformExpectation,
    project_id: Uuid,
    now: OffsetDateTime,
    threshold: OffsetDateTime,
) -> Result<bool, QueueError> {
    let sql = format!(
        "WITH current_builds AS ({CURRENT_BUILDS})
         SELECT coalesce(bool_and('explicit-model-required-v1' = ANY(capability_tags)),false)
         FROM ({ELIGIBLE_WORKERS}) w WHERE kinds IS NULL OR kinds ? 'design.generate'"
    );
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(Json(expected))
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

/// One study can have at most one undispatched generation. Check the same
/// estimate and limits as dispatch without reserving, sweeping, or changing
/// task waits. A concurrent dispatch already counted its reservation.
async fn pending_budget(
    state: &AppState,
    project: Uuid,
    job: Uuid,
    now: OffsetDateTime,
) -> Result<Option<&'static str>, BudgetError> {
    let mut tx = state.pool().begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(tx.as_mut())
        .await?;
    let pending: Option<Option<Uuid>> = sqlx::query_scalar(
        "SELECT coalesce(j.task_id,s.task_id) FROM design_generation_jobs j
         JOIN design_studies s ON s.id=j.study_id AND s.project_id=j.project_id
         WHERE j.project_id=$1 AND j.id=$2 AND j.state='queued' AND j.command_id IS NULL
           AND (coalesce(j.task_id,s.task_id) IS NULL OR EXISTS(
               SELECT FROM tasks t WHERE t.id=coalesce(j.task_id,s.task_id)
                 AND t.project_id=j.project_id AND t.deleted_at IS NULL))",
    )
    .bind(project)
    .bind(job)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(task) = pending else {
        tx.commit().await?;
        return Ok(None);
    };
    let estimate = estimate_design_generation_in_tx(&mut tx, project).await?;
    let result = compute_gate_in_tx(
        &mut tx,
        project,
        task,
        now,
        estimate.reservation_amount(),
        UnknownCostPolicy::default(),
    )
    .await?;
    tx.commit().await?;
    Ok(match result.evaluation.decision {
        BudgetGateDecision::Wait => Some("budget_wait"),
        BudgetGateDecision::Block => Some("task_budget_exhausted"),
        BudgetGateDecision::Allow => None,
    })
}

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
    let threshold = heartbeat_threshold(state, now);
    // Keep claim eligibility aligned with the worker API. An empty command list is the
    // legacy wildcard. Renderer registration additionally requires protocol compatibility.
    let commands: Vec<_> = jobs
        .iter()
        .filter_map(|job| job.command_id.map(atrium_contracts::CommandId::as_uuid))
        .collect();
    let sql = format!(
        r"WITH current_builds AS ({CURRENT_BUILDS}), eligible AS ({ELIGIBLE_WORKERS})
        SELECT CASE
            WHEN count(*) FILTER (WHERE kinds IS NULL OR kinds ? 'design.generate') = 0
                THEN 'no_generation_worker'
            WHEN bool_and((capabilities #>> '{{opencode_live,online}}') IS NOT DISTINCT FROM 'false')
                 FILTER (WHERE kinds IS NULL OR kinds ? 'design.generate')
                THEN 'opencode_offline'
            ELSE 'awaiting_claim' END,
            coalesce(bool_or(can_render AND (kinds IS NULL OR kinds ? 'design.render')
                AND capabilities->'renderers' @> jsonb_build_array(jsonb_build_object(
                    'name','static-html','protocol_versions',jsonb_build_array($5::bigint)))), false),
            {PROJECT_GATE},
            (SELECT revision FROM project_loops WHERE project_id=$2
                AND state IN ('paused','stopped') AND NOT paused_by_schedule
                AND only_task_id IS NULL),
            (SELECT only_generation_job_id FROM project_loops WHERE project_id=$2 AND state='active'),
            ARRAY(SELECT c.id FROM worker_commands c
                  WHERE c.project_id=$2 AND c.id=ANY($6) AND c.status='queued'
                    AND c.payload->>'model' IS NOT NULL AND NOT EXISTS (
                       SELECT 1 FROM eligible w
                       WHERE (w.kinds IS NULL OR w.kinds ? 'design.generate')
                         AND {OFFERS_DESIGN_MODEL}))
        FROM eligible"
    );
    let (generation, renderer, gate, revision, selected, missing): Availability =
        sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(Json(state.config().expected_platform()))
            .bind(project_id)
            .bind(now)
            .bind(threshold)
            .bind(i64::from(RENDERER_PROTOCOL_VERSION))
            .bind(commands)
            .fetch_one(state.pool())
            .await
            .map_err(|error| database_error(&error))?;
    for job in jobs.iter_mut().filter(|job| relevant(job)) {
        let queued = job.state == DesignGenerationJobState::Queued;
        let is_selected =
            gate.as_deref() == Some("generation_only") && selected == Some(job.id.as_uuid());
        let reason = if queued {
            let unavailable = generation != "no_generation_worker"
                && job
                    .command_id
                    .is_some_and(|id| missing.contains(&id.as_uuid()));
            if let Some(reason) = gate.as_deref().filter(|_| !is_selected) {
                reason
            } else if job.command_id.is_none() {
                pending_budget(state, project_id, job.id.as_uuid(), now)
                    .await?
                    .unwrap_or(&generation)
            } else if unavailable {
                "designer_model_unavailable"
            } else {
                &generation
            }
        } else {
            &generation
        };
        let mut availability = json!({"generation": reason, "static_html_renderer": renderer});
        if queued
            && reason == "loop_paused"
            && let Some(revision) = revision
        {
            availability["loop_revision"] = json!(revision);
        }
        if queued && is_selected {
            availability["selected"] = json!(true);
        }
        job.metadata.insert("availability".into(), availability);
    }
    Ok(())
}
