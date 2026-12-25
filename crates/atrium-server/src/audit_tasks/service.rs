//! Audit report persistence, read queries and idempotent remediation task generation (P3-06).

use std::collections::BTreeMap;

use atrium_contracts::audit_tasks::{
    AUDIT_FINDING_DISMISSED_EVENT, AUDIT_FINDING_RESTORED_EVENT, AUDIT_REMEDIATION_CREATED_EVENT,
    AUDIT_REPORT_CREATED_EVENT, AuditFindingDismissedPayload, AuditFindingRestoredPayload,
    AuditFindingSeverity, AuditFindingStatus, AuditRedactionInfo, AuditRemediationCreatedPayload,
    AuditRemediationLinkView, AuditReportCreatedPayload, AuditReportId, AuditReportPayload,
    AuditReportView, AuditScope, CreateRemediationTasksRequest, CreateRemediationTasksResponse,
    DismissFindingRequest, MAX_AUDIT_FINDINGS, RemediationSelectionMode, RestoreFindingRequest,
    audit_report_bytes, is_valid_finding_key, plan_remediation, validate_and_redact_audit_report,
};
use atrium_contracts::domain::{TaskKind as WireTaskKind, TaskStatus as WireTaskStatus};
use atrium_contracts::ids::{AccountId, RunId, TaskId};
use atrium_contracts::tasks::TaskView;
use atrium_contracts::time::Timestamp as WireTimestamp;
use atrium_contracts::validation::{Validate, ValidationIssue, sort_issues};
use atrium_contracts::worker::{RunTaskResult, WorkerArtifactRef};
use atrium_core::TaskKind;
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::audit::{AuditActor, AuditRecord, AuditRepository};
use crate::queue::{
    CommandCompletionStatus, CommandKind, CompletionContext, CreateTaskInput, NewEvent, QueueActor,
    QueueError, TaskRecord, append_event_in_tx, create_task_in_tx, load_task_in_tx,
    record_audit_in_tx,
};

use super::model::{
    AuditFindingStateRecord, AuditRemediationLinkRecord, AuditReportRecord, AuditTaskError,
    RemediationLinkWithTask,
};

const REPORT_COLUMNS: &str = "id, project_id, task_id, run_id, schema_version, summary, scope, \
    findings, content_bytes, redaction, artifact_refs, created_at";
const LINK_COLUMNS: &str = "report_id, finding_key, remediation_task_id, created_at";
const FINDING_STATE_COLUMNS: &str = "report_id, finding_key, status, dismiss_reason, \
    dismissed_at, dismissed_by, restored_at, restored_by, metadata, created_at, updated_at";
const IDEMPOTENCY_TTL: Duration = Duration::hours(24);
const MAX_IDEMPOTENCY_BODY_BYTES: usize = 4 * 1024 * 1024;

/// Completion-hook outcome for an audit task run.
#[derive(Debug)]
pub enum AuditCompletionRecord {
    /// Not a `run_task` completion (delegate to the wrapped hook unchanged).
    NotAudit,
    /// Audit task failure/dirty result that the wrapped hook handles unchanged.
    Delegate,
    /// Validated report persisted in the current transaction.
    Persisted(Box<AuditReportRecord>),
    /// Succeeded result carried a missing/malformed/invalid audit report.
    Invalid {
        /// Safe diagnostic message without raw report content.
        message: String,
    },
}

/// Filter for cursor-paginated audit report reads.
#[derive(Debug, Clone)]
pub struct ListReportsFilter {
    /// Required owning project.
    pub project_id: Uuid,
    /// Optional task filter.
    pub task_id: Option<Uuid>,
    /// Optional run filter.
    pub run_id: Option<Uuid>,
    /// Optional severity filter (matches reports containing any listed severity).
    pub severity: Vec<AuditFindingSeverity>,
    /// `created_at >=`.
    pub created_after: Option<OffsetDateTime>,
    /// `created_at <`.
    pub created_before: Option<OffsetDateTime>,
    /// Keyset cursor position `(created_at, id)`.
    pub cursor: Option<(OffsetDateTime, Uuid)>,
    /// Maximum rows to return; the service fetches `limit + 1` to detect `has_more`.
    pub limit: u32,
}

/// Request correlation metadata for remediation audit rows.
#[derive(Debug, Clone, Default)]
pub struct AuditRequestMeta {
    /// Request correlation id.
    pub request_id: Option<Uuid>,
    /// Peer IP address.
    pub ip_address: Option<String>,
    /// Bounded client user agent.
    pub user_agent: Option<String>,
}

/// Idempotency cache coordinates for one remediation request.
#[derive(Debug, Clone)]
pub struct RemediationIdempotency {
    /// Actor cache key (`user:<id>`).
    pub actor_key: String,
    /// Route scope (includes report id).
    pub route: String,
    /// Client-supplied `Idempotency-Key`.
    pub key: String,
    /// Canonical request fingerprint (`sha256:<hex>`).
    pub request_hash: String,
}

