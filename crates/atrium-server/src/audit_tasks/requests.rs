//! Audit request creation controls and automatic remediation creation (P9-07).
//!
//! A request row stores creation-time scope/mode/threshold/max-auto/budget/focus controls and is
//! linked 1:1 to a queued read-only audit task. When the audit report completes, the completion
//! persistence path calls [`auto_create_remediation_for_report_in_tx`] which deterministically
//! creates remediation tasks for eligible findings at or above the severity threshold, ordered by
//! severity then report order, capped by `auto_max_tasks`.

use atrium_contracts::audit_tasks::{
    AUDIT_REMEDIATION_CREATED_EVENT, AUDIT_REQUEST_ACCEPTANCE_CRITERIA,
    AUDIT_REQUEST_CREATED_EVENT, AuditCreationMode, AuditFindingSeverity,
    AuditRemediationCreatedPayload, AuditReportId, AuditRequestCreatedPayload,
    AuditRequestStartRequest, AuditRequestView, AuditScopeKind, CreateRemediationTasksRequest,
    MAX_AUDIT_AUTO_MAX_TASKS, RemediationSelectionMode, audit_remediation_priority,
    audit_request_title, plan_remediation, render_audit_request_description,
    select_auto_remediation_findings,
};
use atrium_contracts::domain::TaskStatus as WireTaskStatus;
use atrium_contracts::ids::{AccountId, AuditRequestId, ProjectId, TaskId};
use atrium_contracts::time::Timestamp as WireTimestamp;
use atrium_contracts::validation::Validate;
use atrium_core::{TaskKind, TaskStatus};
use serde_json::json;
use sqlx::{PgPool, Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::audit::{AuditActor, AuditRecord, AuditRepository};
use crate::queue::{
    CreateTaskInput, EnqueueRunTaskRequest, NewEvent, QueueActor, QueueError, TaskTransitionInput,
    append_event_in_tx, create_task_in_tx, enqueue_run_task_in_tx, record_audit_in_tx,
    transition_task_in_tx,
};

use super::model::{AuditReportRecord, AuditTaskError};
use super::service::{
    AuditRequestMeta, RemediationIdempotency, claim_audit_idempotency, complete_audit_idempotency,
    mark_finding_created,
};

const REQUEST_SELECT: &str = "ar.id, ar.project_id, ar.task_id, ar.title, ar.scope, ar.mode, \
    ar.auto_threshold, ar.auto_max_tasks, ar.budget_micros, ar.focus_note, \
    ar.auto_created_count, ar.auto_completed_at, ar.created_by, ar.created_at, ar.updated_at, \
    t.status AS task_status, rep.id AS report_id";
const REQUEST_FROM: &str = " FROM audit_requests ar \
    JOIN tasks t ON t.id = ar.task_id \
    LEFT JOIN LATERAL ( \
        SELECT r.id FROM audit_reports r \
        WHERE r.task_id = ar.task_id \
        ORDER BY r.created_at DESC, r.id DESC LIMIT 1 \
    ) rep ON TRUE";

/// Service context for creating one audit request.
#[derive(Debug, Clone)]
pub struct AuditRequestCreateContext {
    /// Owning project.
    pub project_id: Uuid,
    /// Authenticated account creating the audit task.
    pub actor_account_id: Uuid,
    /// Authenticating PAT id when available.
    pub token_id: Option<Uuid>,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
    /// Optional idempotency cache context.
    pub idempotency: Option<RemediationIdempotency>,
    /// Request correlation metadata.
    pub request_meta: AuditRequestMeta,
}

/// Audit request creation result, distinguishing fresh apply from idempotent replay.
#[derive(Debug, Clone)]
pub enum AuditRequestWriteOutcome {
    /// Request and audit task were created.
    Applied(AuditRequestView),
    /// Cached response replayed verbatim.
    Replayed(AuditRequestView),
}

/// Cursor filter for project audit request listing.
#[derive(Debug, Clone)]
pub struct ListAuditRequestsFilter {
    /// Required owning project.
    pub project_id: Uuid,
    /// Keyset cursor `(created_at, id)`.
    pub cursor: Option<(OffsetDateTime, Uuid)>,
    /// Maximum rows returned; the service fetches `limit + 1` to detect `has_more`.
    pub limit: u32,
}

/// Persisted audit request row plus derived task/report state.
#[derive(Debug, Clone)]
pub struct AuditRequestRecord {
    /// Request id.
    pub id: Uuid,
    /// Owning project.
    pub project_id: Uuid,
    /// Linked audit task.
    pub task_id: Uuid,
    /// Derived title.
    pub title: String,
    /// Audit scope.
    pub scope: AuditScopeKind,
    /// Remediation creation mode.
    pub mode: AuditCreationMode,
    /// Auto-create severity threshold.
    pub auto_threshold: AuditFindingSeverity,
    /// Auto-create max task cap.
    pub auto_max_tasks: u32,
    /// Optional per-task budget cap in micros.
    pub budget_micros: Option<u64>,
    /// Optional stored focus note.
    pub focus_note: Option<String>,
    /// Auto-created remediation task count.
    pub auto_created_count: u32,
    /// When auto-create was evaluated.
    pub auto_completed_at: Option<OffsetDateTime>,
    /// Creating account id.
    pub created_by: Option<Uuid>,
    /// Current task status.
    pub task_status: TaskStatus,
    /// Latest linked report id.
    pub report_id: Option<Uuid>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
}

impl AuditRequestRecord {
    /// Maps the persisted record to the additive wire read model.
    ///
    /// # Errors
    ///
    /// Returns [`AuditTaskError`] for timestamp conversion problems.
    pub fn to_view(&self) -> Result<AuditRequestView, AuditTaskError> {
        Ok(AuditRequestView {
            id: AuditRequestId::from_uuid(self.id),
            project_id: ProjectId::from_uuid(self.project_id),
            task_id: TaskId::from_uuid(self.task_id),
            title: self.title.clone(),
            scope: self.scope,
            mode: self.mode,
            auto_threshold: self.auto_threshold,
            auto_max_tasks: self.auto_max_tasks,
            budget_micros: self.budget_micros,
            focus_note: self.focus_note.clone(),
            auto_created_count: self.auto_created_count,
            auto_completed_at: self.auto_completed_at.map(timestamp).transpose()?,
            created_by: self.created_by.map(AccountId::from_uuid),
            task_status: WireTaskStatus::from(self.task_status),
            report_id: self.report_id.map(AuditReportId::from_uuid),
            created_at: timestamp(self.created_at)?,
            updated_at: timestamp(self.updated_at)?,
        })
    }
}

fn timestamp(value: OffsetDateTime) -> Result<WireTimestamp, AuditTaskError> {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000)
        .map_err(|_| AuditTaskError::Internal("timestamp overflow"))?;
    WireTimestamp::from_unix_millis(millis)
        .map_err(|_| AuditTaskError::Internal("timestamp conversion"))
}

