//! MCP tool handlers: read queries and proposal-only writes over PostgreSQL.
//!
//! Every handler delegates role/visibility/archive checks to `AccessPolicy` through the shared
//! `api::access` helpers, PAT scope/read-only checks to the transport, task creation to
//! `create_task_in_tx`, knowledge proposals to `KnowledgeService::propose` and capture proposals
//! to the P3-owned `mcp_capture_proposals` inbox. Outputs are sanitized (secret-redacted and
//! size-bounded) before MCP wrapping.

use std::collections::BTreeSet;
use std::fmt::Display;

use atrium_contracts::common::{Metadata, TokenUsage};
use atrium_contracts::domain::{
    FailureClass as WireFailureClass, FailureReason as WireFailureReason, MergePolicy,
    RunStatus as WireRunStatus, TaskKind as WireTaskKind, TaskStatus as WireTaskStatus,
};
use atrium_contracts::events::CaptureEventPayload;
use atrium_contracts::ids::{
    AccountId, CaptureId, ProjectId, ReviewDecisionId, RunId, TaskId, WorkerId,
};
use atrium_contracts::knowledge::{KnowledgeDocumentView, KnowledgePage};
use atrium_contracts::mcp::{
    CaptureProposalStatus, CaptureProposalView, CaptureProposeInput, KnowledgeListInput,
    KnowledgeProposeInput, ProjectGetInput, ProjectListInput, RunEvidenceGetInput, RunListInput,
    TOOL_CAPTURE_PROPOSE, TOOL_KNOWLEDGE_LIST, TOOL_KNOWLEDGE_PROPOSE, TOOL_PROJECT_GET,
    TOOL_PROJECT_LIST, TOOL_RUN_EVIDENCE_GET, TOOL_RUN_LIST, TOOL_TASK_CREATE, TOOL_TASK_GET,
    TOOL_TASK_LIST, TaskCreateInput, TaskDetailView, TaskGetInput, TaskListInput,
    is_valid_idempotency_key, tool_spec,
};
use atrium_contracts::projects::{ProjectPage, ProjectStatus, ProjectView};
use atrium_contracts::reviews::{
    ReviewDecisionSource as WireReviewDecisionSource,
    ReviewDecisionVerdict as WireReviewDecisionVerdict, ReviewDecisionView, ReviewSummaryView,
};
use atrium_contracts::runs::{
    FailureSummaryView, RunEvidenceView, RunPage, RunView, VerifyResultView,
};
use atrium_contracts::tasks::{GoalSummaryView, TaskPage, TaskView};
use atrium_contracts::validation::{Validate, ValidationIssue};
use atrium_contracts::{ErrorCode as ContractErrorCode, ErrorDetails, HEADER_IDEMPOTENCY_KEY};
use atrium_core::knowledge::DocumentStatus;
use atrium_core::redaction::{RedactionConfig, bound_text, is_sensitive_field_name};
use atrium_core::{ParentGoalStatusRule, ReviewVerdict as CoreReviewVerdict};
use axum::http::HeaderMap;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use sqlx::{Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{Actor, record_audit_in_tx, require_actor};
use crate::api::http::{
    CursorPosition, database_error, datetime_from_micros, datetime_micros, decode_cursor,
    encode_cursor, escape_like_pattern, internal_error, timestamp_from_datetime,
};
use crate::artifacts::list_artifacts_for_run;
use crate::audit::AuditRecord;
use crate::auth::{Principal, RequestContext};
use crate::authz::{AccessPolicy, Capability, ProjectListScope};
use crate::error::{ApiError, ErrorCode};
use crate::knowledge::{
    IdempotencyContext, KnowledgeKeysetPosition, KnowledgeRequestMeta, KnowledgeService,
    KnowledgeServiceError, ListKnowledgeFilter, ProposalContext, WriteOutcome, request_fingerprint,
};
use crate::mcp::idempotency::{self, ClaimOutcome, IdempotencyError};
use crate::mcp::{
    McpError, ToolOutcome, audit_actor, audit_denial, authorize_project_mcp, denial_reason,
    enforce_tool_access, lock_and_authorize_project_mcp,
};
use crate::queue::rows::{RUN_COLUMNS, TASK_COLUMNS, map_run_row, map_task_row};
use crate::queue::{
    CreateTaskInput, NewEvent, QueueActor, QueueError, QueueService, TaskRecord,
    append_event_in_tx, create_task_in_tx, load_task_in_tx, parse_task_status,
};

const DEFAULT_LIMIT: u32 = 50;
const MAX_OUTPUT_STRING_CHARS: usize = 8000;
const MAX_OUTPUT_ARRAY_ITEMS: usize = 200;
const MAX_EVIDENCE_TEXT_CHARS: usize = 4000;

pub(crate) async fn execute_tool(
    state: &AppState,
    principal: &Principal,
    context: &RequestContext,
    headers: &HeaderMap,
    tool: &str,
    arguments: serde_json::Map<String, Value>,
) -> Result<ToolOutcome, McpError> {
    let spec = tool_spec(tool).ok_or_else(|| {
        McpError::tool(ContractErrorCode::NotFound, "Unknown or unsupported tool.")
    })?;
    enforce_tool_access(
        state,
        principal,
        context,
        tool,
        spec.read_only,
        spec.required_scope,
    )
    .await?;
    let actor = require_mcp_actor(principal)?;
    let args = Value::Object(arguments);
    let outcome = match tool {
        TOOL_PROJECT_LIST => {
            let input: ProjectListInput = parse_args(args)?;
            project_list(state, &actor, input).await?
        }
        TOOL_PROJECT_GET => {
            let input: ProjectGetInput = parse_args(args)?;
            project_get(state, &actor, context, input).await?
        }
        TOOL_TASK_LIST => {
            let input: TaskListInput = parse_args(args)?;
            task_list(state, &actor, context, input).await?
        }
        TOOL_TASK_GET => {
            let input: TaskGetInput = parse_args(args)?;
            task_get(state, &actor, context, input).await?
        }
        TOOL_RUN_LIST => {
            let input: RunListInput = parse_args(args)?;
            run_list(state, &actor, context, input).await?
        }
        TOOL_RUN_EVIDENCE_GET => {
            let input: RunEvidenceGetInput = parse_args(args)?;
            run_evidence_get(state, &actor, context, input).await?
        }
        TOOL_KNOWLEDGE_LIST => {
            let input: KnowledgeListInput = parse_args(args)?;
            knowledge_list(state, &actor, context, input).await?
        }
        TOOL_TASK_CREATE => {
            let input: TaskCreateInput = parse_args(args)?;
            task_create(state, &actor, context, headers, input).await?
        }
        TOOL_KNOWLEDGE_PROPOSE => {
            let input: KnowledgeProposeInput = parse_args(args)?;
            knowledge_propose(state, &actor, context, headers, input).await?
        }
        TOOL_CAPTURE_PROPOSE => {
            let input: CaptureProposeInput = parse_args(args)?;
            capture_propose(state, &actor, context, headers, input).await?
        }
        _ => {
            return Err(McpError::tool(
                ContractErrorCode::NotFound,
                "Unknown or unsupported tool.",
            ));
        }
    };
    let mut data = outcome.data;
    sanitize_value(&mut data, 0);
    Ok(ToolOutcome {
        data,
        replayed: outcome.replayed,
    })
}

fn parse_args<T: DeserializeOwned>(args: Value) -> Result<T, McpError> {
    serde_json::from_value(args).map_err(|_| McpError::malformed_arguments())
}

fn validate_input<T: Validate>(input: &T) -> Result<(), McpError> {
    input.validate().map_err(McpError::validation)
}

fn require_mcp_actor(principal: &Principal) -> Result<Actor<'_>, McpError> {
    require_actor(principal).map_err(McpError::Http)
}

fn row_error(error: &sqlx::Error, context: &'static str) -> McpError {
    McpError::Http(internal_error(context, error))
}