/// Service context for remediation task generation.
#[derive(Debug, Clone)]
pub struct RemediationContext {
    /// Source audit report id.
    pub report_id: Uuid,
    /// Authenticated account generating tasks.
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

/// Remediation service result, distinguishing a fresh apply from an idempotent replay.
#[derive(Debug, Clone)]
pub enum RemediationWriteOutcome {
    /// Tasks/links were evaluated and persisted (new links may be zero if all already existed).
    Applied(CreateRemediationTasksResponse),
    /// Cached response replayed from the idempotency table.
    Replayed(CreateRemediationTasksResponse),
}

/// Service context for dismissing or restoring one finding.
#[derive(Debug, Clone)]
pub struct FindingActionContext {
    /// Source audit report id.
    pub report_id: Uuid,
    /// Finding key within the report.
    pub finding_key: String,
    /// Authenticated account changing the finding state.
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

/// Finding status mutation result, distinguishing a fresh apply from an idempotent replay.
#[derive(Debug, Clone)]
pub enum FindingStatusWriteOutcome {
    /// State was evaluated/persisted (or was already in the requested state).
    Applied(AuditReportView),
    /// Cached response replayed from the idempotency table.
    Replayed(AuditReportView),
}

/// PostgreSQL-backed audit report service.
#[derive(Debug, Clone)]
pub struct AuditTaskService {
    pool: PgPool,
}

impl AuditTaskService {
    /// Creates a service over the given pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Lists audit reports for a project with optional filters and keyset cursor, returning at
    /// most `limit + 1` rows so the caller can detect `has_more`.
    ///
    /// # Errors
    ///
    /// Returns [`AuditTaskError`] for database or corrupt-row failures.
    pub async fn list_reports(
        &self,
        filter: &ListReportsFilter,
    ) -> Result<Vec<AuditReportRecord>, AuditTaskError> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
        builder.push(REPORT_COLUMNS);
        builder
            .push(" FROM audit_reports WHERE project_id = ")
            .push_bind(filter.project_id);
        if let Some(task_id) = filter.task_id {
            builder.push(" AND task_id = ").push_bind(task_id);
        }
        if let Some(run_id) = filter.run_id {
            builder.push(" AND run_id = ").push_bind(run_id);
        }
        if !filter.severity.is_empty() {
            let severities: Vec<String> = filter
                .severity
                .iter()
                .map(|severity| severity.as_str().to_owned())
                .collect();
            builder
                .push(
                    " AND EXISTS (SELECT 1 FROM jsonb_array_elements(findings) AS f \
                        WHERE f->>'severity' = ANY(",
                )
                .push_bind(severities)
                .push("))");
        }
        if let Some(created_after) = filter.created_after {
            builder.push(" AND created_at >= ").push_bind(created_after);
        }
        if let Some(created_before) = filter.created_before {
            builder.push(" AND created_at < ").push_bind(created_before);
        }
        if let Some((created_at, id)) = filter.cursor {
            builder
                .push(" AND (created_at, id) < (")
                .push_bind(created_at)
                .push(", ")
                .push_bind(id)
                .push(")");
        }
        builder
            .push(" ORDER BY created_at DESC, id DESC LIMIT ")
            .push_bind(i64::from(filter.limit) + 1);
        let rows = builder.build().fetch_all(&self.pool).await?;
        let mut records = Vec::with_capacity(rows.len());
        for row in &rows {
            records.push(map_report_row(row)?);
        }
        let ids: Vec<Uuid> = records.iter().map(|record| record.id).collect();
        if !ids.is_empty() {
            let link_rows = sqlx::query(sqlx::AssertSqlSafe(format!(
                "SELECT {LINK_COLUMNS} FROM audit_remediation_links \
                 WHERE report_id = ANY($1) ORDER BY report_id, created_at ASC, finding_key ASC"
            )))
            .bind(&ids)
            .fetch_all(&self.pool)
            .await?;
            let mut grouped: BTreeMap<Uuid, Vec<AuditRemediationLinkRecord>> = BTreeMap::new();
            for row in &link_rows {
                let link = map_link_row(row)?;
                grouped.entry(link.report_id).or_default().push(link);
            }
            for record in &mut records {
                if let Some(links) = grouped.remove(&record.id) {
                    record.links = links;
                }
            }
            let state_rows = sqlx::query(sqlx::AssertSqlSafe(format!(
                "SELECT {FINDING_STATE_COLUMNS} FROM audit_finding_states \
                 WHERE report_id = ANY($1) ORDER BY report_id, finding_key ASC"
            )))
            .bind(&ids)
            .fetch_all(&self.pool)
            .await?;
            let mut states_by_report: BTreeMap<Uuid, BTreeMap<String, AuditFindingStateRecord>> =
                BTreeMap::new();
            for row in &state_rows {
                let state = map_finding_state_row(row)?;
                states_by_report
                    .entry(state.report_id)
                    .or_default()
                    .insert(state.finding_key.clone(), state);
            }
            for record in &mut records {
                if let Some(states) = states_by_report.remove(&record.id) {
                    record.finding_states = states;
                }
            }
        }
        Ok(records)
    }

    /// Loads one report, its remediation links and finding states by id.
    ///
    /// # Errors
    ///
    /// Returns [`AuditTaskError`] for database or corrupt-row failures.
    pub async fn get_report(
        &self,
        report_id: Uuid,
    ) -> Result<Option<AuditReportRecord>, AuditTaskError> {
        let mut connection = self.pool.acquire().await?;
        load_report_with_relations(&mut connection, report_id).await
    }

