//! MCP tool handlers: read queries and proposal-only writes over PostgreSQL.
//!
//! Every handler delegates role/visibility/archive checks to `AccessPolicy` through the shared
//! `api::access` helpers, PAT scope/read-only checks to the transport, task creation to
//! `create_task_in_tx`, knowledge proposals to `KnowledgeService::propose` and capture proposals
//! to the P3-owned `mcp_capture_proposals` inbox. Outputs are sanitized (secret-redacted and
//! size-bounded) before MCP wrapping.

use std::collections::BTreeSet;
use std::fmt::Display;

use atrium_contracts::audit_tasks::{
    AuditReportPage, AuditReportView, AuditRequestPage, DismissFindingRequest,
    RestoreFindingRequest,
};
use atrium_contracts::common::{Metadata, TokenUsage};
use atrium_contracts::domain::{
    FailureClass as WireFailureClass, FailureReason as WireFailureReason, MergePolicy,
    RunStatus as WireRunStatus, TaskKind as WireTaskKind, TaskStatus as WireTaskStatus,
};
use atrium_contracts::events::CaptureEventPayload;
use atrium_contracts::ids::{
    AccountId, AgentInstanceId, CaptureId, ProjectId, ReviewDecisionId, RunId, TaskId,
    TemporaryAgentId, WorkerId,
};
use atrium_contracts::knowledge::{KnowledgeDocumentView, KnowledgePage};
use atrium_contracts::mcp::{
    AgentGetInput, AgentListInput, AuditFindingDismissInput, AuditFindingRestoreInput,
    AuditReportGetInput, AuditReportListInput, AuditRequestCreateInput, AuditRequestListInput,
    BoardGetInput, BriefGetInput, BriefListInput, BriefUpdateDraftInput, CaptureProposalStatus,
    CaptureProposalView, CaptureProposeInput, KnowledgeGetInput, KnowledgeListInput,
    KnowledgeProposeInput, KnowledgeSearchInput, LoopGetInput, MetricsGetInput, ProjectGetInput,
    ProjectListInput, QueueGetInput, RunEventsListInput, RunEvidenceGetInput, RunGetInput,
    RunListInput, TOOL_AGENT_GET, TOOL_AGENT_LIST, TOOL_AUDIT_FINDING_DISMISS,
    TOOL_AUDIT_FINDING_RESTORE, TOOL_AUDIT_REPORT_GET, TOOL_AUDIT_REPORT_LIST,
    TOOL_AUDIT_REQUEST_CREATE, TOOL_AUDIT_REQUEST_LIST, TOOL_BOARD_GET, TOOL_BRIEF_GET,
    TOOL_BRIEF_LIST, TOOL_BRIEF_UPDATE_DRAFT, TOOL_CAPTURE_PROPOSE, TOOL_KNOWLEDGE_GET,
    TOOL_KNOWLEDGE_LIST, TOOL_KNOWLEDGE_PROPOSE, TOOL_KNOWLEDGE_SEARCH, TOOL_LOOP_GET,
    TOOL_METRICS_GET, TOOL_PROJECT_GET, TOOL_PROJECT_LIST, TOOL_QUEUE_GET, TOOL_RUN_EVENTS_LIST,
    TOOL_RUN_EVIDENCE_GET, TOOL_RUN_GET, TOOL_RUN_LIST, TOOL_TASK_CREATE, TOOL_TASK_GET,
    TOOL_TASK_LIST, TOOL_TASK_STATUS_GET, TOOL_TASK_TRANSITIONS_LIST, TaskCreateInput,
    TaskDetailView, TaskGetInput, TaskListInput, TaskStatusGetInput, TaskTransitionsListInput,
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
use crate::audit_tasks::{
    AuditRequestCreateContext, AuditRequestMeta, AuditRequestWriteOutcome, AuditTaskError,
    AuditTaskService, FindingActionContext, FindingStatusWriteOutcome, ListAuditRequestsFilter,
    ListReportsFilter, RemediationIdempotency, create_audit_request, list_audit_requests,
};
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
use crate::queue::dependencies::hydrate_task_dependencies;
use crate::queue::rows::{RUN_COLUMNS, TASK_COLUMNS, map_run_row, map_task_row};
use crate::queue::{
    CreateTaskInput, NewEvent, QueueActor, QueueError, QueueService, TaskRecord,
    append_event_in_tx, create_task_with_dependencies_in_tx, load_task_in_tx, parse_task_status,
};

const DEFAULT_LIMIT: u32 = 50;
const MAX_OUTPUT_STRING_CHARS: usize = 8000;
const MAX_OUTPUT_ARRAY_ITEMS: usize = 200;
const MAX_EVIDENCE_TEXT_CHARS: usize = 4000;

#[allow(clippy::too_many_lines)]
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
    // New tools must opt in after all their projections and mutations support
    // scoped credentials. Names have already been canonicalized by the transport.
    if !principal.team_ids.is_empty()
        && !matches!(
            tool,
            TOOL_PROJECT_LIST
                | TOOL_PROJECT_GET
                | TOOL_TASK_LIST
                | TOOL_TASK_GET
                | TOOL_TASK_CREATE
                | TOOL_TASK_STATUS_GET
                | TOOL_TASK_TRANSITIONS_LIST
                | TOOL_BOARD_GET
                | TOOL_QUEUE_GET
                | TOOL_AGENT_GET
                | TOOL_AGENT_LIST
                | TOOL_RUN_LIST
                | TOOL_RUN_GET
                | TOOL_RUN_EVENTS_LIST
                | TOOL_RUN_EVIDENCE_GET
                | TOOL_KNOWLEDGE_GET
                | TOOL_KNOWLEDGE_LIST
                | TOOL_KNOWLEDGE_SEARCH
                | TOOL_KNOWLEDGE_PROPOSE
        )
    {
        return Err(McpError::Http(ApiError::not_found()));
    }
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
        TOOL_BOARD_GET => {
            let input: BoardGetInput = parse_args(args)?;
            board_get(state, &actor, context, input).await?
        }
        TOOL_QUEUE_GET => {
            let input: QueueGetInput = parse_args(args)?;
            queue_get(state, &actor, context, input).await?
        }
        TOOL_RUN_GET => {
            let input: RunGetInput = parse_args(args)?;
            run_get(state, &actor, context, input).await?
        }
        TOOL_RUN_EVENTS_LIST => {
            let input: RunEventsListInput = parse_args(args)?;
            run_events_list(state, &actor, context, input).await?
        }
        TOOL_AGENT_GET => {
            let input: AgentGetInput = parse_args(args)?;
            agent_get(state, &actor, context, input).await?
        }
        TOOL_AGENT_LIST => {
            let input: AgentListInput = parse_args(args)?;
            agent_list(state, &actor, context, input).await?
        }
        TOOL_LOOP_GET => {
            let input: LoopGetInput = parse_args(args)?;
            loop_get(state, &actor, context, input).await?
        }
        TOOL_METRICS_GET => {
            let input: MetricsGetInput = parse_args(args)?;
            metrics_get(state, &actor, context, input).await?
        }
        TOOL_KNOWLEDGE_GET => {
            let input: KnowledgeGetInput = parse_args(args)?;
            knowledge_get(state, &actor, context, input).await?
        }
        TOOL_KNOWLEDGE_SEARCH => {
            let input: KnowledgeSearchInput = parse_args(args)?;
            knowledge_search(state, &actor, context, input).await?
        }
        TOOL_TASK_TRANSITIONS_LIST => {
            let input: TaskTransitionsListInput = parse_args(args)?;
            task_transitions_list(state, &actor, context, input).await?
        }
        TOOL_TASK_STATUS_GET => {
            let input: TaskStatusGetInput = parse_args(args)?;
            task_status_get(state, &actor, context, input).await?
        }
        TOOL_AUDIT_REPORT_LIST => {
            let input: AuditReportListInput = parse_args(args)?;
            audit_report_list(state, &actor, context, input).await?
        }
        TOOL_AUDIT_REPORT_GET => {
            let input: AuditReportGetInput = parse_args(args)?;
            audit_report_get(state, &actor, context, input).await?
        }
        TOOL_AUDIT_FINDING_DISMISS => {
            let input: AuditFindingDismissInput = parse_args(args)?;
            audit_finding_dismiss(state, &actor, context, headers, input).await?
        }
        TOOL_AUDIT_FINDING_RESTORE => {
            let input: AuditFindingRestoreInput = parse_args(args)?;
            audit_finding_restore(state, &actor, context, headers, input).await?
        }
        TOOL_AUDIT_REQUEST_CREATE => {
            let input: AuditRequestCreateInput = parse_args(args)?;
            audit_request_create(state, &actor, context, headers, input).await?
        }
        TOOL_BRIEF_LIST => {
            let input: BriefListInput = parse_args(args)?;
            brief_list(state, &actor, context, input).await?
        }
        TOOL_BRIEF_GET => {
            let input: BriefGetInput = parse_args(args)?;
            brief_get(state, &actor, context, input).await?
        }
        TOOL_BRIEF_UPDATE_DRAFT => {
            let input: BriefUpdateDraftInput = parse_args(args)?;
            brief_update_draft(state, &actor, context, input).await?
        }
        TOOL_AUDIT_REQUEST_LIST => {
            let input: AuditRequestListInput = parse_args(args)?;
            audit_request_list(state, &actor, context, input).await?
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

fn map_audit_error(error: AuditTaskError) -> McpError {
    match error {
        AuditTaskError::Validation(issues) => McpError::validation(issues),
        AuditTaskError::NotFound => McpError::Http(ApiError::not_found()),
        AuditTaskError::Archived => McpError::Http(ApiError::new(
            ErrorCode::Conflict,
            "Project is archived and read-only.",
        )),
        AuditTaskError::IdempotencyConflict => McpError::idempotency_conflict(),
        AuditTaskError::Conflict(message) => McpError::tool(ContractErrorCode::Conflict, message),
        AuditTaskError::CorruptRow(context) => {
            tracing::error!(context, "stored audit row is malformed");
            McpError::Http(ApiError::internal_error())
        }
        AuditTaskError::Internal(context) => {
            tracing::error!(context, "audit operation failed");
            McpError::Http(ApiError::internal_error())
        }
        AuditTaskError::Database(error) => McpError::Http(database_error(&error)),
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
        KnowledgeServiceError::RuleCapacity => {
            McpError::Http(ApiError::new(ErrorCode::Conflict, error.to_string()))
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

pub(super) const PROJECT_COLUMNS: &str = concat!(
    "p.id, p.name, p.slug, p.description, p.status, p.archived_at, p.default_branch, ",
    "p.repository_url, p.verify_command, p.review_policy, p.settings, p.created_by, ",
    "p.created_at, p.updated_at"
);

pub(super) fn project_view_from_row(row: &PgRow) -> Result<ProjectView, McpError> {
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
            .try_get::<Option<String>, _>("repository_url")
            .map_err(|error| row_error(&error, "project repo decode failed"))?
            .filter(|url| atrium_contracts::validation::is_valid_repository_url(url)),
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
        .push(" AND p.deleted_at IS NULL AND p.id = ANY(")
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
    let sql = format!(
        "SELECT {PROJECT_COLUMNS} FROM projects p WHERE p.id = $1 AND p.deleted_at IS NULL"
    );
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
        .push_bind(project_id)
        .push(" AND deleted_at IS NULL AND kind <> 'design_study'");
    if let Some(teams) = actor.allowed_team_ids() {
        builder.push(" AND team_id=ANY(").push_bind(teams).push(")");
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
    if !input.kind.is_empty() {
        let values: Vec<String> = input
            .kind
            .iter()
            .map(|kind| kind.as_str().to_owned())
            .collect();
        builder.push(" AND kind = ANY(").push_bind(values).push(")");
    }
    if let Some(parent_id) = input.parent_id {
        if !actor.principal.team_ids.is_empty()
            && actor
                .task_project(state.pool(), parent_id.as_uuid())
                .await?
                != project_id
        {
            return Err(McpError::Http(ApiError::not_found()));
        }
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
    let mut page_tasks = rows
        .iter()
        .take(page_size)
        .map(|row| map_task_row(row).map_err(map_queue_error))
        .collect::<Result<Vec<_>, _>>()?;
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    hydrate_task_dependencies(&mut conn, &mut page_tasks)
        .await
        .map_err(map_queue_error)?;
    actor.scope_task_views(&mut conn, &mut page_tasks).await?;
    drop(conn);
    let mut items = Vec::with_capacity(page_tasks.len());
    let mut last_cursor = None;
    for task in page_tasks {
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
    let sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = $1 AND deleted_at IS NULL");
    let task_row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(task_id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    let mut task = map_task_row(&task_row).map_err(map_queue_error)?;
    actor.require_team(task.team_id)?;
    {
        let mut conn = state
            .pool()
            .acquire()
            .await
            .map_err(|error| database_error(&error))?;
        hydrate_task_dependencies(&mut conn, std::slice::from_mut(&mut task))
            .await
            .map_err(map_queue_error)?;
        actor
            .scope_task_views(&mut conn, std::slice::from_mut(&mut task))
            .await?;
    }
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
    let teams = actor.allowed_team_ids();
    let child_sql = format!(
        "SELECT {TASK_COLUMNS} FROM tasks WHERE project_id = $1 AND parent_id = $2 \
         AND deleted_at IS NULL AND kind <> 'design_study' \
         AND ($4::uuid[] IS NULL OR team_id=ANY($4)) ORDER BY created_at ASC, id ASC LIMIT $3"
    );
    let child_rows = sqlx::query(sqlx::AssertSqlSafe(child_sql))
        .bind(task.project_id)
        .bind(task.id)
        .bind(i64::from(limit) + 1)
        .bind(teams.as_deref())
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let page_size =
        usize::try_from(limit).map_err(|_| McpError::Http(ApiError::internal_error()))?;
    let mut child_records = child_rows
        .iter()
        .take(page_size)
        .map(|row| map_task_row(row).map_err(map_queue_error))
        .collect::<Result<Vec<_>, _>>()?;
    {
        let mut conn = state
            .pool()
            .acquire()
            .await
            .map_err(|error| database_error(&error))?;
        hydrate_task_dependencies(&mut conn, &mut child_records)
            .await
            .map_err(map_queue_error)?;
        actor
            .scope_task_views(&mut conn, &mut child_records)
            .await?;
    }
    let mut children = Vec::with_capacity(child_records.len());
    for child in child_records {
        children.push(task_view(&child)?);
    }
    let status_rows: Vec<String> = sqlx::query_scalar(
        "SELECT status FROM tasks WHERE project_id = $1 AND parent_id = $2 \
         AND deleted_at IS NULL AND kind <> 'design_study' \
         AND ($3::uuid[] IS NULL OR team_id=ANY($3)) \
         ORDER BY created_at ASC, id ASC",
    )
    .bind(task.project_id)
    .bind(task.id)
    .bind(teams.as_deref())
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
        let derived = ParentGoalStatusRule::projection(task.status, &child_statuses);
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
        let parent_sql = format!(
            "SELECT {TASK_COLUMNS} FROM tasks \
             WHERE id = $1 AND project_id = $2 AND deleted_at IS NULL \
               AND ($3::uuid[] IS NULL OR team_id=ANY($3))"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(parent_sql))
            .bind(parent_id)
            .bind(task.project_id)
            .bind(teams.as_deref())
            .fetch_optional(state.pool())
            .await
            .map_err(|error| database_error(&error))?;
        match row {
            Some(row) => {
                let mut record = map_task_row(&row).map_err(map_queue_error)?;
                let mut conn = state
                    .pool()
                    .acquire()
                    .await
                    .map_err(|error| database_error(&error))?;
                hydrate_task_dependencies(&mut conn, std::slice::from_mut(&mut record))
                    .await
                    .map_err(map_queue_error)?;
                actor
                    .scope_task_views(&mut conn, std::slice::from_mut(&mut record))
                    .await?;
                Some(task_view(&record)?)
            }
            None => None,
        }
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
        agent_id: run.agent_id.map(AgentInstanceId::from_uuid),
        temporary_agent_id: run.temporary_agent_id.map(TemporaryAgentId::from_uuid),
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
        escalation: crate::runs::run_escalation_view(run),
        agent_model: run.agent_model.clone(),
        agent_model_source: run.agent_model_source.clone(),
        agent_team_id: run.agent_team_id.map(|value| value.to_string()),
        reviewer_model: run.reviewer_model.clone(),
        reviewer_model_source: run.reviewer_model_source.clone(),
        reviewer_agent_id: run.reviewer_agent_id.map(|value| value.to_string()),
        reviewer_team_id: run.reviewer_team_id.map(|value| value.to_string()),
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
    let project_id = if let Some(task_id) = input.task_id {
        let project = actor.task_project(state.pool(), task_id.as_uuid()).await?;
        if input.project_id.is_some_and(|id| id.as_uuid() != project) {
            return Err(McpError::Http(ApiError::not_found()));
        }
        project
    } else if let Some(project_id) = input.project_id {
        project_id.as_uuid()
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

    let mut builder = actor.runs_query(project_id);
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
    actor.scope_run_views(state.pool(), &mut items).await?;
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

#[derive(Default)]
struct LatestResultFields {
    changed_files: Vec<String>,
    diff_stat: Option<String>,
    timed_out: bool,
    duration_ms: Option<u64>,
    agent_model: Option<String>,
    reviewer_model: Option<String>,
}

fn extract_latest_result_fields(result: &Value) -> LatestResultFields {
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
    let agent_model = inner
        .get("agent")
        .and_then(|agent| agent.get("model"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let reviewer_model = inner
        .get("reviewer")
        .and_then(|reviewer| reviewer.get("model"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    LatestResultFields {
        changed_files,
        diff_stat,
        timed_out,
        duration_ms,
        agent_model,
        reviewer_model,
    }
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
    let task_sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = $1 AND deleted_at IS NULL");
    let task_row = sqlx::query(sqlx::AssertSqlSafe(task_sql))
        .bind(run.task_id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    let task = map_task_row(&task_row).map_err(map_queue_error)?;
    actor.require_run_teams(&task, &run)?;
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
         WHERE run_id = $1 AND kind = 'run_task' AND result IS NOT NULL \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(run.id)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let LatestResultFields {
        mut changed_files,
        diff_stat,
        timed_out,
        duration_ms,
        agent_model,
        reviewer_model,
    } = latest_result_row
        .as_ref()
        .map_or_else(LatestResultFields::default, extract_latest_result_fields);
    let failure_message = latest_result_row
        .as_ref()
        .and_then(crate::runs::failure::stored_result_failure_message);
    let provider_auth_required = crate::runs::failure::run_provider_auth_required_for_evidence(
        state.pool(),
        run.id,
        latest_result_row.as_ref(),
    )
    .await
    .map_err(map_queue_error)?;
    let agent_model = agent_model.map(|text| redact_bound(&text, 256));
    let reviewer_model = reviewer_model.map(|text| redact_bound(&text, 256));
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
            message: failure_message,
            provider_auth_required,
        }),
        _ => None,
    };
    let result_inner = latest_result_row
        .as_ref()
        .and_then(|value| value.get("result").or(Some(value)));
    let summary = result_inner
        .and_then(|inner| inner.get("summary"))
        .and_then(Value::as_str)
        .map(|text| redact_bound(text, MAX_EVIDENCE_TEXT_CHARS));
    let reviewer_summary = result_inner
        .and_then(|inner| inner.get("reviewer"))
        .and_then(|reviewer| reviewer.get("summary"))
        .and_then(Value::as_str)
        .map(|text| redact_bound(text, MAX_EVIDENCE_TEXT_CHARS));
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
        summary: summary
            .or_else(|| reviewer_summary.clone())
            .map(|text| text.trim().chars().take(4_000).collect()),
        reviewer_summary: reviewer_summary.map(|text| text.trim().chars().take(4_000).collect()),
        prompt: None,
        verify,
        review,
        agent_model,
        reviewer_model,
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
        .list_with_extra(
            &ListKnowledgeFilter {
                project_id,
                account_id: actor.account_id,
                manager_view: false,
                statuses: vec![DocumentStatus::Active],
                scope: input.scope.map(Into::into),
                role_key: input.role_key.clone(),
                team_id: None,
                stable_key: input.stable_key.clone(),
                limit,
                cursor,
            },
            &crate::knowledge::ListKnowledgeExtra {
                allowed_team_ids: actor.allowed_team_ids(),
                ..Default::default()
            },
        )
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
    let team_id = request.team_id.map(atrium_contracts::ids::TeamId::as_uuid);
    actor.require_team(team_id)?;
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
        .propose_with_team(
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
            team_id,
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
    let team_id = input.team_id.map(atrium_contracts::ids::TeamId::as_uuid);
    actor.require_team(team_id)?;
    let dependencies: Vec<Uuid> = input
        .depends_on_task_ids
        .iter()
        .map(|id| id.as_uuid())
        .collect();
    actor
        .require_task_links(
            &mut tx,
            project_id,
            input.parent_id.map(TaskId::as_uuid),
            &dependencies,
        )
        .await?;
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
                let mut task = load_task_in_tx(&mut tx, task_id)
                    .await
                    .map_err(map_queue_error)?
                    .filter(|task| task.project_id == project_id)
                    .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
                actor
                    .scope_task_views(&mut tx, std::slice::from_mut(&mut task))
                    .await?;
                tx.commit().await.map_err(|error| database_error(&error))?;
                return Ok(ToolOutcome::replayed(to_json(&task_view(&task)?)?));
            }
            ClaimOutcome::Proceed => {}
        }
    }
    let task = create_task_with_dependencies_in_tx(
        &mut tx,
        &CreateTaskInput {
            project_id,
            parent_id: input.parent_id.map(TaskId::as_uuid),
            team_id,
            required_capabilities: Vec::new(),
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
        &dependencies,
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

async fn brief_list(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: BriefListInput,
) -> Result<ToolOutcome, McpError> {
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_BRIEF_LIST,
        project_id,
        Capability::TaskRead,
        &["task:read"],
    )
    .await?;
    let page = crate::brief::mcp_list_brief_views(state, actor, project_id)
        .await
        .map_err(McpError::Http)?;
    Ok(ToolOutcome::applied(to_json(&page)?))
}

async fn brief_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: BriefGetInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = input.project_id.as_uuid();
    let brief_id = Uuid::parse_str(&input.brief_id).map_err(|_| {
        McpError::validation(vec![ValidationIssue::body(
            "/brief_id",
            "invalid_format",
            "Brief id must be a canonical UUID string.",
        )])
    })?;
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_BRIEF_GET,
        project_id,
        Capability::TaskRead,
        &["task:read"],
    )
    .await?;
    let view = crate::brief::mcp_get_brief_view(state, actor, project_id, brief_id)
        .await
        .map_err(McpError::Http)?;
    Ok(ToolOutcome::applied(to_json(&view)?))
}

async fn brief_update_draft(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: BriefUpdateDraftInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = input.project_id.as_uuid();
    let brief_id = Uuid::parse_str(&input.brief_id).map_err(|_| {
        McpError::validation(vec![ValidationIssue::body(
            "/brief_id",
            "invalid_format",
            "Brief id must be a canonical UUID string.",
        )])
    })?;
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_BRIEF_UPDATE_DRAFT,
        project_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    let view = crate::brief::mcp_update_brief_workspace_draft(
        state,
        actor,
        context,
        project_id,
        brief_id,
        input.expected_revision,
        input.workspace,
    )
    .await
    .map_err(McpError::Http)?;
    Ok(ToolOutcome::applied(to_json(&view)?))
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

// ---------------------------------------------------------------------------
// Additional read-only tools (board, queue, runs, agents, loop, metrics,
// knowledge get/search, task transitions/status)
// ---------------------------------------------------------------------------

async fn board_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: BoardGetInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_BOARD_GET,
        project_id,
        Capability::TaskRead,
        &["project:read", "task:read"],
    )
    .await?;
    let query = atrium_contracts::board::BoardQuery {
        limit: Some(input.limit.unwrap_or(DEFAULT_LIMIT)),
        ..atrium_contracts::board::BoardQuery::default()
    };
    let now = timestamp_from_datetime(state.auth().now())?;
    let snapshot = crate::board::service::load_scoped_board(
        state.pool(),
        project_id,
        &query,
        now,
        actor.allowed_team_ids().as_deref(),
    )
    .await
    .map_err(McpError::Http)?;
    Ok(ToolOutcome::applied(to_json(&snapshot)?))
}

// Counts and the first page must agree on which commands may be disclosed.
// $1 is the project, $2 is the optional team allowlist.
const QUEUE_COMMAND_SCOPE: &str = "project_id = $1 AND ($2::uuid[] IS NULL OR EXISTS(
    SELECT 1 FROM tasks t LEFT JOIN runs r ON r.id=worker_commands.run_id AND r.task_id=t.id
    WHERE t.id=worker_commands.task_id AND t.project_id=$1 AND t.deleted_at IS NULL
      AND t.team_id=ANY($2) AND (worker_commands.run_id IS NULL OR (r.id IS NOT NULL
      AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id], NULL) <@ $2))))";

async fn queue_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: QueueGetInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_QUEUE_GET,
        project_id,
        Capability::TaskRead,
        &["project:read", "task:read"],
    )
    .await?;
    let limit = i64::from(input.limit.unwrap_or(DEFAULT_LIMIT));
    let teams = actor.allowed_team_ids();
    let counts = sqlx::query(
        "SELECT \
            COUNT(*) FILTER (WHERE status = 'ready')::bigint AS ready, \
            COUNT(*) FILTER (WHERE status = 'running')::bigint AS running, \
            COUNT(*) FILTER (WHERE status = 'blocked')::bigint AS blocked, \
            COUNT(*) FILTER (WHERE status = 'review')::bigint AS review, \
            COUNT(*) FILTER (WHERE status = 'done')::bigint AS done \
         FROM tasks WHERE project_id = $1 AND deleted_at IS NULL AND kind <> 'design_study' \
           AND ($2::uuid[] IS NULL OR team_id=ANY($2))",
    )
    .bind(project_id)
    .bind(teams.as_deref())
    .fetch_one(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let command_counts = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT \
            COUNT(*) FILTER (WHERE status = 'queued')::bigint AS queued, \
            COUNT(*) FILTER (WHERE status IN ('claimed','running'))::bigint AS active \
         FROM worker_commands WHERE {QUEUE_COMMAND_SCOPE}",
    )))
    .bind(project_id)
    .bind(teams.as_deref())
    .fetch_one(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let queued_rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, task_id, kind, priority, created_at FROM worker_commands \
         WHERE {QUEUE_COMMAND_SCOPE} AND task_id IS NOT NULL AND status = 'queued' \
         ORDER BY priority DESC, created_at ASC, id ASC LIMIT $3",
    )))
    .bind(project_id)
    .bind(teams.as_deref())
    .bind(limit)
    .fetch_all(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let queued = queued_rows
        .iter()
        .map(queued_command_view)
        .collect::<Result<Vec<_>, _>>()?;
    let ready_rows = sqlx::query(
        "SELECT id, title, priority, role_key, created_at FROM tasks \
         WHERE project_id = $1 AND deleted_at IS NULL AND kind <> 'design_study' AND status = 'ready' \
         AND ($3::uuid[] IS NULL OR team_id=ANY($3)) \
         ORDER BY priority DESC, created_at ASC, id ASC LIMIT $2",
    )
    .bind(project_id)
    .bind(limit)
    .bind(teams.as_deref())
    .fetch_all(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let ready = ready_rows
        .iter()
        .map(ready_task_view)
        .collect::<Result<Vec<_>, _>>()?;
    let loop_state: Option<String> =
        sqlx::query_scalar("SELECT state FROM project_loops WHERE project_id = $1")
            .bind(project_id)
            .fetch_optional(state.pool())
            .await
            .map_err(|error| database_error(&error))?;
    Ok(ToolOutcome::applied(json!({
        "project_id": project_id,
        "loop_state": loop_state.unwrap_or_else(|| "active".to_owned()),
        "counts": {
            "ready": row_count(&counts, "ready")?,
            "running": row_count(&counts, "running")?,
            "blocked": row_count(&counts, "blocked")?,
            "review": row_count(&counts, "review")?,
            "done": row_count(&counts, "done")?,
            "queued_commands": row_count(&command_counts, "queued")?,
            "active_commands": row_count(&command_counts, "active")?,
        },
        "queued_commands": queued,
        "ready_tasks": ready,
    })))
}

fn queued_command_view(row: &PgRow) -> Result<Value, McpError> {
    let decode = |e| row_error(&e, "queue row");
    Ok(json!({
        "id": row.try_get::<Uuid, _>("id").map_err(decode)?,
        "task_id": row.try_get::<Uuid, _>("task_id").map_err(decode)?,
        "kind": row.try_get::<String, _>("kind").map_err(decode)?,
        "priority": row.try_get::<i32, _>("priority").map_err(decode)?,
        "created_at": timestamp_from_datetime(row.try_get("created_at").map_err(decode)?)?,
    }))
}

fn ready_task_view(row: &PgRow) -> Result<Value, McpError> {
    let decode = |e| row_error(&e, "queue row");
    Ok(json!({
        "id": row.try_get::<Uuid, _>("id").map_err(decode)?,
        "title": row.try_get::<String, _>("title").map_err(decode)?,
        "priority": row.try_get::<i32, _>("priority").map_err(decode)?,
        "role_key": row.try_get::<Option<String>, _>("role_key").map_err(decode)?,
        "created_at": timestamp_from_datetime(row.try_get("created_at").map_err(decode)?)?,
    }))
}

fn row_count(row: &PgRow, name: &str) -> Result<u64, McpError> {
    let value: i64 = row
        .try_get(name)
        .map_err(|error| row_error(&error, "row count decode failed"))?;
    Ok(u64::try_from(value).unwrap_or(0))
}

async fn run_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: RunGetInput,
) -> Result<ToolOutcome, McpError> {
    let queue = QueueService::new(state.pool().clone());
    let run = queue
        .get_run(input.run_id.as_uuid())
        .await
        .map_err(map_queue_error)?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    let task = queue
        .get_task(run.task_id)
        .await
        .map_err(map_queue_error)?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_RUN_GET,
        task.project_id,
        Capability::RunRead,
        &["run:read"],
    )
    .await?;
    actor.require_run_teams(&task, &run)?;
    let mut view = run_view(&run, task.project_id)?;
    actor
        .scope_run_views(state.pool(), std::slice::from_mut(&mut view))
        .await?;
    Ok(ToolOutcome::applied(to_json(&view)?))
}