fn map_request_row(row: &sqlx::postgres::PgRow) -> Result<AuditRequestRecord, AuditTaskError> {
    let scope_raw: String = row
        .try_get("scope")
        .map_err(|_| AuditTaskError::CorruptRow("audit request scope"))?;
    let mode_raw: String = row
        .try_get("mode")
        .map_err(|_| AuditTaskError::CorruptRow("audit request mode"))?;
    let threshold_raw: String = row
        .try_get("auto_threshold")
        .map_err(|_| AuditTaskError::CorruptRow("audit request threshold"))?;
    let status_raw: String = row
        .try_get("task_status")
        .map_err(|_| AuditTaskError::CorruptRow("audit request task status"))?;
    let scope = AuditScopeKind::parse(&scope_raw)
        .ok_or(AuditTaskError::CorruptRow("audit request scope"))?;
    let mode = AuditCreationMode::parse(&mode_raw)
        .ok_or(AuditTaskError::CorruptRow("audit request mode"))?;
    let auto_threshold = AuditFindingSeverity::parse(&threshold_raw)
        .ok_or(AuditTaskError::CorruptRow("audit request threshold"))?;
    let task_status = crate::queue::parse_task_status(&status_raw)
        .ok_or(AuditTaskError::CorruptRow("audit request task status"))?;
    let max_raw: i32 = row
        .try_get("auto_max_tasks")
        .map_err(|_| AuditTaskError::CorruptRow("audit request auto max"))?;
    let auto_created_raw: i32 = row
        .try_get("auto_created_count")
        .map_err(|_| AuditTaskError::CorruptRow("audit request auto count"))?;
    let budget_raw: Option<i64> = row
        .try_get("budget_micros")
        .map_err(|_| AuditTaskError::CorruptRow("audit request budget"))?;
    Ok(AuditRequestRecord {
        id: row
            .try_get("id")
            .map_err(|_| AuditTaskError::CorruptRow("audit request id"))?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| AuditTaskError::CorruptRow("audit request project"))?,
        task_id: row
            .try_get("task_id")
            .map_err(|_| AuditTaskError::CorruptRow("audit request task"))?,
        title: row
            .try_get("title")
            .map_err(|_| AuditTaskError::CorruptRow("audit request title"))?,
        scope,
        mode,
        auto_threshold,
        auto_max_tasks: u32::try_from(max_raw)
            .map_err(|_| AuditTaskError::CorruptRow("audit request auto max"))?,
        budget_micros: budget_raw
            .map(|value| {
                u64::try_from(value).map_err(|_| AuditTaskError::CorruptRow("audit request budget"))
            })
            .transpose()?,
        focus_note: row
            .try_get("focus_note")
            .map_err(|_| AuditTaskError::CorruptRow("audit request focus"))?,
        auto_created_count: u32::try_from(auto_created_raw)
            .map_err(|_| AuditTaskError::CorruptRow("audit request auto count"))?,
        auto_completed_at: row
            .try_get("auto_completed_at")
            .map_err(|_| AuditTaskError::CorruptRow("audit request auto completed"))?,
        created_by: row
            .try_get("created_by")
            .map_err(|_| AuditTaskError::CorruptRow("audit request creator"))?,
        task_status,
        report_id: row
            .try_get("report_id")
            .map_err(|_| AuditTaskError::CorruptRow("audit request report"))?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| AuditTaskError::CorruptRow("audit request created_at"))?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| AuditTaskError::CorruptRow("audit request updated_at"))?,
    })
}