    /// Validates and idempotently generates remediation Implementation tasks for selected/all
    /// findings of a report.
    ///
    /// Locks the report row to serialize concurrent requests for the same report, relies on the
    /// unique `(report_id, finding_key)` link constraint for duplicate prevention, and caches the
    /// first response under the actor/route/idempotency key for verbatim replay.
    ///
    /// # Errors
    ///
    /// Returns [`AuditTaskError`] for validation, not-found, archived, idempotency conflict or
    /// database/consistency errors.
    #[allow(clippy::too_many_lines)]
    pub async fn create_remediation_tasks(
        &self,
        context: &RemediationContext,
        request: &CreateRemediationTasksRequest,
    ) -> Result<RemediationWriteOutcome, AuditTaskError> {
        request.validate().map_err(AuditTaskError::Validation)?;
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {REPORT_COLUMNS} FROM audit_reports WHERE id = $1 FOR UPDATE"
        )))
        .bind(context.report_id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(AuditTaskError::NotFound)?;
        let report = map_report_row(&row)?;
        let project_status: Option<String> =
            sqlx::query_scalar("SELECT status FROM projects WHERE id = $1 FOR SHARE")
                .bind(report.project_id)
                .fetch_optional(tx.as_mut())
                .await?;
        match project_status.as_deref() {
            Some("active") => {}
            Some("archived") => return Err(AuditTaskError::Archived),
            Some(_) => return Err(AuditTaskError::CorruptRow("project status")),
            None => return Err(AuditTaskError::NotFound),
        }
        let states = load_finding_states_in_tx(&mut tx, report.id).await?;
        let dismissed_keys: Vec<String> = states
            .values()
            .filter(|state| state.status == AuditFindingStatus::Dismissed)
            .map(|state| state.finding_key.clone())
            .collect();
        if request.mode == RemediationSelectionMode::Selected {
            let mut issues = Vec::new();
            for (index, key) in request.finding_keys.iter().enumerate() {
                if dismissed_keys.iter().any(|dismissed| dismissed == key) {
                    issues.push(ValidationIssue::body(
                        format!("/finding_keys/{index}"),
                        "invalid_value",
                        "Dismissed findings cannot be remediated.",
                    ));
                }
            }
            if !issues.is_empty() {
                sort_issues(&mut issues);
                return Err(AuditTaskError::Validation(issues));
            }
        }
        let mut payload = report.payload();
        if !dismissed_keys.is_empty() {
            payload
                .findings
                .retain(|finding| !dismissed_keys.iter().any(|key| key == &finding.finding_key));
        }
        let drafts = plan_remediation(AuditReportId::from_uuid(report.id), &payload, request)
            .map_err(AuditTaskError::Validation)?;

        let mut replayed_response = None;
        if let Some(idempotency) = context.idempotency.as_ref()
            && let Some(body) = claim_audit_idempotency(&mut tx, context.now, idempotency).await?
        {
            let response: CreateRemediationTasksResponse = serde_json::from_value(body)
                .map_err(|_| AuditTaskError::CorruptRow("idempotency response body"))?;
            replayed_response = Some(response);
        }
        if let Some(response) = replayed_response {
            tx.commit().await?;
            return Ok(RemediationWriteOutcome::Replayed(response));
        }

        let actor = QueueActor::User(context.actor_account_id);
        let mut links_with_tasks = Vec::new();
        let mut new_links: Vec<AuditRemediationLinkRecord> = Vec::new();
        for draft in &drafts {
            let existing: Option<(Uuid, OffsetDateTime)> = sqlx::query_as(
                "SELECT remediation_task_id, created_at FROM audit_remediation_links \
                 WHERE report_id = $1 AND finding_key = $2",
            )
            .bind(report.id)
            .bind(&draft.finding_key)
            .fetch_optional(tx.as_mut())
            .await?;
            if let Some((task_id, created_at)) = existing {
                let task = load_task_in_tx(&mut tx, task_id)
                    .await?
                    .ok_or(AuditTaskError::CorruptRow("remediation task missing"))?;
                links_with_tasks.push(RemediationLinkWithTask {
                    link: AuditRemediationLinkRecord {
                        report_id: report.id,
                        finding_key: draft.finding_key.clone(),
                        remediation_task_id: task_id,
                        created_at,
                    },
                    task,
                });
                continue;
            }
            let task = create_task_in_tx(
                &mut tx,
                &CreateTaskInput {
                    project_id: report.project_id,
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
                    actor,
                    now: context.now,
                },
            )
            .await
            .map_err(map_create_task_error)?;
            let insert_result = sqlx::query(
                "INSERT INTO audit_remediation_links \
                    (report_id, finding_key, remediation_task_id, created_at) \
                    VALUES ($1, $2, $3, $4)",
            )
            .bind(report.id)
            .bind(&draft.finding_key)
            .bind(task.id)
            .bind(context.now)
            .execute(tx.as_mut())
            .await;
            if let Err(error) = insert_result {
                if let Some(database_error) = error.as_database_error() {
                    match database_error.code().as_deref() {
                        Some("23505") => {
                            return Err(AuditTaskError::Conflict(
                                "Audit remediation link already exists.",
                            ));
                        }
                        Some("23514" | "23503" | "42501") => {
                            return Err(AuditTaskError::Conflict(
                                "Audit remediation link failed consistency validation.",
                            ));
                        }
                        _ => {}
                    }
                }
                return Err(AuditTaskError::Database(error));
            }
            let link = AuditRemediationLinkRecord {
                report_id: report.id,
                finding_key: draft.finding_key.clone(),
                remediation_task_id: task.id,
                created_at: context.now,
            };
            new_links.push(link.clone());
            links_with_tasks.push(RemediationLinkWithTask { link, task });
        }
        for linked in &links_with_tasks {
            mark_finding_created(&mut tx, report.id, &linked.link.finding_key, context.now).await?;
        }
        let response = build_remediation_response(report.id, &links_with_tasks)?;

        if !new_links.is_empty() {
            let key_list: Vec<String> = new_links
                .iter()
                .map(|link| link.finding_key.clone())
                .collect();
            let task_ids: Vec<Uuid> = new_links
                .iter()
                .map(|link| link.remediation_task_id)
                .collect();
            let created_count = u32::try_from(new_links.len())
                .map_err(|_| AuditTaskError::Internal("remediation count overflow"))?;
            let event_payload = serde_json::to_value(AuditRemediationCreatedPayload {
                report_id: AuditReportId::from_uuid(report.id),
                finding_keys: key_list.clone(),
                remediation_task_ids: task_ids.iter().copied().map(TaskId::from_uuid).collect(),
                created_count,
            })
            .map_err(|_| AuditTaskError::Internal("remediation event encoding"))?;
            let event = NewEvent::new(
                AUDIT_REMEDIATION_CREATED_EVENT,
                Some(report.project_id),
                actor,
                event_payload,
                context.now,
            )
            .with_links(Some(report.task_id), Some(report.run_id), None)
            .with_resource("audit_report", report.id.to_string(), None);
            append_event_in_tx(&mut tx, &event)
                .await
                .map_err(AuditTaskError::from)?;
            record_remediation_audit(
                &mut tx,
                context,
                report.project_id,
                report.id,
                &key_list,
                &task_ids,
                created_count,
            )
            .await?;
        }

        if let Some(idempotency) = context.idempotency.as_ref() {
            complete_audit_idempotency(&mut tx, idempotency, &response).await?;
        }
        tx.commit().await?;
        Ok(RemediationWriteOutcome::Applied(response))
    }

    /// Dismisses an open finding with an optional bounded reason, persisting status, reason,
    /// audit metadata, event and audit rows. Already-dismissed findings are an idempotent no-op;
    /// created findings cannot be dismissed.
    ///
    /// # Errors
    ///
    /// Returns [`AuditTaskError`] for validation, missing report/finding, archived project,
    /// state conflicts, idempotency conflicts or database failures.
    #[allow(clippy::too_many_lines)]
    pub async fn dismiss_finding(
        &self,
        context: &FindingActionContext,
        request: &DismissFindingRequest,
    ) -> Result<FindingStatusWriteOutcome, AuditTaskError> {
        request.validate().map_err(AuditTaskError::Validation)?;
        validate_finding_key(&context.finding_key)?;
        let mut tx = self.pool.begin().await?;
        let report = lock_report_for_mutation(&mut tx, context.report_id).await?;
        if !report
            .findings
            .iter()
            .any(|finding| finding.finding_key == context.finding_key)
        {
            return Err(AuditTaskError::NotFound);
        }
        if let Some(idempotency) = context.idempotency.as_ref()
            && let Some(body) = claim_audit_idempotency(&mut tx, context.now, idempotency).await?
        {
            let view: AuditReportView = serde_json::from_value(body)
                .map_err(|_| AuditTaskError::CorruptRow("idempotency response body"))?;
            tx.commit().await?;
            return Ok(FindingStatusWriteOutcome::Replayed(view));
        }
        let status = current_finding_status(&mut tx, &report, &context.finding_key).await?;
        match status {
            AuditFindingStatus::Created => {
                return Err(AuditTaskError::Conflict(
                    "Created findings cannot be dismissed.",
                ));
            }
            AuditFindingStatus::Dismissed => {}
            AuditFindingStatus::Open => {
                let reason = request.normalized_reason();
                let metadata = finding_action_metadata("dismissed", context);
                let result = sqlx::query(
                    "INSERT INTO audit_finding_states \
                        (report_id, finding_key, status, dismiss_reason, dismissed_at, dismissed_by, \
                         restored_at, restored_by, metadata, created_at, updated_at) \
                     VALUES ($1, $2, 'dismissed', $3, $4, $5, NULL, NULL, $6, $4, $4) \
                     ON CONFLICT (report_id, finding_key) DO UPDATE SET \
                        status = 'dismissed', dismiss_reason = EXCLUDED.dismiss_reason, \
                        dismissed_at = EXCLUDED.dismissed_at, \
                        dismissed_by = EXCLUDED.dismissed_by, \
                        restored_at = NULL, restored_by = NULL, \
                        metadata = EXCLUDED.metadata, updated_at = EXCLUDED.updated_at",
                )
                .bind(report.id)
                .bind(&context.finding_key)
                .bind(&reason)
                .bind(context.now)
                .bind(context.actor_account_id)
                .bind(Json(metadata))
                .execute(tx.as_mut())
                .await;
                if let Err(error) = result {
                    return Err(map_state_write_error(error));
                }
                let actor = QueueActor::User(context.actor_account_id);
                let event_payload = serde_json::to_value(AuditFindingDismissedPayload {
                    report_id: AuditReportId::from_uuid(report.id),
                    finding_key: context.finding_key.clone(),
                    reason: reason.clone(),
                })
                .map_err(|_| AuditTaskError::Internal("audit finding event encoding"))?;
                let event = NewEvent::new(
                    AUDIT_FINDING_DISMISSED_EVENT,
                    Some(report.project_id),
                    actor,
                    event_payload,
                    context.now,
                )
                .with_links(Some(report.task_id), Some(report.run_id), None)
                .with_resource("audit_report", report.id.to_string(), None);
                append_event_in_tx(&mut tx, &event)
                    .await
                    .map_err(AuditTaskError::from)?;
                record_finding_action_audit(
                    &mut tx,
                    context,
                    report.project_id,
                    report.id,
                    "audit.finding_dismissed",
                    json!({
                        "report_id": report.id,
                        "finding_key": context.finding_key,
                        "status": "dismissed",
                        "reason": reason,
                    }),
                )
                .await?;
            }
        }
        let updated = load_report_with_relations(tx.as_mut(), report.id)
            .await?
            .ok_or(AuditTaskError::Internal("audit report disappeared"))?;
        let view = updated.to_view()?;
        if let Some(idempotency) = context.idempotency.as_ref() {
            complete_audit_idempotency(&mut tx, idempotency, &view).await?;
        }
        tx.commit().await?;
        Ok(FindingStatusWriteOutcome::Applied(view))
    }

    /// Restores a dismissed finding to open, retaining restore metadata and emitting audit/event
    /// history. Already-open findings are an idempotent no-op; created findings cannot be restored.
    ///
    /// # Errors
    ///
    /// Returns [`AuditTaskError`] for validation, missing report/finding, archived project,
    /// state conflicts, idempotency conflicts or database failures.
    #[allow(clippy::too_many_lines)]
    pub async fn restore_finding(
        &self,
        context: &FindingActionContext,
        request: &RestoreFindingRequest,
    ) -> Result<FindingStatusWriteOutcome, AuditTaskError> {
        request.validate().map_err(AuditTaskError::Validation)?;
        validate_finding_key(&context.finding_key)?;
        let mut tx = self.pool.begin().await?;
        let report = lock_report_for_mutation(&mut tx, context.report_id).await?;
        if !report
            .findings
            .iter()
            .any(|finding| finding.finding_key == context.finding_key)
        {
            return Err(AuditTaskError::NotFound);
        }
        if let Some(idempotency) = context.idempotency.as_ref()
            && let Some(body) = claim_audit_idempotency(&mut tx, context.now, idempotency).await?
        {
            let view: AuditReportView = serde_json::from_value(body)
                .map_err(|_| AuditTaskError::CorruptRow("idempotency response body"))?;
            tx.commit().await?;
            return Ok(FindingStatusWriteOutcome::Replayed(view));
        }
        let status = current_finding_status(&mut tx, &report, &context.finding_key).await?;
        match status {
            AuditFindingStatus::Created => {
                return Err(AuditTaskError::Conflict(
                    "Created findings cannot be restored.",
                ));
            }
            AuditFindingStatus::Open => {}
            AuditFindingStatus::Dismissed => {
                let previous_reason: Option<String> = sqlx::query_scalar(
                    "SELECT dismiss_reason FROM audit_finding_states \
                     WHERE report_id = $1 AND finding_key = $2",
                )
                .bind(report.id)
                .bind(&context.finding_key)
                .fetch_one(tx.as_mut())
                .await?;
                let metadata = finding_action_metadata("restored", context);
                let result = sqlx::query(
                    "UPDATE audit_finding_states \
                     SET status = 'open', dismiss_reason = NULL, dismissed_at = NULL, \
                         dismissed_by = NULL, restored_at = $3, restored_by = $4, \
                         metadata = $5, updated_at = $3 \
                     WHERE report_id = $1 AND finding_key = $2",
                )
                .bind(report.id)
                .bind(&context.finding_key)
                .bind(context.now)
                .bind(context.actor_account_id)
                .bind(Json(metadata))
                .execute(tx.as_mut())
                .await;
                match result {
                    Ok(done) if done.rows_affected() == 1 => {}
                    Ok(_) => {
                        return Err(AuditTaskError::Internal(
                            "audit finding state update missed its row",
                        ));
                    }
                    Err(error) => return Err(map_state_write_error(error)),
                }
                let actor = QueueActor::User(context.actor_account_id);
                let event_payload = serde_json::to_value(AuditFindingRestoredPayload {
                    report_id: AuditReportId::from_uuid(report.id),
                    finding_key: context.finding_key.clone(),
                    previous_reason: previous_reason.clone(),
                })
                .map_err(|_| AuditTaskError::Internal("audit finding event encoding"))?;
                let event = NewEvent::new(
                    AUDIT_FINDING_RESTORED_EVENT,
                    Some(report.project_id),
                    actor,
                    event_payload,
                    context.now,
                )
                .with_links(Some(report.task_id), Some(report.run_id), None)
                .with_resource("audit_report", report.id.to_string(), None);
                append_event_in_tx(&mut tx, &event)
                    .await
                    .map_err(AuditTaskError::from)?;
                record_finding_action_audit(
                    &mut tx,
                    context,
                    report.project_id,
                    report.id,
                    "audit.finding_restored",
                    json!({
                        "report_id": report.id,
                        "finding_key": context.finding_key,
                        "status": "open",
                        "previous_reason": previous_reason,
                    }),
                )
                .await?;
            }
        }
        let updated = load_report_with_relations(tx.as_mut(), report.id)
            .await?
            .ok_or(AuditTaskError::Internal("audit report disappeared"))?;
        let view = updated.to_view()?;
        if let Some(idempotency) = context.idempotency.as_ref() {
            complete_audit_idempotency(&mut tx, idempotency, &view).await?;
        }
        tx.commit().await?;
        Ok(FindingStatusWriteOutcome::Applied(view))
    }
}