async fn run_events_list(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: RunEventsListInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let queue = QueueService::new(state.pool().clone());
    let run = queue
        .get_run(input.run_id.as_uuid())
        .await
        .map_err(map_queue_error)?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    let task = queue
        .get_task(run.task_id)
        .await
        .map_err(map_queue_error)?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_RUN_EVENTS_LIST,
        task.project_id,
        Capability::RunRead,
        &["run:read"],
    )
    .await?;
    actor.require_run_teams(&task, &run)?;
    let limit = i64::from(input.limit.unwrap_or(DEFAULT_LIMIT));
    let rows = sqlx::query(
        "SELECT seq, type, payload, actor_type, actor_id, occurred_at \
         FROM events WHERE run_id = $1 ORDER BY seq ASC LIMIT $2",
    )
    .bind(input.run_id.as_uuid())
    .bind(limit)
    .fetch_all(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        let payload: Json<Value> = row
            .try_get("payload")
            .map_err(|error| row_error(&error, "run event payload"))?;
        items.push(json!({
            "seq": row.try_get::<i64, _>("seq").map_err(|error| row_error(&error, "run event row"))?,
            "type": row.try_get::<String, _>("type").map_err(|error| row_error(&error, "run event row"))?,
            "payload": payload.0,
            "actor_type": row.try_get::<String, _>("actor_type").map_err(|error| row_error(&error, "run event row"))?,
            "actor_id": row.try_get::<String, _>("actor_id").map_err(|error| row_error(&error, "run event row"))?,
            "occurred_at": timestamp_from_datetime(row.try_get::<OffsetDateTime, _>("occurred_at").map_err(|error| row_error(&error, "run event row"))?)?,
        }));
    }
    Ok(ToolOutcome::applied(json!({
        "run_id": input.run_id,
        "task_id": TaskId::from_uuid(run.task_id),
        "items": items,
    })))
}