async fn orchestrator_available_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
) -> Result<bool, AuditTaskError> {
    let available: bool = sqlx::query_scalar(
        "SELECT EXISTS ( \
             SELECT 1 FROM agent_instances a LEFT JOIN roles r ON r.id = a.role_id \
             WHERE a.project_id = $1 AND a.status = 'active' \
               AND COALESCE(a.role_key, r.key) = 'orchestrator' \
         ) OR EXISTS ( \
             SELECT 1 FROM temporary_agent_boost_agents ta \
             JOIN temporary_agent_boosts b ON b.id = ta.boost_id \
             WHERE ta.project_id = $1 AND ta.status = 'active' AND b.status = 'active' \
               AND ta.role_key = 'orchestrator' \
               AND (b.mode = 'taskset' \
                    OR (b.expires_at IS NOT NULL AND b.expires_at > $2)) \
         )",
    )
    .bind(project_id)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await?;
    Ok(available)
}

async fn record_audit_request_audit(
    tx: &mut Transaction<'_, Postgres>,
    context: &AuditRequestCreateContext,
    request_id: Uuid,
    task_id: Uuid,
    request: &AuditRequestStartRequest,
    focus_present: bool,
    idempotency_key_present: bool,
) -> Result<(), AuditTaskError> {
    let mut actor = AuditActor::user(context.actor_account_id);
    if let Some(token_id) = context.token_id {
        actor = actor.with_token_id(token_id);
    }
    let mut record = AuditRecord::custom(actor, AUDIT_REQUEST_CREATED_EVENT)
        .with_project_id(context.project_id)
        .with_target_ref("audit_request", request_id)
        .with_metadata(json!({
            "request_id": request_id,
            "task_id": task_id,
            "scope": request.scope.as_str(),
            "mode": request.mode.as_str(),
            "auto_threshold": request.auto_threshold.as_str(),
            "auto_max_tasks": request.auto_max_tasks,
            "budget_micros": request.budget_micros,
            "focus_note_present": focus_present,
            "idempotency_key_present": idempotency_key_present,
        }));
    if let Some(request_id_meta) = context.request_meta.request_id {
        record = record.with_request_id(request_id_meta);
    }
    if let Some(ip_address) = context.request_meta.ip_address.as_deref() {
        record = record.with_ip_address(ip_address);
    }
    if let Some(user_agent) = context.request_meta.user_agent.as_deref() {
        record = record.with_user_agent(user_agent);
    }
    AuditRepository::record_in_tx(tx, &record)
        .await
        .map(|_| ())
        .map_err(|_| AuditTaskError::Internal("audit write failed"))
}