fn validate_idempotency(idempotency: &RemediationIdempotency) -> Result<(), AuditTaskError> {
    if idempotency.actor_key.trim().is_empty()
        || idempotency.actor_key.chars().count() > 200
        || idempotency.route.trim().is_empty()
        || idempotency.route.chars().count() > 300
        || idempotency.key.trim().is_empty()
        || idempotency.key.chars().count() > 200
        || idempotency.request_hash.len() != 71
        || !idempotency.request_hash.starts_with("sha256:")
    {
        return Err(AuditTaskError::Validation(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be 1..=200 printable characters.",
        )]));
    }
    Ok(())
}

pub(crate) async fn claim_audit_idempotency(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
    idempotency: &RemediationIdempotency,
) -> Result<Option<Value>, AuditTaskError> {
    validate_idempotency(idempotency)?;
    let cutoff = now - IDEMPOTENCY_TTL;
    sqlx::query(
        "DELETE FROM audit_idempotency_keys \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 AND created_at <= $4",
    )
    .bind(&idempotency.actor_key)
    .bind(&idempotency.route)
    .bind(&idempotency.key)
    .bind(cutoff)
    .execute(tx.as_mut())
    .await?;
    let claimed: Option<String> = sqlx::query_scalar(
        "INSERT INTO audit_idempotency_keys \
            (actor_key, route, idempotency_key, request_hash, created_at) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (actor_key, route, idempotency_key) DO NOTHING \
         RETURNING idempotency_key",
    )
    .bind(&idempotency.actor_key)
    .bind(&idempotency.route)
    .bind(&idempotency.key)
    .bind(&idempotency.request_hash)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await?;
    if claimed.is_some() {
        return Ok(None);
    }
    let existing = sqlx::query(
        "SELECT request_hash, response_status, response_body \
         FROM audit_idempotency_keys \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 FOR UPDATE",
    )
    .bind(&idempotency.actor_key)
    .bind(&idempotency.route)
    .bind(&idempotency.key)
    .fetch_optional(tx.as_mut())
    .await?
    .ok_or(AuditTaskError::Internal("idempotency record disappeared"))?;
    let stored_hash: String = existing.try_get("request_hash")?;
    if stored_hash != idempotency.request_hash {
        return Err(AuditTaskError::IdempotencyConflict);
    }
    let status: Option<i32> = existing.try_get("response_status")?;
    let body: Option<Json<Value>> = existing.try_get("response_body")?;
    match (status, body) {
        (Some(_), Some(body)) => Ok(Some(body.0)),
        _ => Err(AuditTaskError::Conflict(
            "Idempotent request is still in progress.",
        )),
    }
}