const AGENT_ROSTER_SELECT: &str = "SELECT a.id, a.project_id, a.role_id, \
     COALESCE(a.role_key, r.key) AS role_key, a.team_id, a.system_managed, \
     t.name AS team_name, a.name, a.status, a.desk_index, a.model, a.avatar, a.config, \
     a.created_at, a.updated_at \
     FROM agent_instances a LEFT JOIN teams t ON t.id = a.team_id AND t.project_id = a.project_id \
     LEFT JOIN roles r ON r.id = a.role_id AND r.project_id = a.project_id";

fn agent_roster_json(row: &PgRow) -> Result<Value, McpError> {
    let config: Json<Value> = row
        .try_get("config")
        .map_err(|error| row_error(&error, "agent config"))?;
    let system_managed: bool = row
        .try_get("system_managed")
        .map_err(|error| row_error(&error, "agent row"))?;
    let role_key: Option<String> = row
        .try_get("role_key")
        .map_err(|error| row_error(&error, "agent row"))?;
    let immutable =
        system_managed && role_key.as_deref() == Some(atrium_core::roles::ORCHESTRATOR_ROLE_KEY);
    Ok(json!({
        "id": row.try_get::<Uuid, _>("id").map_err(|error| row_error(&error, "agent row"))?,
        "project_id": row.try_get::<Uuid, _>("project_id").map_err(|error| row_error(&error, "agent row"))?,
        "role_id": row.try_get::<Option<Uuid>, _>("role_id").map_err(|error| row_error(&error, "agent row"))?,
        "role_key": role_key,
        "system_managed": system_managed,
        "immutable": immutable,
        "team_id": row.try_get::<Option<Uuid>, _>("team_id").map_err(|error| row_error(&error, "agent row"))?,
        "team_name": row.try_get::<Option<String>, _>("team_name").map_err(|error| row_error(&error, "agent row"))?,
        "name": row.try_get::<String, _>("name").map_err(|error| row_error(&error, "agent row"))?,
        "status": row.try_get::<String, _>("status").map_err(|error| row_error(&error, "agent row"))?,
        "desk_index": row.try_get::<Option<i32>, _>("desk_index").map_err(|error| row_error(&error, "agent row"))?,
        "model": row.try_get::<Option<String>, _>("model").map_err(|error| row_error(&error, "agent row"))?,
        "avatar": row.try_get::<Option<String>, _>("avatar").map_err(|error| row_error(&error, "agent row"))?,
        "config": config.0,
        "created_at": timestamp_from_datetime(row.try_get::<OffsetDateTime, _>("created_at").map_err(|error| row_error(&error, "agent row"))?)?,
        "updated_at": timestamp_from_datetime(row.try_get::<OffsetDateTime, _>("updated_at").map_err(|error| row_error(&error, "agent row"))?)?,
    }))
}