/// Creates an audit request row and its queued read-only audit task in one transaction.
///
/// # Errors
///
/// Returns validation, not-found, archived, conflict (missing orchestrator), idempotency conflict
/// or database/consistency errors.
#[allow(clippy::too_many_lines)]
pub async fn create_audit_request(
    pool: &PgPool,
    context: &AuditRequestCreateContext,
    request: &AuditRequestStartRequest,
) -> Result<AuditRequestWriteOutcome, AuditTaskError> {
    request.validate().map_err(AuditTaskError::Validation)?;
    let focus_note = request.normalized_focus_note();
    let idempotency_key_present = context.idempotency.is_some();
    let mut tx = pool.begin().await?;

    if let Some(idempotency) = context.idempotency.as_ref()
        && let Some(body) = claim_audit_idempotency(&mut tx, context.now, idempotency).await?
    {
        let view: AuditRequestView = serde_json::from_value(body)
            .map_err(|_| AuditTaskError::CorruptRow("idempotency response body"))?;
        tx.commit().await?;
        return Ok(AuditRequestWriteOutcome::Replayed(view));
    }

    let project_row = sqlx::query(
        "SELECT name, status FROM projects WHERE id = $1 AND deleted_at IS NULL FOR SHARE",
    )
    .bind(context.project_id)
    .fetch_optional(tx.as_mut())
    .await?
    .ok_or(AuditTaskError::NotFound)?;
    let project_name: String = project_row.try_get("name")?;
    let project_status: String = project_row.try_get("status")?;
    match project_status.as_str() {
        "active" => {}
        "archived" => return Err(AuditTaskError::Archived),
        _ => return Err(AuditTaskError::CorruptRow("project status")),
    }
    if !orchestrator_available_in_tx(&mut tx, context.project_id, context.now).await? {
        return Err(AuditTaskError::Conflict(
            "This project has no Orchestrator agent. Staff the Orchestrator role before running an audit.",
        ));
    }

    let actor = QueueActor::User(context.actor_account_id);
    let title = audit_request_title(&project_name, request.scope);
    let description = render_audit_request_description(request.scope, focus_note.as_deref());
    let task = create_task_in_tx(
        &mut tx,
        &CreateTaskInput {
            project_id: context.project_id,
            parent_id: None,
            team_id: None,
            required_capabilities: Vec::new(),
            title: title.clone(),
            description: Some(description),
            kind: TaskKind::Audit,
            priority: 1,
            role_key: Some("orchestrator".to_owned()),
            acceptance_criteria: Some(AUDIT_REQUEST_ACCEPTANCE_CRITERIA.to_owned()),
            retry_guidance: None,
            actor,
            now: context.now,
        },
    )
    .await
    .map_err(|error| match error {
        QueueError::Validation(message) => {
            AuditTaskError::Validation(vec![atrium_contracts::validation::ValidationIssue::body(
                "",
                "invalid_reference",
                message,
            )])
        }
        other => AuditTaskError::from(other),
    })?;

    if let Some(budget_micros) = request.budget_micros {
        let limit_micros = i64::try_from(budget_micros).map_err(|_| {
            AuditTaskError::Validation(vec![atrium_contracts::validation::ValidationIssue::body(
                "/budget_micros",
                "out_of_range",
                "Budget is out of range.",
            )])
        })?;
        sqlx::query(
            "INSERT INTO budget_limits \
                (id, project_id, task_id, scope, limit_micros, limit_tokens, revision, updated_by, \
                 created_at, updated_at) \
             VALUES ($1, $2, $3, 'task', $4, NULL, 1, $5, $6, $6)",
        )
        .bind(Uuid::now_v7())
        .bind(context.project_id)
        .bind(task.id)
        .bind(limit_micros)
        .bind(context.actor_account_id)
        .bind(context.now)
        .execute(tx.as_mut())
        .await?;
    }

    let request_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO audit_requests \
            (id, project_id, task_id, title, scope, mode, auto_threshold, auto_max_tasks, \
             budget_micros, focus_note, auto_created_count, auto_completed_at, created_by, \
             created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 0, NULL, $11, $12, $12)",
    )
    .bind(request_id)
    .bind(context.project_id)
    .bind(task.id)
    .bind(&title)
    .bind(request.scope.as_str())
    .bind(request.mode.as_str())
    .bind(request.auto_threshold.as_str())
    .bind(i32::try_from(request.auto_max_tasks).unwrap_or(8))
    .bind(
        request
            .budget_micros
            .map(i64::try_from)
            .transpose()
            .map_err(|_| AuditTaskError::Internal("budget conversion"))?,
    )
    .bind(focus_note.as_deref())
    .bind(context.actor_account_id)
    .bind(context.now)
    .execute(tx.as_mut())
    .await?;

    transition_task_in_tx(
        &mut tx,
        &TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(TaskStatus::Backlog),
            expected_revision: Some(task.revision),
            to: TaskStatus::Ready,
            reason: Some("audit_requested".to_owned()),
            attempt_budget: None,
            actor,
            now: context.now,
        },
    )
    .await
    .map_err(AuditTaskError::from)?;
    enqueue_run_task_in_tx(
        &mut tx,
        &EnqueueRunTaskRequest {
            task_id: task.id,
            idempotency_key: Some(format!("audit_request:{request_id}")),
            payload: json!({ "audit_request_id": request_id }),
            priority: Some(task.priority),
            actor,
            now: context.now,
        },
    )
    .await
    .map_err(AuditTaskError::from)?;

    let event_payload = serde_json::to_value(AuditRequestCreatedPayload {
        request_id: AuditRequestId::from_uuid(request_id),
        task_id: TaskId::from_uuid(task.id),
        scope: request.scope,
        mode: request.mode,
        auto_threshold: request.auto_threshold,
        auto_max_tasks: request.auto_max_tasks,
        budget_micros: request.budget_micros,
        focus_note_present: focus_note.is_some(),
    })
    .map_err(|_| AuditTaskError::Internal("audit request event encoding"))?;
    let event = NewEvent::new(
        AUDIT_REQUEST_CREATED_EVENT,
        Some(context.project_id),
        actor,
        event_payload,
        context.now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("audit_request", request_id.to_string(), None);
    append_event_in_tx(&mut tx, &event)
        .await
        .map_err(AuditTaskError::from)?;
    record_audit_request_audit(
        &mut tx,
        context,
        request_id,
        task.id,
        request,
        focus_note.is_some(),
        idempotency_key_present,
    )
    .await?;

    let view = AuditRequestView {
        id: AuditRequestId::from_uuid(request_id),
        project_id: ProjectId::from_uuid(context.project_id),
        task_id: TaskId::from_uuid(task.id),
        title,
        scope: request.scope,
        mode: request.mode,
        auto_threshold: request.auto_threshold,
        auto_max_tasks: request.auto_max_tasks,
        budget_micros: request.budget_micros,
        focus_note,
        auto_created_count: 0,
        auto_completed_at: None,
        created_by: Some(AccountId::from_uuid(context.actor_account_id)),
        task_status: WireTaskStatus::from(TaskStatus::Ready),
        report_id: None,
        created_at: timestamp(context.now)?,
        updated_at: timestamp(context.now)?,
    };
    if let Some(idempotency) = context.idempotency.as_ref() {
        complete_audit_idempotency(&mut tx, idempotency, &view).await?;
    }
    tx.commit().await?;
    Ok(AuditRequestWriteOutcome::Applied(view))
}