pub(crate) async fn complete_audit_idempotency<T: serde::Serialize>(
    tx: &mut Transaction<'_, Postgres>,
    idempotency: &RemediationIdempotency,
    response: &T,
) -> Result<(), AuditTaskError> {
    let body = serde_json::to_value(response)
        .map_err(|_| AuditTaskError::Internal("idempotency response encoding"))?;
    let size = serde_json::to_vec(&body).map_or(usize::MAX, |bytes| bytes.len());
    if size > MAX_IDEMPOTENCY_BODY_BYTES {
        return Err(AuditTaskError::Internal("idempotency response too large"));
    }
    sqlx::query(
        "UPDATE audit_idempotency_keys \
         SET response_status = 200, response_body = $4 \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3",
    )
    .bind(&idempotency.actor_key)
    .bind(&idempotency.route)
    .bind(&idempotency.key)
    .bind(Json(body))
    .execute(tx.as_mut())
    .await?;
    Ok(())
}

fn validate_finding_key(finding_key: &str) -> Result<(), AuditTaskError> {
    if !is_valid_finding_key(finding_key) {
        return Err(AuditTaskError::Validation(vec![ValidationIssue::path(
            "/finding_key",
            "invalid_format",
            "Finding key must be a lowercase kebab-case slug of at most 64 characters.",
        )]));
    }
    Ok(())
}

async fn lock_report_for_mutation(
    tx: &mut Transaction<'_, Postgres>,
    report_id: Uuid,
) -> Result<AuditReportRecord, AuditTaskError> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {REPORT_COLUMNS} FROM audit_reports WHERE id = $1 FOR UPDATE"
    )))
    .bind(report_id)
    .fetch_optional(tx.as_mut())
    .await?
    .ok_or(AuditTaskError::NotFound)?;
    let report = map_report_row(&row)?;
    let project_status: Option<String> =
        sqlx::query_scalar("SELECT status FROM projects WHERE id = $1 FOR SHARE")
            .bind(report.project_id)
            .fetch_optional(tx.as_mut())
            .await?;
    match project_status.as_deref() {
        Some("active") => Ok(report),
        Some("archived") => Err(AuditTaskError::Archived),
        Some(_) => Err(AuditTaskError::CorruptRow("project status")),
        None => Err(AuditTaskError::NotFound),
    }
}

async fn current_finding_status(
    tx: &mut Transaction<'_, Postgres>,
    report: &AuditReportRecord,
    finding_key: &str,
) -> Result<AuditFindingStatus, AuditTaskError> {
    let linked: Option<Uuid> = sqlx::query_scalar(
        "SELECT remediation_task_id FROM audit_remediation_links \
         WHERE report_id = $1 AND finding_key = $2",
    )
    .bind(report.id)
    .bind(finding_key)
    .fetch_optional(tx.as_mut())
    .await?;
    if linked.is_some() {
        return Ok(AuditFindingStatus::Created);
    }
    let raw: Option<String> = sqlx::query_scalar(
        "SELECT status FROM audit_finding_states \
         WHERE report_id = $1 AND finding_key = $2 FOR UPDATE",
    )
    .bind(report.id)
    .bind(finding_key)
    .fetch_optional(tx.as_mut())
    .await?;
    match raw {
        Some(raw) => AuditFindingStatus::parse(&raw)
            .ok_or(AuditTaskError::CorruptRow("audit finding state status")),
        None => Ok(AuditFindingStatus::Open),
    }
}