fn encode_error(error: impl Display, context: &'static str) -> McpError {
    McpError::Http(internal_error(context, &error))
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<Value, McpError> {
    serde_json::to_value(value).map_err(|error| encode_error(error, "MCP output encoding failed"))
}

fn map_queue_error(error: QueueError) -> McpError {
    McpError::Http(error.into())
}

fn map_idempotency_error(error: IdempotencyError) -> McpError {
    match error {
        IdempotencyError::Conflict => McpError::idempotency_conflict(),
        IdempotencyError::Incomplete => McpError::Http(ApiError::internal_error()),
        IdempotencyError::Database(error) => McpError::Http(database_error(&error)),
    }
}

fn map_knowledge_error(error: KnowledgeServiceError) -> McpError {
    match error {
        KnowledgeServiceError::Validation(errors) => McpError::validation(
            errors
                .iter()
                .map(|error| ValidationIssue::body(error.path(), error.code(), error.message()))
                .collect(),
        ),
        KnowledgeServiceError::Core(error) => McpError::validation(vec![ValidationIssue::body(
            error.path(),
            error.code(),
            error.message(),
        )]),
        KnowledgeServiceError::NotFound => McpError::Http(ApiError::not_found()),
        KnowledgeServiceError::Conflict(message) => {
            McpError::tool(ContractErrorCode::Conflict, message)
        }
        KnowledgeServiceError::Archived => McpError::Http(ApiError::new(
            ErrorCode::Conflict,
            "Project is archived and read-only.",
        )),
        KnowledgeServiceError::RevisionConflict { current } => McpError::Tool {
            code: ContractErrorCode::RevisionConflict,
            message: "Resource revision does not match.".to_owned(),
            details: Some(ErrorDetails {
                revision: Some(current),
                ..ErrorDetails::default()
            }),
        },
        KnowledgeServiceError::IdempotencyConflict => McpError::idempotency_conflict(),
        KnowledgeServiceError::CorruptRow(context) => {
            tracing::error!(context, "stored knowledge row is malformed");
            McpError::Http(ApiError::internal_error())
        }
        KnowledgeServiceError::Internal(context) => {
            tracing::error!(context, "knowledge operation failed");
            McpError::Http(ApiError::internal_error())
        }
        KnowledgeServiceError::Database(error) => McpError::Http(database_error(&error)),
    }
}

fn resolve_idempotency_key(
    input_key: Option<&str>,
    headers: &HeaderMap,
) -> Result<Option<String>, McpError> {
    let header_key = match headers.get(HEADER_IDEMPOTENCY_KEY) {
        None => None,
        Some(value) => {
            let raw = value.to_str().map_err(|_| {
                McpError::validation(vec![ValidationIssue::header(
                    "/Idempotency-Key",
                    "invalid_format",
                    "Idempotency-Key must be a printable header value.",
                )])
            })?;
            let trimmed = raw.trim();
            if !is_valid_idempotency_key(trimmed) {
                return Err(McpError::validation(vec![ValidationIssue::header(
                    "/Idempotency-Key",
                    "invalid_format",
                    "Idempotency-Key must be 1-200 printable non-control characters.",
                )]));
            }
            Some(trimmed.to_owned())
        }
    };
    let body_key = input_key.map(str::trim).map(str::to_owned);
    if let (Some(body), Some(header)) = (body_key.as_deref(), header_key.as_deref())
        && body != header
    {
        return Err(McpError::validation(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key header must match the idempotency_key argument.",
        )]));
    }
    Ok(body_key.or(header_key))
}

// ---------------------------------------------------------------------------
// Output sanitization
// ---------------------------------------------------------------------------

fn sanitize_value(value: &mut Value, depth: usize) {
    if depth > 32 {
        *value = Value::String("[truncated]".to_owned());
        return;
    }
    match value {
        Value::String(text) => {
            let redacted = RedactionConfig::default()
                .with_max_chars(MAX_OUTPUT_STRING_CHARS)
                .redact_text(text);
            *text = bound_text(&redacted, MAX_OUTPUT_STRING_CHARS);
        }
        Value::Array(items) => {
            if items.len() > MAX_OUTPUT_ARRAY_ITEMS {
                items.truncate(MAX_OUTPUT_ARRAY_ITEMS);
            }
            for item in items {
                sanitize_value(item, depth + 1);
            }
        }
        Value::Object(map) => {
            for (key, child) in map.iter_mut() {
                if is_sensitive_field_name(key) {
                    if !child.is_null() {
                        *child = Value::String("[REDACTED]".to_owned());
                    }
                } else {
                    sanitize_value(child, depth + 1);
                }
            }
        }
        _ => {}
    }
}

fn redact_bound(text: &str, max_chars: usize) -> String {
    let redacted = RedactionConfig::default()
        .with_max_chars(max_chars)
        .redact_text(text);
    bound_text(&redacted, max_chars)
}

// ---------------------------------------------------------------------------
// Project tools
// ---------------------------------------------------------------------------

const PROJECT_COLUMNS: &str = concat!(
    "p.id, p.name, p.slug, p.description, p.status, p.archived_at, p.default_branch, ",
    "p.repository_url, p.verify_command, p.review_policy, p.settings, p.created_by, ",
    "p.created_at, p.updated_at"
);

fn project_view_from_row(row: &PgRow) -> Result<ProjectView, McpError> {
    let status_raw: String = row
        .try_get("status")
        .map_err(|error| row_error(&error, "project status decode failed"))?;
    let status = match status_raw.as_str() {
        "active" => ProjectStatus::Active,
        "archived" => ProjectStatus::Archived,
        _ => return Err(McpError::Http(ApiError::internal_error())),
    };
    let review_raw: String = row
        .try_get("review_policy")
        .map_err(|error| row_error(&error, "project review policy decode failed"))?;
    let review_policy = match review_raw.as_str() {
        "human_approval" => MergePolicy::HumanApproval,
        "full_autonomy" => MergePolicy::FullAutonomy,
        _ => return Err(McpError::Http(ApiError::internal_error())),
    };
    let settings: Json<Value> = row
        .try_get("settings")
        .map_err(|error| row_error(&error, "project settings decode failed"))?;
    let settings: Metadata = match settings.0 {
        Value::Object(map) => map,
        _ => return Err(McpError::Http(ApiError::internal_error())),
    };
    let description: String = row
        .try_get("description")
        .map_err(|error| row_error(&error, "project description decode failed"))?;
    let archived_at: Option<OffsetDateTime> = row
        .try_get("archived_at")
        .map_err(|error| row_error(&error, "project archived_at decode failed"))?;
    let created_by: Uuid = row
        .try_get("created_by")
        .map_err(|error| row_error(&error, "project created_by decode failed"))?;
    let created_at: OffsetDateTime = row
        .try_get("created_at")
        .map_err(|error| row_error(&error, "project created_at decode failed"))?;
    let updated_at: OffsetDateTime = row
        .try_get("updated_at")
        .map_err(|error| row_error(&error, "project updated_at decode failed"))?;
    Ok(ProjectView {
        id: ProjectId::from_uuid(
            row.try_get("id")
                .map_err(|error| row_error(&error, "project id decode failed"))?,
        ),
        name: row
            .try_get("name")
            .map_err(|error| row_error(&error, "project name decode failed"))?,
        slug: row
            .try_get("slug")
            .map_err(|error| row_error(&error, "project slug decode failed"))?,
        description: (!description.is_empty()).then_some(description),
        status,
        archived_at: archived_at.map(timestamp_from_datetime).transpose()?,
        default_branch: row
            .try_get("default_branch")
            .map_err(|error| row_error(&error, "project branch decode failed"))?,
        repository_url: row
            .try_get("repository_url")
            .map_err(|error| row_error(&error, "project repo decode failed"))?,
        verify_command: row
            .try_get("verify_command")
            .map_err(|error| row_error(&error, "project verify decode failed"))?,
        review_policy,
        settings,
        created_by: AccountId::from_uuid(created_by),
        revision: 1,
        created_at: timestamp_from_datetime(created_at)?,
        updated_at: timestamp_from_datetime(updated_at)?,
    })
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ProjectCursorPayload {
    v: u8,
    scope: String,
    t: i64,
    id: Uuid,
}

fn decode_project_cursor(cursor: &str, scope: &str) -> Result<(OffsetDateTime, Uuid), McpError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(cursor.as_bytes())
        .map_err(|_| McpError::invalid_cursor())?;
    let payload: ProjectCursorPayload =
        serde_json::from_slice(&bytes).map_err(|_| McpError::invalid_cursor())?;
    if payload.v != 1 || payload.scope != scope {
        return Err(McpError::invalid_cursor());
    }
    let created_at = OffsetDateTime::from_unix_timestamp_nanos(i128::from(payload.t) * 1_000)
        .map_err(|_| McpError::invalid_cursor())?;
    Ok((created_at, payload.id))
}