/// Lists project audit requests newest first with keyset pagination (`limit + 1` rows fetched).
///
/// # Errors
///
/// Returns database or corrupt-row errors.
pub async fn list_audit_requests(
    pool: &PgPool,
    filter: &ListAuditRequestsFilter,
) -> Result<Vec<AuditRequestRecord>, AuditTaskError> {
    let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(REQUEST_SELECT);
    builder.push(REQUEST_FROM);
    builder
        .push(" WHERE ar.project_id = ")
        .push_bind(filter.project_id);
    if let Some((created_at, id)) = filter.cursor {
        builder
            .push(" AND (ar.created_at, ar.id) < (")
            .push_bind(created_at)
            .push(", ")
            .push_bind(id)
            .push(")");
    }
    builder
        .push(" ORDER BY ar.created_at DESC, ar.id DESC LIMIT ")
        .push_bind(i64::from(filter.limit) + 1);
    let rows = builder.build().fetch_all(pool).await?;
    let mut records = Vec::with_capacity(rows.len());
    for row in &rows {
        records.push(map_request_row(row)?);
    }
    Ok(records)
}

/// Creates remediation tasks automatically for an audit request in `auto_create` mode when its
/// report completes. Legacy/manual audit tasks have no audit request row and are a no-op.
///
/// # Errors
///
/// Returns queue/database/consistency errors; callers persist this inside the report transaction.
#[allow(clippy::too_many_lines)]
pub(crate) async fn auto_create_remediation_for_report_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
    report: &AuditReportRecord,
    now: OffsetDateTime,
) -> Result<u32, QueueError> {
    let request_row = sqlx::query(
        "SELECT id, project_id, mode, auto_threshold, auto_max_tasks \
         FROM audit_requests WHERE task_id = $1 FOR UPDATE",
    )
    .bind(task_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(request_row) = request_row else {
        return Ok(0);
    };
    let request_id: Uuid = request_row.try_get("id")?;
    let project_id: Uuid = request_row.try_get("project_id")?;
    let mode_raw: String = request_row.try_get("mode")?;
    let mode =
        AuditCreationMode::parse(&mode_raw).ok_or(QueueError::CorruptRow("audit request mode"))?;
    if mode != AuditCreationMode::AutoCreate {
        return Ok(0);
    }
    let threshold_raw: String = request_row.try_get("auto_threshold")?;
    let threshold = AuditFindingSeverity::parse(&threshold_raw)
        .ok_or(QueueError::CorruptRow("audit request threshold"))?;
    let max_raw: i32 = request_row.try_get("auto_max_tasks")?;
    let max_tasks = u32::try_from(max_raw)
        .unwrap_or(MAX_AUDIT_AUTO_MAX_TASKS)
        .clamp(1, MAX_AUDIT_AUTO_MAX_TASKS);

    let project_status: Option<String> =
        sqlx::query_scalar("SELECT status FROM projects WHERE id = $1 AND deleted_at IS NULL")
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await?;
    let mut created: Vec<(String, Uuid)> = Vec::new();
    if project_status.as_deref() == Some("active") {
        let payload = report.payload();
        let selected = select_auto_remediation_findings(&payload, threshold, max_tasks);
        for finding in selected {
            let request = CreateRemediationTasksRequest {
                mode: RemediationSelectionMode::Selected,
                finding_keys: vec![finding.finding_key.clone()],
                priority: Some(audit_remediation_priority(finding.severity)),
                role_key: None,
                parent_id: None,
            };
            let mut drafts =
                plan_remediation(AuditReportId::from_uuid(report.id), &payload, &request)
                    .map_err(|_| QueueError::Internal("auto remediation draft planning"))?;
            let Some(draft) = drafts.pop() else {
                continue;
            };
            let task = create_task_in_tx(
                tx,
                &CreateTaskInput {
                    project_id,
                    parent_id: draft.parent_id.map(TaskId::as_uuid),
                    team_id: None,
                    required_capabilities: Vec::new(),
                    title: draft.title.clone(),
                    description: Some(draft.description.clone()),
                    kind: TaskKind::Implementation,
                    priority: draft.priority,
                    role_key: draft.role_key.clone(),
                    acceptance_criteria: Some(draft.acceptance_criteria.clone()),
                    retry_guidance: None,
                    actor: QueueActor::System,
                    now,
                },
            )
            .await?;
            let insert = sqlx::query(
                "INSERT INTO audit_remediation_links \
                    (report_id, finding_key, remediation_task_id, created_at) \
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(report.id)
            .bind(&draft.finding_key)
            .bind(task.id)
            .bind(now)
            .execute(tx.as_mut())
            .await;
            if let Err(error) = insert {
                if crate::queue::error::is_unique_violation(&error) {
                    return Err(QueueError::Conflict(
                        "Audit remediation link already exists.",
                    ));
                }
                return Err(QueueError::Database(error));
            }
            match mark_finding_created(tx, report.id, &draft.finding_key, now).await {
                Ok(()) => {}
                Err(AuditTaskError::Database(error)) => return Err(QueueError::Database(error)),
                Err(_) => {
                    return Err(QueueError::Internal(
                        "auto remediation finding state update failed",
                    ));
                }
            }
            created.push((draft.finding_key, task.id));
        }
    }

    let created_count = u32::try_from(created.len())
        .map_err(|_| QueueError::Internal("auto remediation count overflow"))?;
    if !created.is_empty() {
        let finding_keys: Vec<String> = created.iter().map(|(key, _)| key.clone()).collect();
        let task_ids: Vec<Uuid> = created.iter().map(|(_, task_id)| *task_id).collect();
        let event_payload = serde_json::to_value(AuditRemediationCreatedPayload {
            report_id: AuditReportId::from_uuid(report.id),
            finding_keys: finding_keys.clone(),
            remediation_task_ids: task_ids.iter().copied().map(TaskId::from_uuid).collect(),
            created_count,
        })
        .map_err(|_| QueueError::Internal("auto remediation event encoding"))?;
        let event = NewEvent::new(
            AUDIT_REMEDIATION_CREATED_EVENT,
            Some(project_id),
            QueueActor::System,
            event_payload,
            now,
        )
        .with_links(Some(report.task_id), Some(report.run_id), None)
        .with_resource("audit_report", report.id.to_string(), None);
        append_event_in_tx(tx, &event).await?;
        record_audit_in_tx(
            tx,
            QueueActor::System,
            "audit.remediation_created",
            Some(project_id),
            "audit_report",
            report.id,
            json!({
                "report_id": report.id,
                "audit_request_id": request_id,
                "finding_keys": finding_keys,
                "remediation_task_ids": task_ids,
                "created_count": created_count,
                "auto": true,
            }),
        )
        .await?;
    }
    sqlx::query(
        "UPDATE audit_requests \
         SET auto_created_count = $2, auto_completed_at = $3, updated_at = $3 \
         WHERE id = $1",
    )
    .bind(request_id)
    .bind(i32::try_from(created_count).map_err(|_| QueueError::Internal("count overflow"))?)
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    Ok(created_count)
}