async fn load_finding_states_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    report_id: Uuid,
) -> Result<BTreeMap<String, AuditFindingStateRecord>, AuditTaskError> {
    let sql = format!(
        "SELECT {FINDING_STATE_COLUMNS} FROM audit_finding_states \
         WHERE report_id = $1 ORDER BY finding_key ASC"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(report_id)
        .fetch_all(tx.as_mut())
        .await?;
    let mut states = BTreeMap::new();
    for row in &rows {
        let state = map_finding_state_row(row)?;
        states.insert(state.finding_key.clone(), state);
    }
    Ok(states)
}

pub(crate) async fn mark_finding_created(
    tx: &mut Transaction<'_, Postgres>,
    report_id: Uuid,
    finding_key: &str,
    now: OffsetDateTime,
) -> Result<(), AuditTaskError> {
    let result = sqlx::query(
        "INSERT INTO audit_finding_states \
            (report_id, finding_key, status, dismiss_reason, dismissed_at, dismissed_by, \
             restored_at, restored_by, metadata, created_at, updated_at) \
         VALUES ($1, $2, 'created', NULL, NULL, NULL, NULL, NULL, '{}'::jsonb, $3, $3) \
         ON CONFLICT (report_id, finding_key) DO UPDATE SET \
            status = 'created', dismiss_reason = NULL, dismissed_at = NULL, \
            dismissed_by = NULL, updated_at = EXCLUDED.updated_at \
         WHERE audit_finding_states.status <> 'created'",
    )
    .bind(report_id)
    .bind(finding_key)
    .bind(now)
    .execute(tx.as_mut())
    .await;
    if let Err(error) = result {
        return Err(map_state_write_error(error));
    }
    Ok(())
}

fn map_state_write_error(error: sqlx::Error) -> AuditTaskError {
    if let Some(database_error) = error.as_database_error() {
        match database_error.code().as_deref() {
            Some("23505") => {
                return AuditTaskError::Conflict("Audit finding state already exists.");
            }
            Some("23514" | "23503" | "42501") => {
                return AuditTaskError::Conflict(
                    "Audit finding state failed consistency validation.",
                );
            }
            _ => {}
        }
    }
    AuditTaskError::Database(error)
}

fn finding_action_metadata(action: &str, context: &FindingActionContext) -> Value {
    json!({
        "action": action,
        "actor_account_id": context.actor_account_id,
        "token_id": context.token_id,
        "request_id": context.request_meta.request_id,
    })
}

async fn record_finding_action_audit(
    tx: &mut Transaction<'_, Postgres>,
    context: &FindingActionContext,
    project_id: Uuid,
    report_id: Uuid,
    action: &str,
    metadata: Value,
) -> Result<(), AuditTaskError> {
    let mut actor = AuditActor::user(context.actor_account_id);
    if let Some(token_id) = context.token_id {
        actor = actor.with_token_id(token_id);
    }
    let mut record = AuditRecord::custom(actor, action)
        .with_project_id(project_id)
        .with_target_ref("audit_report", report_id)
        .with_metadata(metadata);
    if let Some(request_id) = context.request_meta.request_id {
        record = record.with_request_id(request_id);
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

fn map_create_task_error(error: QueueError) -> AuditTaskError {
    match error {
        QueueError::Validation(message) => AuditTaskError::Validation(vec![ValidationIssue::body(
            "",
            "invalid_reference",
            message,
        )]),
        other => AuditTaskError::from(other),
    }
}

fn build_remediation_response(
    report_id: Uuid,
    links_with_tasks: &[RemediationLinkWithTask],
) -> Result<CreateRemediationTasksResponse, AuditTaskError> {
    let mut links = Vec::with_capacity(links_with_tasks.len());
    let mut tasks = Vec::with_capacity(links_with_tasks.len());
    for item in links_with_tasks {
        links.push(AuditRemediationLinkView {
            report_id: AuditReportId::from_uuid(item.link.report_id),
            finding_key: item.link.finding_key.clone(),
            remediation_task_id: TaskId::from_uuid(item.link.remediation_task_id),
            created_at: timestamp(item.link.created_at)?,
        });
        tasks.push(task_view(&item.task)?);
    }
    Ok(CreateRemediationTasksResponse {
        report_id: AuditReportId::from_uuid(report_id),
        links,
        tasks,
    })
}

fn task_view(task: &TaskRecord) -> Result<TaskView, AuditTaskError> {
    Ok(TaskView {
        id: TaskId::from_uuid(task.id),
        project_id: atrium_contracts::ids::ProjectId::from_uuid(task.project_id),
        parent_id: task.parent_id.map(TaskId::from_uuid),
        team_id: task.team_id.map(atrium_contracts::ids::TeamId::from_uuid),
        required_capabilities: task.required_capabilities.clone(),
        depends_on_task_ids: task
            .depends_on_task_ids
            .iter()
            .copied()
            .map(TaskId::from_uuid)
            .collect(),
        title: task.title.clone(),
        description: (!task.description.is_empty()).then(|| task.description.clone()),
        kind: WireTaskKind::from(task.kind),
        status: WireTaskStatus::from(task.status),
        priority: task.priority,
        role_key: task.role_key.clone(),
        acceptance_criteria: task.acceptance_criteria.clone(),
        retry_guidance: task.retry_guidance.clone(),
        attempts_used: task.attempts_used,
        max_attempts: task.max_attempts,
        infrastructure_attempts: task.infra_attempts,
        last_feedback_signature: task.last_feedback_signature.clone(),
        same_signature_streak: task.same_signature_streak,
        needs_attention_reason: task.needs_attention_reason.clone(),
        branch_name: task.branch_name.clone(),
        autonomy_session_id: task
            .autonomy_session_id
            .map(atrium_contracts::ids::AutonomySessionId::from_uuid),
        autonomy_proposal_id: task
            .autonomy_proposal_id
            .map(atrium_contracts::ids::AutonomyProposalId::from_uuid),
        autonomy_scope: task.autonomy_scope.clone(),
        created_by: task.created_by.map(AccountId::from_uuid),
        created_by_name: None,
        pending_approver_id: task.pending_approver_id.map(AccountId::from_uuid),
        updated_by: task.updated_by.map(AccountId::from_uuid),
        revision: task.revision,
        created_at: timestamp(task.created_at)?,
        updated_at: timestamp(task.updated_at)?,
    })
}

async fn record_remediation_audit(
    tx: &mut Transaction<'_, Postgres>,
    context: &RemediationContext,
    project_id: Uuid,
    report_id: Uuid,
    finding_keys: &[String],
    task_ids: &[Uuid],
    created_count: u32,
) -> Result<(), AuditTaskError> {
    let mut actor = AuditActor::user(context.actor_account_id);
    if let Some(token_id) = context.token_id {
        actor = actor.with_token_id(token_id);
    }
    let mut record = AuditRecord::custom(actor, "audit.remediation_created")
        .with_project_id(project_id)
        .with_target_ref("audit_report", report_id)
        .with_metadata(json!({
            "report_id": report_id,
            "finding_keys": finding_keys,
            "remediation_task_ids": task_ids,
            "created_count": created_count,
        }));
    if let Some(request_id) = context.request_meta.request_id {
        record = record.with_request_id(request_id);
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

fn timestamp(value: OffsetDateTime) -> Result<WireTimestamp, AuditTaskError> {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000)
        .map_err(|_| AuditTaskError::Internal("timestamp overflow"))?;
    WireTimestamp::from_unix_millis(millis)
        .map_err(|_| AuditTaskError::Internal("timestamp conversion"))
}

fn map_report_row(row: &sqlx::postgres::PgRow) -> Result<AuditReportRecord, AuditTaskError> {
    let scope_value: Json<Value> = row
        .try_get("scope")
        .map_err(|_| AuditTaskError::CorruptRow("audit report scope"))?;
    let finding_value: Json<Value> = row
        .try_get("findings")
        .map_err(|_| AuditTaskError::CorruptRow("audit report findings"))?;
    let redaction_value: Json<Value> = row
        .try_get("redaction")
        .map_err(|_| AuditTaskError::CorruptRow("audit report redaction"))?;
    let artifacts_value: Json<Value> = row
        .try_get("artifact_refs")
        .map_err(|_| AuditTaskError::CorruptRow("audit report artifacts"))?;
    let schema_raw: i32 = row
        .try_get("schema_version")
        .map_err(|_| AuditTaskError::CorruptRow("audit report schema"))?;
    let content_raw: i32 = row
        .try_get("content_bytes")
        .map_err(|_| AuditTaskError::CorruptRow("audit report bytes"))?;
    let scope: AuditScope = serde_json::from_value(scope_value.0)
        .map_err(|_| AuditTaskError::CorruptRow("audit report scope"))?;
    let findings = serde_json::from_value(finding_value.0)
        .map_err(|_| AuditTaskError::CorruptRow("audit report findings"))?;
    let redaction: AuditRedactionInfo = serde_json::from_value(redaction_value.0)
        .map_err(|_| AuditTaskError::CorruptRow("audit report redaction"))?;
    let artifact_refs: Vec<WorkerArtifactRef> = serde_json::from_value(artifacts_value.0)
        .map_err(|_| AuditTaskError::CorruptRow("audit report artifacts"))?;
    Ok(AuditReportRecord {
        id: row
            .try_get("id")
            .map_err(|_| AuditTaskError::CorruptRow("audit report id"))?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| AuditTaskError::CorruptRow("audit report project"))?,
        task_id: row
            .try_get("task_id")
            .map_err(|_| AuditTaskError::CorruptRow("audit report task"))?,
        run_id: row
            .try_get("run_id")
            .map_err(|_| AuditTaskError::CorruptRow("audit report run"))?,
        schema_version: u32::try_from(schema_raw)
            .map_err(|_| AuditTaskError::CorruptRow("audit report schema"))?,
        summary: row
            .try_get("summary")
            .map_err(|_| AuditTaskError::CorruptRow("audit report summary"))?,
        scope,
        findings,
        content_bytes: u64::try_from(content_raw)
            .map_err(|_| AuditTaskError::CorruptRow("audit report bytes"))?,
        redaction,
        artifact_refs,
        created_at: row
            .try_get("created_at")
            .map_err(|_| AuditTaskError::CorruptRow("audit report created_at"))?,
        links: Vec::new(),
        finding_states: BTreeMap::new(),
    })
}

fn map_link_row(row: &sqlx::postgres::PgRow) -> Result<AuditRemediationLinkRecord, AuditTaskError> {
    Ok(AuditRemediationLinkRecord {
        report_id: row
            .try_get("report_id")
            .map_err(|_| AuditTaskError::CorruptRow("audit link report"))?,
        finding_key: row
            .try_get("finding_key")
            .map_err(|_| AuditTaskError::CorruptRow("audit link finding"))?,
        remediation_task_id: row
            .try_get("remediation_task_id")
            .map_err(|_| AuditTaskError::CorruptRow("audit link task"))?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| AuditTaskError::CorruptRow("audit link created_at"))?,
    })
}

fn map_finding_state_row(
    row: &sqlx::postgres::PgRow,
) -> Result<AuditFindingStateRecord, AuditTaskError> {
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| AuditTaskError::CorruptRow("audit finding state status"))?;
    let status = AuditFindingStatus::parse(&status_raw)
        .ok_or(AuditTaskError::CorruptRow("audit finding state status"))?;
    let metadata: Json<Value> = row
        .try_get("metadata")
        .map_err(|_| AuditTaskError::CorruptRow("audit finding state metadata"))?;
    Ok(AuditFindingStateRecord {
        report_id: row
            .try_get("report_id")
            .map_err(|_| AuditTaskError::CorruptRow("audit finding state report"))?,
        finding_key: row
            .try_get("finding_key")
            .map_err(|_| AuditTaskError::CorruptRow("audit finding state finding"))?,
        status,
        dismiss_reason: row
            .try_get("dismiss_reason")
            .map_err(|_| AuditTaskError::CorruptRow("audit finding state reason"))?,
        dismissed_at: row
            .try_get("dismissed_at")
            .map_err(|_| AuditTaskError::CorruptRow("audit finding state dismissed_at"))?,
        dismissed_by: row
            .try_get("dismissed_by")
            .map_err(|_| AuditTaskError::CorruptRow("audit finding state dismissed_by"))?,
        restored_at: row
            .try_get("restored_at")
            .map_err(|_| AuditTaskError::CorruptRow("audit finding state restored_at"))?,
        restored_by: row
            .try_get("restored_by")
            .map_err(|_| AuditTaskError::CorruptRow("audit finding state restored_by"))?,
        metadata: metadata.0,
        created_at: row
            .try_get("created_at")
            .map_err(|_| AuditTaskError::CorruptRow("audit finding state created_at"))?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| AuditTaskError::CorruptRow("audit finding state updated_at"))?,
    })
}