async fn agent_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: AgentGetInput,
) -> Result<ToolOutcome, McpError> {
    let project_id = input.project_id.as_uuid();
    let agent_id = input.agent_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_AGENT_GET,
        project_id,
        Capability::AgentRead,
        &["project:read"],
    )
    .await?;
    let sql = format!("{AGENT_ROSTER_SELECT} WHERE a.project_id = $1 AND a.id = $2");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(agent_id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    let team_id = row
        .try_get("team_id")
        .map_err(|error| row_error(&error, "agent team"))?;
    if !actor.allows_team(team_id) {
        return Err(McpError::Http(ApiError::not_found()));
    }
    Ok(ToolOutcome::applied(agent_roster_json(&row)?))
}

async fn agent_list(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: AgentListInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_AGENT_LIST,
        project_id,
        Capability::AgentRead,
        &["project:read"],
    )
    .await?;
    let limit = i64::from(input.limit.unwrap_or(DEFAULT_LIMIT));
    let sql = format!(
        "{AGENT_ROSTER_SELECT} WHERE a.project_id = $1 \
           AND ($2::text IS NULL OR COALESCE(a.role_key, r.key) = $2) \
           AND ($3::text IS NULL OR a.status = $3) \
           AND ($5::uuid[] IS NULL OR a.team_id = ANY($5)) \
         ORDER BY a.desk_index NULLS LAST, a.created_at ASC, a.id ASC LIMIT $4"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(input.role_key.as_deref())
        .bind(input.status.as_deref())
        .bind(limit)
        .bind(actor.allowed_team_ids())
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(agent_roster_json(row)?);
    }
    Ok(ToolOutcome::applied(json!({ "items": items })))
}