fn encode_project_cursor(
    scope: &str,
    created_at: OffsetDateTime,
    id: Uuid,
) -> Result<String, McpError> {
    let micros = datetime_micros(created_at)?;
    let payload = ProjectCursorPayload {
        v: 1,
        scope: scope.to_owned(),
        t: micros,
        id,
    };
    let bytes = serde_json::to_vec(&payload)
        .map_err(|error| encode_error(error, "cursor encoding failed"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

async fn project_list(
    state: &AppState,
    actor: &Actor<'_>,
    input: ProjectListInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let status = input.status.unwrap_or(ProjectStatus::Active);
    let status_str = match status {
        ProjectStatus::Active => "active",
        ProjectStatus::Archived => "archived",
    };
    let q = input
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let scope = format!("projects:v1:status={status_str}:q={}", q.unwrap_or(""));
    let cursor = input
        .cursor
        .as_deref()
        .map(|raw| decode_project_cursor(raw, &scope))
        .transpose()?;
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);

    let allowed: Vec<Uuid> = actor
        .principal
        .project_ids
        .iter()
        .map(|project_id| project_id.as_uuid())
        .collect();
    if allowed.is_empty() {
        return Ok(ToolOutcome::applied(to_json(&ProjectPage::new(
            Vec::new(),
            None,
        ))?));
    }

    let mut builder =
        QueryBuilder::<Postgres>::new(format!("SELECT {PROJECT_COLUMNS} FROM projects p"));
    if AccessPolicy::project_list_scope(actor.global_role) == ProjectListScope::MemberProjects {
        builder
            .push(" JOIN project_memberships m ON m.project_id = p.id AND m.account_id = ")
            .push_bind(actor.account_id);
    }
    builder
        .push(" WHERE p.status = ")
        .push_bind(status_str)
        .push(" AND p.id = ANY(")
        .push_bind(allowed)
        .push(")");
    if let Some(q) = q {
        let pattern = format!("%{}%", escape_like_pattern(q));
        builder
            .push(" AND (p.name ILIKE ")
            .push_bind(pattern.clone())
            .push(" ESCAPE '\\' OR p.slug ILIKE ")
            .push_bind(pattern)
            .push(" ESCAPE '\\')");
    }
    if let Some((created_at, id)) = cursor {
        builder
            .push(" AND (p.created_at, p.id) < (")
            .push_bind(created_at)
            .push(", ")
            .push_bind(id)
            .push(")");
    }
    builder
        .push(" ORDER BY p.created_at DESC, p.id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let page_size =
        usize::try_from(limit).map_err(|_| McpError::Http(ApiError::internal_error()))?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    let mut last_position = None;
    for row in rows.iter().take(page_size) {
        let view = project_view_from_row(row)?;
        let created_at = row
            .try_get::<OffsetDateTime, _>("created_at")
            .map_err(|error| row_error(&error, "project cursor decode failed"))?;
        last_position = Some((created_at, view.id.as_uuid()));
        items.push(view);
    }
    let next_cursor = if has_more {
        last_position
            .map(|(created_at, id)| encode_project_cursor(&scope, created_at, id))
            .transpose()?
    } else {
        None
    };
    Ok(ToolOutcome::applied(to_json(&ProjectPage::new(
        items,
        next_cursor,
    ))?))
}

async fn project_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: ProjectGetInput,
) -> Result<ToolOutcome, McpError> {
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_PROJECT_GET,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let sql = format!("SELECT {PROJECT_COLUMNS} FROM projects p WHERE p.id = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    let view = project_view_from_row(&row)?;
    Ok(ToolOutcome::applied(to_json(&view)?))
}

// ---------------------------------------------------------------------------
// Task view + task tools
// ---------------------------------------------------------------------------

fn task_view(task: &TaskRecord) -> Result<TaskView, McpError> {
    Ok(TaskView {
        id: TaskId::from_uuid(task.id),
        project_id: ProjectId::from_uuid(task.project_id),
        parent_id: task.parent_id.map(TaskId::from_uuid),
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
        created_by: task.created_by.map(AccountId::from_uuid),
        updated_by: task.updated_by.map(AccountId::from_uuid),
        revision: task.revision,
        created_at: timestamp_from_datetime(task.created_at)?,
        updated_at: timestamp_from_datetime(task.updated_at)?,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskSortField {
    CreatedAt,
    UpdatedAt,
    Priority,
}

impl TaskSortField {
    fn column(self) -> &'static str {
        match self {
            Self::CreatedAt => "created_at",
            Self::UpdatedAt => "updated_at",
            Self::Priority => "priority",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TaskSort {
    field: TaskSortField,
    desc: bool,
}

impl TaskSort {
    const DEFAULT: Self = Self {
        field: TaskSortField::CreatedAt,
        desc: true,
    };

    fn parse(raw: Option<&str>) -> Result<Self, McpError> {
        let Some(raw) = raw else {
            return Ok(Self::DEFAULT);
        };
        let Some((field, direction)) = raw.split_once(':') else {
            return Err(McpError::malformed_arguments());
        };
        let field = match field {
            "created_at" => TaskSortField::CreatedAt,
            "updated_at" => TaskSortField::UpdatedAt,
            "priority" => TaskSortField::Priority,
            _ => return Err(McpError::malformed_arguments()),
        };
        let desc = match direction {
            "asc" => false,
            "desc" => true,
            _ => return Err(McpError::malformed_arguments()),
        };
        Ok(Self { field, desc })
    }

    fn token(self) -> &'static str {
        match (self.field, self.desc) {
            (TaskSortField::CreatedAt, true) => "created_at:desc",
            (TaskSortField::CreatedAt, false) => "created_at:asc",
            (TaskSortField::UpdatedAt, true) => "updated_at:desc",
            (TaskSortField::UpdatedAt, false) => "updated_at:asc",
            (TaskSortField::Priority, true) => "priority:desc",
            (TaskSortField::Priority, false) => "priority:asc",
        }
    }
}

fn task_list_scope(project_id: Uuid, input: &TaskListInput, sort: TaskSort) -> String {
    let statuses: BTreeSet<&str> = input.status.iter().map(|value| value.as_str()).collect();
    let kinds: BTreeSet<&str> = input.kind.iter().map(|value| value.as_str()).collect();
    let statuses = statuses.into_iter().collect::<Vec<_>>().join(",");
    let kinds = kinds.into_iter().collect::<Vec<_>>().join(",");
    let q = input.q.as_deref().map_or("", str::trim);
    let parent = input
        .parent_id
        .map_or_else(String::new, |id| id.as_uuid().to_string());
    let priority = input
        .priority
        .map_or_else(String::new, |value| value.to_string());
    let after = input
        .created_after
        .map_or_else(String::new, |value| value.to_string());
    let before = input
        .created_before
        .map_or_else(String::new, |value| value.to_string());
    format!(
        "tasks:v1:project={project_id}:status={statuses}:kind={kinds}:parent={parent}:\
         priority={priority}:q={q}:sort={}:after={after}:before={before}",
        sort.token()
    )
}

#[allow(clippy::too_many_lines)]
async fn task_list(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: TaskListInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_TASK_LIST,
        project_id,
        Capability::TaskRead,
        &["task:read"],
    )
    .await?;
    let sort = TaskSort::parse(input.sort.as_deref())?;
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    let scope = task_list_scope(project_id, &input, sort);
    let cursor = input
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope).map_err(|_| McpError::invalid_cursor()))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(TASK_COLUMNS);
    builder
        .push(" FROM tasks WHERE project_id = ")
        .push_bind(project_id);
    if !input.status.is_empty() {
        let values: Vec<String> = input
            .status
            .iter()
            .map(|status| status.as_str().to_owned())
            .collect();
        builder
            .push(" AND status = ANY(")
            .push_bind(values)
            .push(")");
    }
    if !input.kind.is_empty() {
        let values: Vec<String> = input
            .kind
            .iter()
            .map(|kind| kind.as_str().to_owned())
            .collect();
        builder.push(" AND kind = ANY(").push_bind(values).push(")");
    }
    if let Some(parent_id) = input.parent_id {
        builder
            .push(" AND parent_id = ")
            .push_bind(parent_id.as_uuid());
    }
    if let Some(priority) = input.priority {
        builder.push(" AND priority = ").push_bind(priority);
    }
    if let Some(q) = input
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let pattern = format!("%{}%", escape_like_pattern(q));
        builder
            .push(" AND (title ILIKE ")
            .push_bind(pattern.clone())
            .push(" ESCAPE '\\' OR description ILIKE ")
            .push_bind(pattern)
            .push(" ESCAPE '\\')");
    }
    if let Some(after) = input.created_after {
        builder
            .push(" AND created_at >= ")
            .push_bind(crate::api::http::datetime_from_timestamp(after)?);
    }
    if let Some(before) = input.created_before {
        builder
            .push(" AND created_at < ")
            .push_bind(crate::api::http::datetime_from_timestamp(before)?);
    }
    if let Some(cursor) = cursor {
        match sort.field {
            TaskSortField::CreatedAt => {
                let value = datetime_from_micros(cursor.key)?;
                if sort.desc {
                    builder
                        .push(" AND (created_at, id) < (")
                        .push_bind(value)
                        .push(", ")
                        .push_bind(cursor.id)
                        .push(")");
                } else {
                    builder
                        .push(" AND (created_at, id) > (")
                        .push_bind(value)
                        .push(", ")
                        .push_bind(cursor.id)
                        .push(")");
                }
            }
            TaskSortField::UpdatedAt => {
                let value = datetime_from_micros(cursor.key)?;
                if sort.desc {
                    builder
                        .push(" AND (updated_at, id) < (")
                        .push_bind(value)
                        .push(", ")
                        .push_bind(cursor.id)
                        .push(")");
                } else {
                    builder
                        .push(" AND (updated_at, id) > (")
                        .push_bind(value)
                        .push(", ")
                        .push_bind(cursor.id)
                        .push(")");
                }
            }
            TaskSortField::Priority => {
                let value = i32::try_from(cursor.key).map_err(|_| McpError::invalid_cursor())?;
                if sort.desc {
                    builder
                        .push(" AND (priority, id) < (")
                        .push_bind(value)
                        .push(", ")
                        .push_bind(cursor.id)
                        .push(")");
                } else {
                    builder
                        .push(" AND (priority, id) > (")
                        .push_bind(value)
                        .push(", ")
                        .push_bind(cursor.id)
                        .push(")");
                }
            }
        }
    }
    let direction = if sort.desc { " DESC" } else { " ASC" };
    builder
        .push(" ORDER BY ")
        .push(sort.field.column())
        .push(direction)
        .push(", id")
        .push(direction)
        .push(" LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let page_size =
        usize::try_from(limit).map_err(|_| McpError::Http(ApiError::internal_error()))?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    let mut last_cursor = None;
    for row in rows.iter().take(page_size) {
        let task = map_task_row(row).map_err(map_queue_error)?;
        let key = match sort.field {
            TaskSortField::CreatedAt => datetime_micros(task.created_at)?,
            TaskSortField::UpdatedAt => datetime_micros(task.updated_at)?,
            TaskSortField::Priority => i64::from(task.priority),
        };
        last_cursor = Some(CursorPosition { key, id: task.id });
        items.push(task_view(&task)?);
    }
    let next_cursor = if has_more {
        last_cursor
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    Ok(ToolOutcome::applied(to_json(&TaskPage::new(
        items,
        next_cursor,
    ))?))
}

#[allow(clippy::too_many_lines)]
async fn task_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: TaskGetInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let task_id = input.task_id.as_uuid();
    let sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = $1");
    let task_row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(task_id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    let task = map_task_row(&task_row).map_err(map_queue_error)?;
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_TASK_GET,
        task.project_id,
        Capability::TaskRead,
        &["task:read"],
    )
    .await?;
    let limit = input.children_limit.unwrap_or(DEFAULT_LIMIT);
    let child_sql = format!(
        "SELECT {TASK_COLUMNS} FROM tasks WHERE project_id = $1 AND parent_id = $2 \
         ORDER BY created_at ASC, id ASC LIMIT $3"
    );
    let child_rows = sqlx::query(sqlx::AssertSqlSafe(child_sql))
        .bind(task.project_id)
        .bind(task.id)
        .bind(i64::from(limit) + 1)
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let page_size =
        usize::try_from(limit).map_err(|_| McpError::Http(ApiError::internal_error()))?;
    let mut children = Vec::with_capacity(child_rows.len().min(page_size));
    for row in child_rows.iter().take(page_size) {
        let child = map_task_row(row).map_err(map_queue_error)?;
        children.push(task_view(&child)?);
    }
    let status_rows: Vec<String> = sqlx::query_scalar(
        "SELECT status FROM tasks WHERE project_id = $1 AND parent_id = $2 ORDER BY created_at ASC, id ASC",
    )
    .bind(task.project_id)
    .bind(task.id)
    .fetch_all(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let mut child_statuses = Vec::with_capacity(status_rows.len());
    for raw in &status_rows {
        let status =
            parse_task_status(raw).ok_or_else(|| McpError::Http(ApiError::internal_error()))?;
        child_statuses.push(status);
    }
    let goal = if child_statuses.is_empty() {
        None
    } else {
        let child_count = u32::try_from(child_statuses.len()).unwrap_or(u32::MAX);
        let closed = child_statuses
            .iter()
            .filter(|status| ParentGoalStatusRule::is_closed(**status))
            .count();
        let closed = u32::try_from(closed).unwrap_or(u32::MAX);
        let derived = ParentGoalStatusRule::derive(&child_statuses).unwrap_or(task.status);
        Some(GoalSummaryView {
            task_id: TaskId::from_uuid(task.id),
            project_id: ProjectId::from_uuid(task.project_id),
            status: WireTaskStatus::from(task.status),
            derived_status: WireTaskStatus::from(derived),
            child_count,
            open_child_count: child_count.saturating_sub(closed),
            closed_child_count: closed,
        })
    };
    let parent = if let Some(parent_id) = task.parent_id {
        let parent_sql =
            format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = $1 AND project_id = $2");
        let row = sqlx::query(sqlx::AssertSqlSafe(parent_sql))
            .bind(parent_id)
            .bind(task.project_id)
            .fetch_optional(state.pool())
            .await
            .map_err(|error| database_error(&error))?;
        row.map(|row| {
            let record = map_task_row(&row).map_err(map_queue_error)?;
            task_view(&record)
        })
        .transpose()?
    } else {
        None
    };
    let children_has_more =
        u64::try_from(status_rows.len()).unwrap_or(u64::MAX) > children.len() as u64;
    let detail = TaskDetailView {
        task: task_view(&task)?,
        parent,
        goal,
        children,
        children_has_more,
    };
    Ok(ToolOutcome::applied(to_json(&detail)?))
}

// ---------------------------------------------------------------------------
// Run tools
// ---------------------------------------------------------------------------

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn usage_view(
    tokens_in: Option<i64>,
    tokens_out: Option<i64>,
    cost_usd: Option<f64>,
) -> Option<TokenUsage> {
    if tokens_in.is_none() && tokens_out.is_none() && cost_usd.is_none() {
        return None;
    }
    let input_tokens = u64::try_from(tokens_in.unwrap_or(0).max(0)).unwrap_or(0);
    let output_tokens = u64::try_from(tokens_out.unwrap_or(0).max(0)).unwrap_or(0);
    let cost_micros = cost_usd
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map_or(0, |value| (value * 1_000_000.0).round() as u64);
    Some(TokenUsage {
        input_tokens,
        output_tokens,
        cost_micros,
    })
}

fn run_view(run: &crate::queue::RunRecord, project_id: Uuid) -> Result<RunView, McpError> {
    Ok(RunView {
        id: RunId::from_uuid(run.id),
        task_id: TaskId::from_uuid(run.task_id),
        project_id: ProjectId::from_uuid(project_id),
        attempt_number: run.attempt_number,
        worker_id: run.worker_id.map(WorkerId::from_uuid),
        status: WireRunStatus::from(run.status),
        failure_class: run.failure_class.map(WireFailureClass::from),
        failure_reason: run.failure_reason.map(WireFailureReason::from),
        branch_name: run.branch_name.clone(),
        base_branch: run.base_branch.clone(),
        base_commit: run.base_commit.clone(),
        head_commit: run.head_commit.clone(),
        merge_commit: run.merge_commit.clone(),
        verify_command: run.verify_command.clone(),
        verify_exit_code: run.verify_exit_code,
        verify_output: run.verify_output.clone(),
        usage: usage_view(run.tokens_in, run.tokens_out, run.cost_usd),
        started_at: run.started_at.map(timestamp_from_datetime).transpose()?,
        finished_at: run.finished_at.map(timestamp_from_datetime).transpose()?,
        created_at: timestamp_from_datetime(run.created_at)?,
        updated_at: timestamp_from_datetime(run.updated_at)?,
        revision: run.revision,
    })
}

#[allow(clippy::too_many_lines)]
async fn run_list(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: RunListInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = if let Some(project_id) = input.project_id {
        project_id.as_uuid()
    } else if let Some(task_id) = input.task_id {
        let task_project: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
                .bind(task_id.as_uuid())
                .fetch_optional(state.pool())
                .await
                .map_err(|error| database_error(&error))?;
        task_project.ok_or_else(|| McpError::Http(ApiError::not_found()))?
    } else {
        return Err(McpError::validation(vec![ValidationIssue::body(
            "/project_id",
            "required",
            "Provide project_id or task_id.",
        )]));
    };
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_RUN_LIST,
        project_id,
        Capability::RunRead,
        &["run:read"],
    )
    .await?;
    if let Some(task_id) = input.task_id {
        let task_project: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
                .bind(task_id.as_uuid())
                .fetch_optional(state.pool())
                .await
                .map_err(|error| database_error(&error))?;
        if task_project != Some(project_id) {
            return Err(McpError::Http(ApiError::not_found()));
        }
    }
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    let statuses: BTreeSet<&str> = input.status.iter().map(|status| status.as_str()).collect();
    let statuses = statuses.into_iter().collect::<Vec<_>>().join(",");
    let scope = if let Some(task_id) = input.task_id {
        format!("task_runs:v1:task={}:status={statuses}", task_id.as_uuid())
    } else {
        format!("runs:v1:project={project_id}:task=:status={statuses}")
    };
    let cursor = input
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope).map_err(|_| McpError::invalid_cursor()))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new(format!(
        "SELECT {RUN_COLUMNS} FROM runs WHERE task_id IN \
         (SELECT id FROM tasks WHERE project_id = "
    ));
    builder.push_bind(project_id).push(")");
    if let Some(task_id) = input.task_id {
        builder.push(" AND task_id = ").push_bind(task_id.as_uuid());
    }
    if !input.status.is_empty() {
        let values: Vec<String> = input
            .status
            .iter()
            .map(|status| status.as_str().to_owned())
            .collect();
        builder
            .push(" AND status = ANY(")
            .push_bind(values)
            .push(")");
    }
    if let Some(cursor) = cursor {
        builder
            .push(" AND (created_at, id) < (")
            .push_bind(datetime_from_micros(cursor.key)?)
            .push(", ")
            .push_bind(cursor.id)
            .push(")");
    }
    builder
        .push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let page_size =
        usize::try_from(limit).map_err(|_| McpError::Http(ApiError::internal_error()))?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    let mut last_cursor = None;
    for row in rows.iter().take(page_size) {
        let run = map_run_row(row).map_err(map_queue_error)?;
        last_cursor = Some(CursorPosition {
            key: datetime_micros(run.created_at)?,
            id: run.id,
        });
        items.push(run_view(&run, project_id)?);
    }
    let next_cursor = if has_more {
        last_cursor
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    Ok(ToolOutcome::applied(to_json(&RunPage::new(
        items,
        next_cursor,
    ))?))
}

fn extract_latest_result_fields(
    result: &Value,
) -> (Vec<String>, Option<String>, bool, Option<u64>) {
    let inner = result.get("result").unwrap_or(result);
    let changed_files = inner
        .get("changed_files")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .take(200)
                .map(|item| item.chars().take(512).collect::<String>())
                .collect()
        });
    let diff_stat = inner
        .get("diff_stat")
        .or_else(|| inner.get("diff_summary"))
        .and_then(Value::as_str)
        .map(|text| redact_bound(text, MAX_EVIDENCE_TEXT_CHARS));
    let timed_out = inner
        .get("timed_out")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let duration_ms = inner.get("duration_ms").and_then(Value::as_u64);
    (changed_files, diff_stat, timed_out, duration_ms)
}

fn review_source_view(source: crate::queue::ReviewDecisionSource) -> WireReviewDecisionSource {
    match source {
        crate::queue::ReviewDecisionSource::ReviewerAgent => {
            WireReviewDecisionSource::ReviewerAgent
        }
        crate::queue::ReviewDecisionSource::Human => WireReviewDecisionSource::Human,
        crate::queue::ReviewDecisionSource::System => WireReviewDecisionSource::System,
    }
}

fn review_verdict_view(verdict: crate::queue::ReviewDecisionVerdict) -> WireReviewDecisionVerdict {
    match verdict {
        crate::queue::ReviewDecisionVerdict::Approve => WireReviewDecisionVerdict::Approve,
        crate::queue::ReviewDecisionVerdict::Reject => WireReviewDecisionVerdict::Reject,
        crate::queue::ReviewDecisionVerdict::RequestChanges => {
            WireReviewDecisionVerdict::RequestChanges
        }
    }
}

fn review_decision_view(
    record: &crate::queue::ReviewDecisionRecord,
) -> Result<ReviewDecisionView, McpError> {
    let findings = serde_json::from_value::<Vec<atrium_contracts::domain::ReviewFinding>>(
        record.findings.clone(),
    )
    .unwrap_or_default();
    let policy_snapshot = match &record.policy_snapshot {
        Value::Object(map) => map.clone(),
        _ => Metadata::new(),
    };
    Ok(ReviewDecisionView {
        id: ReviewDecisionId::from_uuid(record.id),
        run_id: RunId::from_uuid(record.run_id),
        task_id: TaskId::from_uuid(record.task_id),
        source: review_source_view(record.source),
        actor_account_id: record.actor_account_id.map(AccountId::from_uuid),
        verdict: review_verdict_view(record.verdict),
        feedback: record
            .feedback
            .as_deref()
            .map(|text| redact_bound(text, MAX_EVIDENCE_TEXT_CHARS)),
        feedback_signature: record.feedback_signature.clone(),
        findings,
        policy_snapshot,
        created_at: timestamp_from_datetime(record.created_at)?,
    })
}

#[allow(clippy::too_many_lines)]
async fn run_evidence_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: RunEvidenceGetInput,
) -> Result<ToolOutcome, McpError> {
    let run_id = input.run_id.as_uuid();
    let run_sql = format!("SELECT {RUN_COLUMNS} FROM runs WHERE id = $1");
    let run_row = sqlx::query(sqlx::AssertSqlSafe(run_sql))
        .bind(run_id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    let run = map_run_row(&run_row).map_err(map_queue_error)?;
    let task_sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = $1");
    let task_row = sqlx::query(sqlx::AssertSqlSafe(task_sql))
        .bind(run.task_id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    let task = map_task_row(&task_row).map_err(map_queue_error)?;
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_RUN_EVIDENCE_GET,
        task.project_id,
        Capability::RunRead,
        &["run:read"],
    )
    .await?;

    let latest_result_row: Option<Value> = sqlx::query_scalar(
        "SELECT result FROM worker_commands \
         WHERE run_id = $1 AND result IS NOT NULL \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(run.id)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let (mut changed_files, diff_stat, timed_out, duration_ms) = latest_result_row.as_ref().map_or(
        (Vec::new(), None, false, None),
        extract_latest_result_fields,
    );
    for file in &mut changed_files {
        *file = redact_bound(file, 512);
    }
    let verify = (run.verify_command.is_some()
        || run.verify_exit_code.is_some()
        || run.verify_output.is_some())
    .then(|| VerifyResultView {
        command: run
            .verify_command
            .as_deref()
            .map(|text| redact_bound(text, 1000)),
        exit_code: run.verify_exit_code,
        output: run
            .verify_output
            .as_deref()
            .map(|text| redact_bound(text, MAX_EVIDENCE_TEXT_CHARS)),
        passed: run.verify_exit_code == Some(0),
        timed_out,
        duration_ms,
    });

    let decisions = QueueService::new(state.pool().clone())
        .list_review_decisions_for_run(run.id)
        .await
        .map_err(map_queue_error)?;
    let latest_decision = decisions.last().map(review_decision_view).transpose()?;
    let reviewer_decision = decisions
        .iter()
        .rev()
        .find(|decision| decision.source == crate::queue::ReviewDecisionSource::ReviewerAgent);
    let reviewer_verdict = reviewer_decision.map(|decision| match decision.verdict {
        crate::queue::ReviewDecisionVerdict::Approve => CoreReviewVerdict::Approve,
        crate::queue::ReviewDecisionVerdict::Reject
        | crate::queue::ReviewDecisionVerdict::RequestChanges => CoreReviewVerdict::Reject,
    });
    let reviewer_findings = reviewer_decision
        .and_then(|decision| {
            serde_json::from_value::<Vec<atrium_contracts::domain::ReviewFinding>>(
                decision.findings.clone(),
            )
            .ok()
        })
        .unwrap_or_default();
    let reviewer_feedback = reviewer_decision
        .and_then(|decision| decision.feedback.as_deref())
        .map(|text| redact_bound(text, MAX_EVIDENCE_TEXT_CHARS));
    let feedback_signature = decisions
        .iter()
        .rev()
        .find_map(|decision| decision.feedback_signature.clone());
    let awaiting_human = matches!(run.status, atrium_core::RunStatus::WaitingForApproval)
        && decisions
            .iter()
            .all(|decision| decision.source != crate::queue::ReviewDecisionSource::Human);
    let review = if latest_decision.is_some() || reviewer_verdict.is_some() || awaiting_human {
        Some(ReviewSummaryView {
            awaiting_human,
            latest_decision,
            reviewer_verdict: reviewer_verdict.map(Into::into),
            reviewer_findings,
            reviewer_feedback,
            feedback_signature,
        })
    } else {
        None
    };

    let failure = match (run.failure_class, run.failure_reason) {
        (Some(class), Some(reason)) => Some(FailureSummaryView {
            class: WireFailureClass::from(class),
            reason: WireFailureReason::from(reason),
            message: None,
        }),
        _ => None,
    };
    let artifacts = list_artifacts_for_run(state.pool(), run.id).await?;
    let evidence = RunEvidenceView {
        run_id: RunId::from_uuid(run.id),
        task_id: TaskId::from_uuid(task.id),
        project_id: ProjectId::from_uuid(task.project_id),
        branch_name: run.branch_name.clone(),
        base_branch: run.base_branch.clone(),
        base_commit: run.base_commit.clone(),
        head_commit: run.head_commit.clone(),
        merge_commit: run.merge_commit.clone(),
        changed_files,
        diff_stat,
        verify,
        review,
        usage: usage_view(run.tokens_in, run.tokens_out, run.cost_usd),
        failure,
        artifacts,
    };
    Ok(ToolOutcome::applied(to_json(&evidence)?))
}

// ---------------------------------------------------------------------------
// Knowledge tools
// ---------------------------------------------------------------------------

fn request_meta(context: &RequestContext) -> KnowledgeRequestMeta {
    KnowledgeRequestMeta {
        request_id: Some(context.request_id),
        ip_address: context.ip_address.clone(),
        user_agent: context.user_agent.clone(),
    }
}

fn knowledge_list_scope(project_id: Uuid, input: &KnowledgeListInput) -> String {
    let scope = match input.scope {
        Some(atrium_contracts::knowledge::KnowledgeScope::Project) => "project",
        Some(atrium_contracts::knowledge::KnowledgeScope::Role) => "role",
        None => "",
    };
    format!(
        "knowledge:v1:project={project_id}:status=:scope={scope}:role={}:stable={}",
        input.role_key.as_deref().unwrap_or(""),
        input.stable_key.as_deref().unwrap_or("")
    )
}

async fn knowledge_list(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: KnowledgeListInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_KNOWLEDGE_LIST,
        project_id,
        Capability::KnowledgeRead,
        &["knowledge:read"],
    )
    .await?;
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    let scope_token = knowledge_list_scope(project_id, &input);
    let cursor = input
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope_token).map_err(|_| McpError::invalid_cursor()))
        .transpose()?
        .map(|position| {
            Ok::<KnowledgeKeysetPosition, McpError>(KnowledgeKeysetPosition {
                created_at: datetime_from_micros(position.key)?,
                id: position.id,
            })
        })
        .transpose()?;
    let service = KnowledgeService::new(state.pool().clone());
    let page = service
        .list(&ListKnowledgeFilter {
            project_id,
            account_id: actor.account_id,
            manager_view: false,
            statuses: vec![DocumentStatus::Active],
            scope: input.scope.map(Into::into),
            role_key: input.role_key.clone(),
            stable_key: input.stable_key.clone(),
            limit,
            cursor,
        })
        .await
        .map_err(map_knowledge_error)?;
    let mut items = Vec::with_capacity(page.items.len());
    for record in &page.items {
        items.push(record.to_view().map_err(map_knowledge_error)?);
    }
    let next_cursor = page
        .next_cursor
        .map(|position| {
            encode_cursor(
                &scope_token,
                CursorPosition {
                    key: datetime_micros(position.created_at)?,
                    id: position.id,
                },
            )
        })
        .transpose()?;
    let page = KnowledgePage::new(items, next_cursor);
    Ok(ToolOutcome::applied(to_json(&page)?))
}