async fn load_report_with_relations(
    connection: &mut PgConnection,
    report_id: Uuid,
) -> Result<Option<AuditReportRecord>, AuditTaskError> {
    let sql = format!("SELECT {REPORT_COLUMNS} FROM audit_reports WHERE id = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(report_id)
        .fetch_optional(&mut *connection)
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let mut record = map_report_row(&row)?;
    let links_sql = format!(
        "SELECT {LINK_COLUMNS} FROM audit_remediation_links \
         WHERE report_id = $1 ORDER BY created_at ASC, finding_key ASC"
    );
    let link_rows = sqlx::query(sqlx::AssertSqlSafe(links_sql))
        .bind(report_id)
        .fetch_all(&mut *connection)
        .await?;
    for row in &link_rows {
        record.links.push(map_link_row(row)?);
    }
    let states_sql = format!(
        "SELECT {FINDING_STATE_COLUMNS} FROM audit_finding_states \
         WHERE report_id = $1 ORDER BY finding_key ASC"
    );
    let state_rows = sqlx::query(sqlx::AssertSqlSafe(states_sql))
        .bind(report_id)
        .fetch_all(&mut *connection)
        .await?;
    for row in &state_rows {
        let state = map_finding_state_row(row)?;
        record
            .finding_states
            .insert(state.finding_key.clone(), state);
    }
    Ok(Some(record))
}

/// Validates, redacts and persists one audit report transactionally with `audit.report_created`
/// event and audit rows.
///
/// # Errors
///
/// Returns `QueueError` for task/run mismatch, validation, duplicate report or database failures.
#[allow(clippy::too_many_lines)]
pub async fn persist_audit_report_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    context: &CompletionContext,
    report: &AuditReportPayload,
    redaction: AuditRedactionInfo,
    artifact_refs: &[WorkerArtifactRef],
) -> Result<AuditReportRecord, QueueError> {
    if context.kind != CommandKind::RunTask {
        return Err(QueueError::Validation(
            "Audit report persistence requires a run_task completion.",
        ));
    }
    let run_id = context
        .run_id
        .ok_or(QueueError::Validation("Audit report requires a run id."))?;
    let row = sqlx::query(
        "SELECT t.project_id, t.kind, t.status, r.task_id \
         FROM tasks t JOIN runs r ON r.id = $2 WHERE t.id = $1",
    )
    .bind(context.task_id)
    .bind(run_id)
    .fetch_optional(tx.as_mut())
    .await?
    .ok_or(QueueError::NotFound("audit task/run"))?;
    let project_id: Uuid = row.try_get("project_id")?;
    let kind_raw: String = row.try_get("kind")?;
    let task_id_of_run: Uuid = row.try_get("task_id")?;
    if project_id != context.project_id || task_id_of_run != context.task_id || kind_raw != "audit"
    {
        return Err(QueueError::Validation(
            "Audit report task/run/project consistency check failed.",
        ));
    }
    if artifact_refs.len() > MAX_AUDIT_FINDINGS {
        return Err(QueueError::Validation(
            "Too many audit report artifact references.",
        ));
    }
    for artifact in artifact_refs {
        if let Err(issues) = artifact.validate()
            && !issues.is_empty()
        {
            return Err(QueueError::Validation(
                "Audit report artifact reference failed validation.",
            ));
        }
    }
    // Defense in depth: validate/redact here as well as in the completion hook so direct callers
    // cannot persist an unredacted or invalid report.
    let (redacted_report, effective_redaction) = validate_and_redact_audit_report(report)
        .map_err(|_| QueueError::Validation("Audit report failed contract validation."))?;
    let report = &redacted_report;
    let marker_fields = redacted_marker_fields(report);
    let redaction = AuditRedactionInfo {
        redacted: redaction.redacted || effective_redaction.redacted || marker_fields > 0,
        redacted_fields: redaction
            .redacted_fields
            .max(effective_redaction.redacted_fields)
            .max(marker_fields),
    };
    let content_bytes = audit_report_bytes(report);
    let content_i32 = i32::try_from(content_bytes)
        .map_err(|_| QueueError::Validation("Audit report content is too large."))?;
    let scope_value = serde_json::to_value(&report.scope)
        .map_err(|_| QueueError::Internal("audit report scope encoding"))?;
    let findings_value = serde_json::to_value(&report.findings)
        .map_err(|_| QueueError::Internal("audit report findings encoding"))?;
    let redaction_value = serde_json::to_value(redaction)
        .map_err(|_| QueueError::Internal("audit report redaction encoding"))?;
    let artifacts_value = serde_json::to_value(artifact_refs)
        .map_err(|_| QueueError::Internal("audit report artifacts encoding"))?;
    let artifacts_value =
        atrium_core::redaction::RedactionConfig::default().redact_json_value(&artifacts_value);
    let id = Uuid::now_v7();
    let insert = sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO audit_reports \
            (id, project_id, task_id, run_id, schema_version, summary, scope, findings, \
             content_bytes, redaction, artifact_refs, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) \
         RETURNING {REPORT_COLUMNS}"
    )))
    .bind(id)
    .bind(project_id)
    .bind(context.task_id)
    .bind(run_id)
    .bind(i32::try_from(report.schema_version).unwrap_or(1))
    .bind(&report.summary)
    .bind(Json(scope_value))
    .bind(Json(findings_value))
    .bind(content_i32)
    .bind(Json(redaction_value))
    .bind(Json(artifacts_value))
    .bind(context.recorded_at)
    .fetch_one(tx.as_mut())
    .await;
    let record = match insert {
        Ok(row) => map_report_row(&row).map_err(|_| QueueError::CorruptRow("audit report row"))?,
        Err(error) if crate::queue::error::is_unique_violation(&error) => {
            return Err(QueueError::Conflict(
                "Audit report already exists for this run.",
            ));
        }
        Err(error) if is_constraint_violation(&error) => {
            return Err(QueueError::Validation(
                "Audit report failed project/task consistency validation.",
            ));
        }
        Err(error) => return Err(QueueError::Database(error)),
    };
    let actor = context
        .worker_id
        .map_or(QueueActor::System, QueueActor::Worker);
    let findings_count = u32::try_from(record.findings.len())
        .map_err(|_| QueueError::Internal("audit findings count"))?;
    let event_payload = serde_json::to_value(AuditReportCreatedPayload {
        report_id: AuditReportId::from_uuid(record.id),
        task_id: TaskId::from_uuid(record.task_id),
        run_id: RunId::from_uuid(record.run_id),
        findings_count,
        content_bytes: record.content_bytes,
        redacted: redaction.redacted,
    })
    .map_err(|_| QueueError::Internal("audit report event encoding"))?;
    let event = NewEvent::new(
        AUDIT_REPORT_CREATED_EVENT,
        Some(project_id),
        actor,
        event_payload,
        context.recorded_at,
    )
    .with_links(Some(record.task_id), Some(record.run_id), context.worker_id)
    .with_resource("audit_report", record.id.to_string(), Some(1));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        actor,
        "audit.report_created",
        Some(project_id),
        "audit_report",
        record.id,
        json!({
            "report_id": record.id,
            "task_id": record.task_id,
            "run_id": record.run_id,
            "findings_count": record.findings.len(),
            "content_bytes": record.content_bytes,
            "redacted": redaction.redacted,
        }),
    )
    .await?;
    super::requests::auto_create_remediation_for_report_in_tx(
        tx,
        context.task_id,
        &record,
        context.recorded_at,
    )
    .await?;
    Ok(record)
}