async fn loop_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: LoopGetInput,
) -> Result<ToolOutcome, McpError> {
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_LOOP_GET,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let service = QueueService::new(state.pool().clone());
    let record = match service
        .get_project_loop(project_id)
        .await
        .map_err(map_queue_error)?
    {
        Some(record) => record,
        None => service
            .ensure_project_loop(project_id, state.auth().now())
            .await
            .map_err(map_queue_error)?,
    };
    let counts = sqlx::query(
        "SELECT \
            (SELECT count(*) FROM tasks WHERE project_id = $1 AND deleted_at IS NULL AND status = 'ready')::bigint AS ready, \
            (SELECT count(*) FROM tasks WHERE project_id = $1 AND deleted_at IS NULL AND status = 'running')::bigint AS running, \
            (SELECT count(*) FROM tasks WHERE project_id = $1 AND deleted_at IS NULL AND status = 'blocked')::bigint AS blocked, \
            (SELECT count(*) FROM worker_commands WHERE project_id = $1 AND status = 'queued')::bigint AS queued",
    )
    .bind(project_id)
    .fetch_one(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let mut payload = json!({
        "project_id": project_id,
        "state": record.state.as_str(),
        "revision": record.revision,
        "updated_by": record.updated_by,
        "updated_at": timestamp_from_datetime(record.updated_at)?,
        "counts": {
            "ready": row_count(&counts, "ready")?,
            "running": row_count(&counts, "running")?,
            "blocked": row_count(&counts, "blocked")?,
            "queued_commands": row_count(&counts, "queued")?,
        },
    });
    if let Some(object) = payload.as_object_mut() {
        if let Some(reason) = record.stop_reason {
            object.insert(
                "stop_reason".to_owned(),
                Value::String(reason.as_str().to_owned()),
            );
        }
        if let Some(detail) = record.stop_detail.as_deref() {
            object.insert("stop_detail".to_owned(), Value::String(detail.to_owned()));
        }
        if let Some(stopped_at) = record.stopped_at {
            object.insert(
                "stopped_at".to_owned(),
                json!(timestamp_from_datetime(stopped_at)?),
            );
        }
        if let Some(deadline_at) = record.deadline_at {
            object.insert(
                "deadline_at".to_owned(),
                json!(timestamp_from_datetime(deadline_at)?),
            );
        }
    }
    Ok(ToolOutcome::applied(payload))
}

async fn metrics_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: MetricsGetInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_METRICS_GET,
        project_id,
        Capability::RunRead,
        &["project:read", "run:read"],
    )
    .await?;
    // This tool currently reports whole-project aggregates only.
    if !actor.allows_team(None) {
        return Err(McpError::Http(ApiError::not_found()));
    }
    let now = state.auth().now();
    let to = timestamp_from_datetime(now)?;
    let (from, bucket) = if let Some(days) = input.window_days {
        let from_millis = to
            .unix_millis()
            .saturating_sub(i64::from(days).saturating_mul(86_400_000));
        let from = atrium_contracts::time::Timestamp::from_unix_millis(from_millis)
            .map_err(|_| McpError::Http(ApiError::internal_error()))?;
        (
            Some(from),
            Some(atrium_contracts::metrics::MetricsBucket::Day),
        )
    } else {
        (None, None)
    };
    let query = atrium_contracts::metrics::MetricsQuery {
        from,
        to: Some(to),
        bucket,
        team_id: None,
    };
    let service = crate::metrics::MetricsService::new(state.pool().clone());
    let value = service
        .load_project_metrics_full(project_id, &query, input.role_key.as_deref(), now)
        .await
        .map_err(McpError::Http)?;
    Ok(ToolOutcome::applied(value))
}