async fn knowledge_propose(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    headers: &HeaderMap,
    input: KnowledgeProposeInput,
) -> Result<ToolOutcome, McpError> {
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_KNOWLEDGE_PROPOSE,
        project_id,
        Capability::KnowledgePropose,
        &["knowledge:propose"],
    )
    .await?;
    validate_input(&input)?;
    let request = input.to_request();
    if let Err(issues) = request.validate_core() {
        return Err(McpError::validation(issues));
    }
    let key = resolve_idempotency_key(input.idempotency_key.as_deref(), headers)?;
    let route = format!("mcp:atrium_knowledge_propose:{project_id}");
    let actor_key = format!("mcp:user:{}", actor.account_id);
    let now = state.auth().now();
    let idempotency = if let Some(key) = key.as_deref() {
        let canonical = serde_json::to_vec(&request)
            .map_err(|error| encode_error(error, "knowledge request encoding failed"))?;
        let hash = request_fingerprint(&[route.as_bytes(), canonical.as_slice()]);
        Some(IdempotencyContext {
            actor_key: actor_key.clone(),
            route: route.clone(),
            key: key.to_owned(),
            request_hash: hash,
        })
    } else {
        None
    };
    let service = KnowledgeService::new(state.pool().clone());
    let outcome = service
        .propose(
            &ProposalContext {
                project_id,
                account_id: actor.account_id,
                token_id: actor
                    .principal
                    .token_id
                    .map(atrium_contracts::PatId::as_uuid),
                now,
                idempotency,
                request_meta: request_meta(context),
            },
            &request.to_core_draft(),
        )
        .await
        .map_err(map_knowledge_error)?;
    match outcome {
        WriteOutcome::Applied(view) => Ok(ToolOutcome::applied(to_json(&view)?)),
        WriteOutcome::Replayed { body, .. } => {
            let view: KnowledgeDocumentView = serde_json::from_value(body)
                .map_err(|error| encode_error(error, "knowledge replay decoding failed"))?;
            Ok(ToolOutcome::replayed(to_json(&view)?))
        }
    }
}