fn is_constraint_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .is_some_and(|code| matches!(code.as_ref(), "23514" | "23503"))
}

fn redacted_marker_fields(report: &AuditReportPayload) -> u32 {
    let marker = atrium_core::redaction::REDACTED;
    let mut count = 0u32;
    let mut check = |text: &str| {
        if text.contains(marker) {
            count = count.saturating_add(1);
        }
    };
    check(&report.summary);
    check(&report.scope.description);
    for path in &report.scope.paths {
        check(path);
    }
    for finding in &report.findings {
        if let Some(title) = finding.title.as_deref() {
            check(title);
        }
        check(&finding.description);
        check(&finding.recommended_remediation);
        for reference in &finding.evidence_refs {
            check(reference);
        }
    }
    count
}

fn envelope_has_error(stored_result: &Value) -> bool {
    stored_result
        .get("error")
        .is_some_and(|value| !value.is_null())
}

/// Validates and persists the structured audit report for a completed `run_task` result.
///
/// Returns [`AuditCompletionRecord::NotAudit`] for non-audit/non-run-task completions,
/// [`AuditCompletionRecord::Delegate`] for audit failures/dirty results that the wrapped
/// completion hook handles through the shared classifier, [`AuditCompletionRecord::Persisted`]
/// after the report is stored with events/audit, or [`AuditCompletionRecord::Invalid`] when a
/// claimed-successful audit result is missing or violates the strict report contract (so the
/// caller can delegate a classified failure and never mark the audit task Done).
///
/// # Errors
///
/// Returns database/consistency errors while persisting a valid report.
pub async fn record_audit_report_after_completion(
    tx: &mut Transaction<'_, Postgres>,
    context: &CompletionContext,
) -> Result<AuditCompletionRecord, QueueError> {
    if context.kind != CommandKind::RunTask {
        return Ok(AuditCompletionRecord::NotAudit);
    }
    let task_kind: Option<String> = sqlx::query_scalar("SELECT kind FROM tasks WHERE id = $1")
        .bind(context.task_id)
        .fetch_optional(tx.as_mut())
        .await?;
    if task_kind.as_deref() != Some("audit") {
        return Ok(AuditCompletionRecord::NotAudit);
    }
    if context.status != CommandCompletionStatus::Succeeded
        || envelope_has_error(&context.stored_result)
    {
        return Ok(AuditCompletionRecord::Delegate);
    }
    let Some(result_value) = context
        .stored_result
        .get("result")
        .filter(|value| !value.is_null())
        .cloned()
    else {
        return Ok(AuditCompletionRecord::Invalid {
            message: "Succeeded audit result is missing its audit report payload.".to_owned(),
        });
    };
    let result: RunTaskResult = match serde_json::from_value(result_value) {
        Ok(result) => result,
        Err(_) => {
            return Ok(AuditCompletionRecord::Invalid {
                message: "Succeeded audit result payload is malformed.".to_owned(),
            });
        }
    };
    if result.dirty_tree || result.failure.is_some() {
        return Ok(AuditCompletionRecord::Delegate);
    }
    let Some(report) = result.audit_report.as_ref() else {
        return Ok(AuditCompletionRecord::Invalid {
            message: "Succeeded audit result is missing audit_report.".to_owned(),
        });
    };
    let (redacted, mut redaction) = match validate_and_redact_audit_report(report) {
        Ok(value) => value,
        Err(issues) => {
            let first = issues.first();
            return Ok(AuditCompletionRecord::Invalid {
                message: format!(
                    "Audit report failed contract validation ({} issue(s); first at {}: {}).",
                    issues.len(),
                    first.map_or("/", |issue| if issue.path.is_empty() {
                        "/"
                    } else {
                        &issue.path
                    }),
                    first.map_or("invalid", |issue| issue.code.as_str()),
                ),
            });
        }
    };
    // Upstream queue/worker redaction may already have replaced secrets with `[REDACTED]`
    // before this validation pass; record that redaction occurred in persisted metadata.
    let marker_fields = redacted_marker_fields(&redacted);
    if marker_fields > 0 {
        redaction.redacted = true;
        redaction.redacted_fields = redaction.redacted_fields.max(marker_fields);
    }
    let record =
        persist_audit_report_in_tx(tx, context, &redacted, redaction, &result.artifacts).await?;
    Ok(AuditCompletionRecord::Persisted(Box::new(record)))
}