async fn knowledge_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: KnowledgeGetInput,
) -> Result<ToolOutcome, McpError> {
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_KNOWLEDGE_GET,
        project_id,
        Capability::KnowledgeRead,
        &["knowledge:read"],
    )
    .await?;
    let service = KnowledgeService::new(state.pool().clone());
    let record = service
        .get(
            project_id,
            input.document_id.as_uuid(),
            actor.account_id,
            false,
        )
        .await
        .map_err(map_knowledge_error)?;
    if record.status != DocumentStatus::Active
        || record.archived_at.is_some()
        || record.disabled_at.is_some()
        || (record.team_id.is_some() && !actor.allows_team(record.team_id))
    {
        return Err(McpError::Http(ApiError::not_found()));
    }
    let view = record.to_ext_view().map_err(map_knowledge_error)?;
    Ok(ToolOutcome::applied(to_json(&view)?))
}

async fn knowledge_search(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: KnowledgeSearchInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_KNOWLEDGE_SEARCH,
        project_id,
        Capability::KnowledgeRead,
        &["knowledge:read"],
    )
    .await?;
    let service = KnowledgeService::new(state.pool().clone());
    let page = service
        .list_with_extra(
            &ListKnowledgeFilter {
                project_id,
                account_id: actor.account_id,
                manager_view: false,
                statuses: vec![DocumentStatus::Active],
                scope: input.scope.map(Into::into),
                role_key: input.role_key.clone(),
                team_id: None,
                stable_key: None,
                limit: input.limit.unwrap_or(DEFAULT_LIMIT),
                cursor: None,
            },
            &crate::knowledge::ListKnowledgeExtra {
                allowed_team_ids: actor.allowed_team_ids(),
                query: input.query.clone(),
                pinned: None,
                review_after: None,
                include_archived: false,
            },
        )
        .await
        .map_err(map_knowledge_error)?;
    let mut items = Vec::with_capacity(page.items.len());
    for record in &page.items {
        items.push(record.to_view().map_err(map_knowledge_error)?);
    }
    let page = KnowledgePage::new(items, None);
    Ok(ToolOutcome::applied(to_json(&page)?))
}