// ---------------------------------------------------------------------------
// Write tools: task create / capture propose
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_lines)]
async fn task_create(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    headers: &HeaderMap,
    input: TaskCreateInput,
) -> Result<ToolOutcome, McpError> {
    let project_id = input.project_id.as_uuid();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    if let Err(error) = lock_and_authorize_project_mcp(
        &mut tx,
        actor,
        project_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await
    {
        let _ = tx.rollback().await;
        if let McpError::Http(ref api_error) = error {
            audit_denial(
                state,
                actor.principal,
                context,
                Some(TOOL_TASK_CREATE),
                Some(project_id),
                denial_reason(api_error.code()),
            )
            .await;
        }
        return Err(error);
    }
    validate_input(&input)?;
    if let Some(parent_id) = input.parent_id {
        let parent = load_task_in_tx(&mut tx, parent_id.as_uuid())
            .await
            .map_err(map_queue_error)?;
        if parent.is_none_or(|parent| parent.project_id != project_id) {
            return Err(McpError::validation(vec![ValidationIssue::body(
                "/parent_id",
                "invalid_reference",
                "Parent task must exist in the same project.",
            )]));
        }
    }
    let key = resolve_idempotency_key(input.idempotency_key.as_deref(), headers)?;
    let now = state.auth().now();
    let route = format!("mcp:atrium_task_create:{project_id}");
    let actor_key = format!("mcp:user:{}", actor.account_id);
    let mut canonical_input = input.clone();
    canonical_input.idempotency_key = None;
    let canonical = serde_json::to_vec(&canonical_input)
        .map_err(|error| encode_error(error, "task request encoding failed"))?;
    let hash = key
        .as_deref()
        .map(|_| idempotency::request_hash(&route, &canonical));
    if let (Some(key), Some(hash)) = (key.as_deref(), hash.as_deref()) {
        match idempotency::claim_or_replay(&mut tx, &actor_key, &route, key, hash, now)
            .await
            .map_err(map_idempotency_error)?
        {
            ClaimOutcome::Replay(body) => {
                let task_id = body
                    .get("resource_id")
                    .and_then(Value::as_str)
                    .and_then(|raw| Uuid::parse_str(raw).ok())
                    .ok_or_else(|| McpError::Http(ApiError::internal_error()))?;
                let task = load_task_in_tx(&mut tx, task_id)
                    .await
                    .map_err(map_queue_error)?
                    .ok_or_else(|| McpError::Http(ApiError::internal_error()))?;
                tx.commit().await.map_err(|error| database_error(&error))?;
                return Ok(ToolOutcome::replayed(to_json(&task_view(&task)?)?));
            }
            ClaimOutcome::Proceed => {}
        }
    }
    let task = create_task_in_tx(
        &mut tx,
        &CreateTaskInput {
            project_id,
            parent_id: input.parent_id.map(TaskId::as_uuid),
            title: input.title.clone(),
            description: input.description.clone(),
            kind: input
                .kind
                .map_or(atrium_core::TaskKind::Implementation, Into::into),
            priority: input.priority.unwrap_or(0),
            role_key: input.role_key.clone(),
            acceptance_criteria: input.acceptance_criteria.clone(),
            retry_guidance: input.retry_guidance.clone(),
            actor: QueueActor::User(actor.account_id),
            now,
        },
    )
    .await
    .map_err(map_queue_error)?;
    let audit = AuditRecord::custom(audit_actor(actor.principal), "mcp.task_create")
        .with_project_id(project_id)
        .with_target_ref("task", task.id)
        .with_metadata(json!({
            "task_id": task.id,
            "tool": TOOL_TASK_CREATE,
            "status": task.status.as_str(),
            "idempotency_key_present": key.is_some(),
        }));
    record_audit_in_tx(&mut tx, context, audit).await?;
    if let (Some(key), Some(hash)) = (key.as_deref(), hash.as_deref()) {
        idempotency::finish(
            &mut tx,
            &actor_key,
            &route,
            key,
            hash,
            &json!({ "resource_id": task.id.to_string() }),
        )
        .await
        .map_err(map_idempotency_error)?;
    }
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(ToolOutcome::applied(to_json(&task_view(&task)?)?))
}

fn capture_kind_str(kind: atrium_contracts::capture::CaptureKind) -> &'static str {
    use atrium_contracts::capture::CaptureKind;
    match kind {
        CaptureKind::Screenshot => "screenshot",
        CaptureKind::Video => "video",
        CaptureKind::Trace => "trace",
    }
}