async fn task_transitions_list(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: TaskTransitionsListInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let mut project_id = input
        .project_id
        .map(atrium_contracts::ids::ProjectId::as_uuid);
    if let Some(task_id) = input.task_id {
        let task_project = actor.task_project(state.pool(), task_id.as_uuid()).await?;
        if let Some(project_id) = project_id
            && project_id != task_project
        {
            return Err(McpError::Http(ApiError::not_found()));
        }
        project_id = Some(task_project);
    }
    let Some(project_id) = project_id else {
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
        TOOL_TASK_TRANSITIONS_LIST,
        project_id,
        Capability::TaskRead,
        &["task:read"],
    )
    .await?;
    let limit = i64::from(input.limit.unwrap_or(DEFAULT_LIMIT));
    let rows = sqlx::query(
        "SELECT seq, type, task_id, run_id, \
             CASE WHEN $4::uuid[] IS NULL THEN payload ELSE jsonb_strip_nulls(jsonb_build_object( \
               'from_status',payload->>'from_status','to_status',payload->>'to_status','status',payload->>'status' \
             )) END AS payload, actor_type, actor_id, occurred_at \
         FROM events \
         WHERE project_id = $1 \
           AND type IN ('task.created','task.updated','task.status_changed','task.retried', \
                        'task.delegated','task.reassigned','review.pending') \
           AND ($2::uuid IS NULL OR task_id = $2) \
           AND ($4 IS NULL OR EXISTS(SELECT 1 FROM tasks t \
               LEFT JOIN runs r ON r.id=events.run_id AND r.task_id=t.id \
               WHERE t.id=events.task_id AND t.project_id=$1 AND t.deleted_at IS NULL \
               AND t.team_id=ANY($4) AND (events.run_id IS NULL OR (r.id IS NOT NULL \
                 AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $4)))) \
         ORDER BY seq DESC LIMIT $3",
    )
    .bind(project_id)
    .bind(input.task_id.map(atrium_contracts::ids::TaskId::as_uuid))
    .bind(limit)
    .bind(actor.allowed_team_ids())
    .fetch_all(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        let payload: Json<Value> = row
            .try_get("payload")
            .map_err(|error| row_error(&error, "transition payload"))?;
        items.push(json!({
            "seq": row.try_get::<i64, _>("seq").map_err(|error| row_error(&error, "transition row"))?,
            "type": row.try_get::<String, _>("type").map_err(|error| row_error(&error, "transition row"))?,
            "task_id": row.try_get::<Option<Uuid>, _>("task_id").map_err(|error| row_error(&error, "transition row"))?,
            "run_id": row.try_get::<Option<Uuid>, _>("run_id").map_err(|error| row_error(&error, "transition row"))?,
            "payload": payload.0,
            "actor_type": row.try_get::<String, _>("actor_type").map_err(|error| row_error(&error, "transition row"))?,
            "actor_id": row.try_get::<String, _>("actor_id").map_err(|error| row_error(&error, "transition row"))?,
            "occurred_at": timestamp_from_datetime(row.try_get::<OffsetDateTime, _>("occurred_at").map_err(|error| row_error(&error, "transition row"))?)?,
        }));
    }
    Ok(ToolOutcome::applied(json!({ "items": items })))
}

async fn audit_report_list(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: AuditReportListInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_AUDIT_REPORT_LIST,
        project_id,
        Capability::TaskRead,
        &["task:read"],
    )
    .await?;
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    let mut severity_names: Vec<&str> = input
        .severity
        .iter()
        .map(|severity| severity.as_str())
        .collect();
    severity_names.sort_unstable();
    severity_names.dedup();
    let scope = format!(
        "mcp:audit_reports:v1:project={project_id}:task={}:run={}:severity={}:limit={limit}",
        input
            .task_id
            .map_or_else(String::new, |id| id.as_uuid().to_string()),
        input
            .run_id
            .map_or_else(String::new, |id| id.as_uuid().to_string()),
        severity_names.join(","),
    );
    let cursor_position = input
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope).map_err(|_| McpError::invalid_cursor()))
        .transpose()?;
    let cursor = cursor_position
        .map(|position| -> Result<(OffsetDateTime, Uuid), McpError> {
            Ok((datetime_from_micros(position.key)?, position.id))
        })
        .transpose()?;
    let filter = ListReportsFilter {
        project_id,
        task_id: input.task_id.map(TaskId::as_uuid),
        run_id: input.run_id.map(RunId::as_uuid),
        severity: input.severity.clone(),
        created_after: None,
        created_before: None,
        cursor,
        limit,
    };
    let service = AuditTaskService::new(state.pool().clone());
    let records = service
        .list_reports(&filter)
        .await
        .map_err(map_audit_error)?;
    let page_size =
        usize::try_from(limit).map_err(|_| McpError::Http(ApiError::internal_error()))?;
    let has_more = records.len() > page_size;
    let mut items = Vec::with_capacity(records.len().min(page_size));
    let mut last_position = None;
    for record in records.iter().take(page_size) {
        last_position = Some((record.created_at, record.id));
        items.push(record.to_view().map_err(map_audit_error)?);
    }
    let next_cursor = if has_more {
        last_position
            .map(|(created_at, id)| -> Result<String, McpError> {
                Ok(encode_cursor(
                    &scope,
                    CursorPosition {
                        key: datetime_micros(created_at)?,
                        id,
                    },
                )?)
            })
            .transpose()?
    } else {
        None
    };
    let page = AuditReportPage::new(items, next_cursor);
    Ok(ToolOutcome::applied(to_json(&page)?))
}

async fn audit_report_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: AuditReportGetInput,
) -> Result<ToolOutcome, McpError> {
    let service = AuditTaskService::new(state.pool().clone());
    let record = service
        .get_report(input.report_id.as_uuid())
        .await
        .map_err(map_audit_error)?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_AUDIT_REPORT_GET,
        record.project_id,
        Capability::TaskRead,
        &["task:read"],
    )
    .await?;
    let view: AuditReportView = record.to_view().map_err(map_audit_error)?;
    Ok(ToolOutcome::applied(to_json(&view)?))
}

fn audit_action_request_meta(context: &RequestContext) -> AuditRequestMeta {
    AuditRequestMeta {
        request_id: Some(context.request_id),
        ip_address: context.ip_address.clone(),
        user_agent: context.user_agent.clone(),
    }
}

async fn audit_finding_dismiss(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    headers: &HeaderMap,
    input: AuditFindingDismissInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let report_id = input.report_id.as_uuid();
    let service = AuditTaskService::new(state.pool().clone());
    let record = service
        .get_report(report_id)
        .await
        .map_err(map_audit_error)?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_AUDIT_FINDING_DISMISS,
        record.project_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    let key = resolve_idempotency_key(input.idempotency_key.as_deref(), headers)?;
    let request = DismissFindingRequest {
        reason: input.reason.clone(),
    };
    let route = format!(
        "mcp:atrium_audit_finding_dismiss:{report_id}:{}",
        input.finding_key
    );
    let actor_key = format!("mcp:user:{}", actor.account_id);
    let idempotency = if let Some(key) = key {
        let canonical = serde_json::to_vec(&request)
            .map_err(|error| encode_error(error, "audit request encoding failed"))?;
        let request_hash = idempotency::request_hash(&route, &canonical);
        Some(RemediationIdempotency {
            actor_key,
            route,
            key,
            request_hash,
        })
    } else {
        None
    };
    let action_context = FindingActionContext {
        report_id,
        finding_key: input.finding_key,
        actor_account_id: actor.account_id,
        token_id: actor
            .principal
            .token_id
            .map(atrium_contracts::ids::PatId::as_uuid),
        now: state.auth().now(),
        idempotency,
        request_meta: audit_action_request_meta(context),
    };
    let outcome = service
        .dismiss_finding(&action_context, &request)
        .await
        .map_err(map_audit_error)?;
    audit_finding_outcome(outcome)
}