fn capture_source_str(source: atrium_contracts::capture::CaptureSource) -> &'static str {
    use atrium_contracts::capture::CaptureSource;
    match source {
        CaptureSource::Extension => "extension",
        CaptureSource::Desktop => "desktop",
        CaptureSource::AgentProof => "agent_proof",
    }
}

async fn load_capture_proposal(
    tx: &mut Transaction<'_, Postgres>,
    proposal_id: Uuid,
) -> Result<CaptureProposalView, McpError> {
    let row = sqlx::query(
        "SELECT id, project_id, task_id, run_id, capture, created_by, created_at \
         FROM mcp_capture_proposals WHERE id = $1",
    )
    .bind(proposal_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(|| McpError::Http(ApiError::internal_error()))?;
    let capture_json: Json<Value> = row
        .try_get("capture")
        .map_err(|error| row_error(&error, "capture proposal JSON decode failed"))?;
    let capture: atrium_contracts::capture::VisualCapture = serde_json::from_value(capture_json.0)
        .map_err(|error| encode_error(error, "stored capture proposal is malformed"))?;
    let project_id: Uuid = row
        .try_get("project_id")
        .map_err(|error| row_error(&error, "capture proposal project decode failed"))?;
    let task_id: Option<Uuid> = row
        .try_get("task_id")
        .map_err(|error| row_error(&error, "capture proposal task decode failed"))?;
    let run_id: Option<Uuid> = row
        .try_get("run_id")
        .map_err(|error| row_error(&error, "capture proposal run decode failed"))?;
    let created_by: Uuid = row
        .try_get("created_by")
        .map_err(|error| row_error(&error, "capture proposal creator decode failed"))?;
    let created_at: OffsetDateTime = row
        .try_get("created_at")
        .map_err(|error| row_error(&error, "capture proposal timestamp decode failed"))?;
    Ok(CaptureProposalView {
        proposal_id: CaptureId::from_uuid(proposal_id),
        project_id: ProjectId::from_uuid(project_id),
        task_id: task_id.map(TaskId::from_uuid),
        run_id: run_id.map(RunId::from_uuid),
        status: CaptureProposalStatus::Proposed,
        capture,
        created_by: AccountId::from_uuid(created_by),
        created_at: timestamp_from_datetime(created_at)?,
    })
}

#[allow(clippy::too_many_lines)]
async fn capture_propose(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    headers: &HeaderMap,
    input: CaptureProposeInput,
) -> Result<ToolOutcome, McpError> {
    let project_id = input.project_id.as_uuid();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    if let Err(error) = lock_and_authorize_project_mcp(
        &mut tx,
        actor,
        project_id,
        Capability::CaptureWrite,
        &["capture:write"],
    )
    .await
    {
        let _ = tx.rollback().await;
        if let McpError::Http(ref api_error) = error {
            audit_denial(
                state,
                actor.principal,
                context,
                Some(TOOL_CAPTURE_PROPOSE),
                Some(project_id),
                denial_reason(api_error.code()),
            )
            .await;
        }
        return Err(error);
    }
    validate_input(&input)?;
    let mut effective_task_id = input.task_id;
    if let Some(task_id) = input.task_id {
        let task_project: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
                .bind(task_id.as_uuid())
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?;
        if task_project != Some(project_id) {
            return Err(McpError::Http(ApiError::not_found()));
        }
    }
    if let Some(run_id) = input.run_id {
        let row = sqlx::query(
            "SELECT t.project_id, t.id FROM runs r JOIN tasks t ON t.id = r.task_id WHERE r.id = $1",
        )
        .bind(run_id.as_uuid())
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let Some(row) = row else {
            return Err(McpError::Http(ApiError::not_found()));
        };
        let run_project: Uuid = row
            .try_get("project_id")
            .map_err(|error| row_error(&error, "run project decode failed"))?;
        let run_task: Uuid = row
            .try_get("id")
            .map_err(|error| row_error(&error, "run task decode failed"))?;
        if run_project != project_id {
            return Err(McpError::Http(ApiError::not_found()));
        }
        if let Some(task_id) = input.task_id
            && task_id.as_uuid() != run_task
        {
            return Err(McpError::validation(vec![ValidationIssue::body(
                "/run_id",
                "invalid_value",
                "Run must belong to the linked task.",
            )]));
        }
        if effective_task_id.is_none() {
            effective_task_id = Some(TaskId::from_uuid(run_task));
        }
    }
    let key = resolve_idempotency_key(input.idempotency_key.as_deref(), headers)?;
    let now = state.auth().now();
    let route = format!("mcp:atrium_capture_propose:{project_id}");
    let actor_key = format!("mcp:user:{}", actor.account_id);
    let mut canonical_input = input.clone();
    canonical_input.idempotency_key = None;
    let canonical = serde_json::to_vec(&canonical_input)
        .map_err(|error| encode_error(error, "capture request encoding failed"))?;
    let hash = key
        .as_deref()
        .map(|_| idempotency::request_hash(&route, &canonical));
    if let (Some(key), Some(hash)) = (key.as_deref(), hash.as_deref()) {
        match idempotency::claim_or_replay(&mut tx, &actor_key, &route, key, hash, now)
            .await
            .map_err(map_idempotency_error)?
        {
            ClaimOutcome::Replay(body) => {
                let proposal_id = body
                    .get("proposal_id")
                    .and_then(Value::as_str)
                    .and_then(|raw| Uuid::parse_str(raw).ok())
                    .ok_or_else(|| McpError::Http(ApiError::internal_error()))?;
                let view = load_capture_proposal(&mut tx, proposal_id).await?;
                tx.commit().await.map_err(|error| database_error(&error))?;
                return Ok(ToolOutcome::replayed(to_json(&view)?));
            }
            ClaimOutcome::Proceed => {}
        }
    }
    let capture_id = input
        .requested_capture_id()
        .unwrap_or_else(|| CaptureId::from_uuid(Uuid::now_v7()));
    let timestamp = timestamp_from_datetime(now)?;
    let created_by = atrium_contracts::common::ActorRef::user(actor.account_id.to_string());
    let visual = input.to_visual_capture(
        capture_id,
        effective_task_id,
        input.run_id,
        created_by,
        timestamp,
    );
    let capture_json = serde_json::to_value(&visual)
        .map_err(|error| encode_error(error, "capture JSON encoding failed"))?;
    let proposal_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO mcp_capture_proposals ( \
            id, capture_id, project_id, task_id, run_id, schema_version, kind, source, status, \
            summary, capture, idempotency_key, request_hash, created_by, created_at \
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'proposed', $9, $10, $11, $12, $13, $14)",
    )
    .bind(proposal_id)
    .bind(capture_id.as_uuid())
    .bind(project_id)
    .bind(effective_task_id.map(TaskId::as_uuid))
    .bind(input.run_id.map(RunId::as_uuid))
    .bind(i32::try_from(input.schema_version).unwrap_or(1))
    .bind(capture_kind_str(input.kind))
    .bind(capture_source_str(input.source))
    .bind(input.summary.as_deref())
    .bind(Json(capture_json))
    .bind(key.as_deref())
    .bind(hash.as_deref())
    .bind(actor.account_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut event_payload = serde_json::to_value(CaptureEventPayload {
        capture_id,
        kind: input.kind,
        source: input.source,
        round_id: None,
        task_id: effective_task_id,
        run_id: input.run_id,
    })
    .map_err(|error| encode_error(error, "capture event encoding failed"))?;
    if let Some(object) = event_payload.as_object_mut() {
        object.insert(
            "proposal_id".to_owned(),
            Value::String(proposal_id.to_string()),
        );
        object.insert("status".to_owned(), Value::String("proposed".to_owned()));
    }
    let event = NewEvent::new(
        "capture.created",
        Some(project_id),
        QueueActor::User(actor.account_id),
        event_payload,
        now,
    )
    .with_links(
        effective_task_id.map(TaskId::as_uuid),
        input.run_id.map(RunId::as_uuid),
        None,
    )
    .with_resource("capture_proposal", proposal_id.to_string(), Some(1));
    append_event_in_tx(&mut tx, &event)
        .await
        .map_err(map_queue_error)?;
    let audit = AuditRecord::custom(audit_actor(actor.principal), "capture.proposed")
        .with_project_id(project_id)
        .with_target_ref("capture_proposal", proposal_id)
        .with_metadata(json!({
            "proposal_id": proposal_id,
            "capture_id": capture_id,
            "kind": capture_kind_str(input.kind),
            "source": capture_source_str(input.source),
            "task_id": effective_task_id,
            "run_id": input.run_id,
            "tool": TOOL_CAPTURE_PROPOSE,
            "idempotency_key_present": key.is_some(),
        }));
    record_audit_in_tx(&mut tx, context, audit).await?;
    if let (Some(key), Some(hash)) = (key.as_deref(), hash.as_deref()) {
        idempotency::finish(
            &mut tx,
            &actor_key,
            &route,
            key,
            hash,
            &json!({ "proposal_id": proposal_id.to_string() }),
        )
        .await
        .map_err(map_idempotency_error)?;
    }
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view = CaptureProposalView {
        proposal_id: CaptureId::from_uuid(proposal_id),
        project_id: ProjectId::from_uuid(project_id),
        task_id: effective_task_id,
        run_id: input.run_id,
        status: CaptureProposalStatus::Proposed,
        capture: visual,
        created_by: AccountId::from_uuid(actor.account_id),
        created_at: timestamp,
    };
    Ok(ToolOutcome::applied(to_json(&view)?))
}