async fn audit_finding_restore(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    headers: &HeaderMap,
    input: AuditFindingRestoreInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let report_id = input.report_id.as_uuid();
    let service = AuditTaskService::new(state.pool().clone());
    let record = service
        .get_report(report_id)
        .await
        .map_err(map_audit_error)?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_AUDIT_FINDING_RESTORE,
        record.project_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    let key = resolve_idempotency_key(input.idempotency_key.as_deref(), headers)?;
    let request = RestoreFindingRequest {};
    let route = format!(
        "mcp:atrium_audit_finding_restore:{report_id}:{}",
        input.finding_key
    );
    let actor_key = format!("mcp:user:{}", actor.account_id);
    let idempotency = if let Some(key) = key {
        let canonical = serde_json::to_vec(&request)
            .map_err(|error| encode_error(error, "audit request encoding failed"))?;
        let request_hash = idempotency::request_hash(&route, &canonical);
        Some(RemediationIdempotency {
            actor_key,
            route,
            key,
            request_hash,
        })
    } else {
        None
    };
    let action_context = FindingActionContext {
        report_id,
        finding_key: input.finding_key,
        actor_account_id: actor.account_id,
        token_id: actor
            .principal
            .token_id
            .map(atrium_contracts::ids::PatId::as_uuid),
        now: state.auth().now(),
        idempotency,
        request_meta: audit_action_request_meta(context),
    };
    let outcome = service
        .restore_finding(&action_context, &request)
        .await
        .map_err(map_audit_error)?;
    audit_finding_outcome(outcome)
}

fn audit_finding_outcome(outcome: FindingStatusWriteOutcome) -> Result<ToolOutcome, McpError> {
    match outcome {
        FindingStatusWriteOutcome::Applied(view) => Ok(ToolOutcome::applied(to_json(&view)?)),
        FindingStatusWriteOutcome::Replayed(view) => Ok(ToolOutcome::replayed(to_json(&view)?)),
    }
}

async fn audit_request_create(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    headers: &HeaderMap,
    input: AuditRequestCreateInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_AUDIT_REQUEST_CREATE,
        project_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    let key = resolve_idempotency_key(input.idempotency_key.as_deref(), headers)?;
    let request = input.start_request();
    let route = format!("mcp:atrium_audit_request_create:{project_id}");
    let actor_key = format!("mcp:user:{}", actor.account_id);
    let idempotency = if let Some(key) = key {
        let canonical = serde_json::to_vec(&request)
            .map_err(|error| encode_error(error, "audit request encoding failed"))?;
        let request_hash = idempotency::request_hash(&route, &canonical);
        Some(RemediationIdempotency {
            actor_key,
            route,
            key,
            request_hash,
        })
    } else {
        None
    };
    let create_context = AuditRequestCreateContext {
        project_id,
        actor_account_id: actor.account_id,
        token_id: actor
            .principal
            .token_id
            .map(atrium_contracts::ids::PatId::as_uuid),
        now: state.auth().now(),
        idempotency,
        request_meta: audit_action_request_meta(context),
    };
    let outcome = create_audit_request(state.pool(), &create_context, &request)
        .await
        .map_err(map_audit_error)?;
    match outcome {
        AuditRequestWriteOutcome::Applied(view) => Ok(ToolOutcome::applied(to_json(&view)?)),
        AuditRequestWriteOutcome::Replayed(view) => Ok(ToolOutcome::replayed(to_json(&view)?)),
    }
}

async fn audit_request_list(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: AuditRequestListInput,
) -> Result<ToolOutcome, McpError> {
    validate_input(&input)?;
    let project_id = input.project_id.as_uuid();
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_AUDIT_REQUEST_LIST,
        project_id,
        Capability::TaskRead,
        &["task:read"],
    )
    .await?;
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    let scope = format!("mcp:audit_requests:v1:project={project_id}:limit={limit}");
    let cursor_position = input
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope).map_err(|_| McpError::invalid_cursor()))
        .transpose()?;
    let cursor = cursor_position
        .map(|position| -> Result<(OffsetDateTime, Uuid), McpError> {
            Ok((datetime_from_micros(position.key)?, position.id))
        })
        .transpose()?;
    let records = list_audit_requests(
        state.pool(),
        &ListAuditRequestsFilter {
            project_id,
            cursor,
            limit,
        },
    )
    .await
    .map_err(map_audit_error)?;
    let page_size =
        usize::try_from(limit).map_err(|_| McpError::Http(ApiError::internal_error()))?;
    let has_more = records.len() > page_size;
    let mut items = Vec::with_capacity(records.len().min(page_size));
    let mut last_position = None;
    for record in records.iter().take(page_size) {
        last_position = Some((record.created_at, record.id));
        items.push(record.to_view().map_err(map_audit_error)?);
    }
    let next_cursor = if has_more {
        last_position
            .map(|(created_at, id)| -> Result<String, McpError> {
                Ok(encode_cursor(
                    &scope,
                    CursorPosition {
                        key: datetime_micros(created_at)?,
                        id,
                    },
                )?)
            })
            .transpose()?
    } else {
        None
    };
    let page = AuditRequestPage::new(items, next_cursor);
    Ok(ToolOutcome::applied(to_json(&page)?))
}

async fn task_status_get(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    input: TaskStatusGetInput,
) -> Result<ToolOutcome, McpError> {
    let queue = QueueService::new(state.pool().clone());
    let task = queue
        .get_task(input.task_id.as_uuid())
        .await
        .map_err(map_queue_error)?
        .ok_or_else(|| McpError::Http(ApiError::not_found()))?;
    authorize_project_mcp(
        state,
        actor,
        context,
        TOOL_TASK_STATUS_GET,
        task.project_id,
        Capability::TaskRead,
        &["task:read"],
    )
    .await?;
    actor.require_team(task.team_id)?;
    Ok(ToolOutcome::applied(json!({
        "task_id": TaskId::from_uuid(task.id),
        "project_id": ProjectId::from_uuid(task.project_id),
        "title": task.title,
        "status": task.status.as_str(),
        "kind": task.kind.as_str(),
        "priority": task.priority,
        "role_key": task.role_key,
        "attempts_used": task.attempts_used,
        "max_attempts": task.max_attempts,
        "infrastructure_attempts": task.infra_attempts,
        "needs_attention_reason": task.needs_attention_reason,
        "revision": task.revision,
        "created_at": timestamp_from_datetime(task.created_at)?,
        "updated_at": timestamp_from_datetime(task.updated_at)?,
    })))
}
