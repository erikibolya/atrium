//! Deterministic JSON Schema and `OpenAPI` 3.1 export.
//!
//! Single source of truth: Rust DTOs in this crate derive `schemars::JsonSchema` (with manual
//! implementations for validated newtypes like [`crate::Timestamp`], [`crate::Sha256Hash`] and
//! [`crate::EventType`]). Export is a pure function of the crate: no filesystem reads, timestamps,
//! host paths or random state. `tests/schema.rs` asserts that the committed artifacts in
//! `docs/api/` equal [`export_all`]; regenerate them with:
//!
//! ```text
//! cargo run -p atrium-contracts --example export_contracts
//! ```
//!
//! Artifacts:
//!
//! - `docs/api/openapi.json` — HTTP API paths, auth schemes, error envelope and component schemas
//! - `docs/api/errors.schema.json` — error envelope, validation issue shape and error-code registry
//! - `docs/api/events.schema.json` — event envelope, payloads and event catalog
//! - `docs/api/worker-protocol.v1.schema.json` — worker protocol v1 DTOs
//! - `docs/api/renderer-protocol.v1.schema.json` — renderer adapter protocol v1 DTOs
//! - `docs/api/capture.v1.schema.json` — capture/annotation/round schema v1
//!
//! Versioning: additive changes within `/api/v1`, event `version = 1`, worker/renderer
//! `protocol_version = 1` and capture `schema_version = 1` are allowed; removing/renaming/retyping
//! fields or tightening requests requires a version bump or a new major path. Schema `$id` URLs
//! are stable (`https://contracts.atrium.local/schemas/v1/<file>`), object properties and
//! `required` arrays are sorted, and no host paths or timestamps appear.

mod captures;
mod studio;

use std::path::Path;

use schemars::JsonSchema;
use schemars::generate::{SchemaGenerator, SchemaSettings};
use serde_json::{Map, Value, json};

use crate::artifacts::ArtifactView;
use crate::audit_tasks::{
    AuditFindingDismissedPayload, AuditFindingRestoredPayload, AuditRemediationCreatedPayload,
    AuditReportCreatedPayload, AuditReportPage, AuditReportView, AuditRequestCreatedPayload,
    AuditRequestPage, AuditRequestStartRequest, AuditRequestView, CreateRemediationTasksRequest,
    CreateRemediationTasksResponse, DismissFindingRequest, RestoreFindingRequest,
};
use crate::auth::{
    AcceptedResponse, AccountPage, AccountView, AuthSessionView, ChangePasswordRequest,
    CreateAccountRequest, ForgotPasswordRequest, InviteAcceptRequest, InviteAcceptResponse,
    InviteCreateRequest, InviteCreatedResponse, InvitePage, InviteView, LoginRequest,
    LogoutRequest, LogoutResponse, PasswordResetCompleteResponse, PasswordResetCreateRequest,
    PasswordResetCreatedResponse, PasswordResetRequest, UpdateAccountRequest,
};
use crate::budgets::{
    BudgetBoostGrantedPayload, BudgetBoostRevokedPayload, BudgetSpendRecordedPayload,
    BudgetWaitClearedPayload, BudgetWaitStartedPayload,
};
use crate::capture::{
    Annotation, AnnotationShape, AnnotationStyle, AnnotationTime, CaptureMedia, CaptureViewport,
    Point, RoundArtifact, TraceActionEntry, TraceConsoleEntry, TraceDocument, TraceNetworkEntry,
    VisualCapture, VisualRound,
};
use crate::common::{Metadata, TokenUsage};
use crate::design::{DesignGenerationJobEventPayload, DesignHandoffEventPayload};
use crate::environments::{
    EnvironmentCandidateEventPayload, EnvironmentDeploymentEventPayload, EnvironmentEventPayload,
};
use crate::errors::{ApiErrorBody, ApiErrorEnvelope, ErrorCode, ErrorDetails};
use crate::events::{
    ArtifactCreatedPayload, AuditCreatedPayload, BudgetBoostExpiredPayload, BudgetExhaustedPayload,
    BudgetUpdatedPayload, CaptureEventPayload, CaptureEvidencePayload, DesignDecisionEventPayload,
    DesignStudyEventPayload, DesignVariantReadyPayload, EVENT_CATALOG, EventEnvelope,
    EventResource, KnowledgeActivatedPayload, KnowledgeProposedPayload, KnowledgeSupersededPayload,
    LoopUpdatedPayload, MembershipEventPayload, OpsEventPayload, ProjectEventPayload,
    RawEventEnvelope, ReviewDecisionPayload, RoundCreatedPayload, RunCreatedPayload,
    RunEventPayload, RunStatusChangedPayload, StreamResetPayload, StreamResetReason,
    TaskCreatedPayload, TaskDeletedPayload, TaskStatusChangedPayload, TaskUpdatedPayload,
    TokenEventPayload, WorkerEventPayload,
};
use crate::feedback::{
    TaskFeedbackUpdatedEventPayload, TaskSplitEventPayload, TaskUnblockedEventPayload,
};
use crate::ids::RequestId;
use crate::lifecycle::{
    PermanentDeleteProjectRequest, PermanentDeleteProjectResponse, PermanentDeleteTaskRequest,
    PermanentDeleteTaskResponse,
};
use crate::model_defaults::{
    InstanceModelDefaultsView, ModelAvailabilityView, PatchInstanceModelDefaultsRequest,
    UpdateInstanceModelDefaultsRequest,
};
use crate::ops::{
    AuditEventPage, HealthLiveResponse, HealthReadyResponse, LoopActionRequest, LoopStopRequest,
    ProjectLoopView,
};
use crate::orchestrator::{OrchestratorPlanPayload, OrchestratorTaskDraft};
use crate::projects::{
    AddMembershipRequest, AgentInstancePage, AgentInstanceView, ArchiveProjectRequest,
    CreateAgentRequest, CreateProjectRequest, CreateRoleRequest, MembershipPage, MembershipView,
    ProjectPage, ProjectView, RolePage, RoleView, UpdateAgentRequest, UpdateMembershipRequest,
    UpdateProjectRequest, UpdateRoleRequest,
};
use crate::renderer::{
    AdapterDescriptor, AdapterLogMessage, AdapterMessage, AdapterProgressMessage, RenderArtifact,
    RenderLimits, RenderManifest, RenderProject, RenderRequest, RenderVariantManifest,
    RenderVariantRequest, RendererError, RendererErrorCode, RendererRegistration, Viewport,
};
use crate::reviews::{ReviewSubmitRequest, ReviewSubmitResponse};
use crate::runs::{RunCancelRequest, RunCancelResponse, RunDetailView};
use crate::supervisor::ReadyWaitView;
use crate::tasks::{
    CreateTaskRequest, TaskCancelRequest, TaskCancelResponse, TaskPage, TaskQueueRequest,
    TaskQueueResponse, TaskView, UpdateTaskRequest,
};
use crate::tokens::{
    AgentTokenCreateResponse, AgentTokenPage, AgentTokenRevokeResponse, CreateAgentTokenRequest,
    CreateTokenRequest, PatCreateResponse, PatPage, PatRevokeResponse, RotateTokenRequest,
};
use crate::validation::{ValidationIssue, ValidationLocation};
use crate::worker::{
    ActiveLease, AdapterVersionInfo, AgentRunStats, ClaimRequest, ClaimResponse, CommandBudget,
    CommandCommandPayload, CommandEnvelope, CommandError, CommandKind, CommandOutputRef,
    CommandPayload, CommandResult, CommandResultPayload, CommandResultRequest,
    CommandResultResponse, CommitSummary, DesignGenerateCommandPayload, DesignGenerateResult,
    DesignRenderCommandPayload, DesignRenderResult, EvidenceRef, GitCommandPayload,
    GitConflictInfo, GitResult, HeartbeatRequest, HeartbeatResponse, KnowledgeCitation,
    LeaseExtendRequest, LeaseExtendResponse, MergeRunPayload, MergeRunResult, OpencodeCapability,
    OpencodeCommandPayload, OpencodeInvocation, OpencodeResult, ProjectRepoContext,
    PromptCitationScope, PromptPayload, RegisterRequest, RegisterResponse, ReviewerOutcome,
    ReviewerTemplate, RunTaskAttachment, RunTaskFailure, RunTaskFeedback, RunTaskLimits,
    RunTaskPayload, RunTaskProject, RunTaskResult, RunTaskTask, ToolchainInfo, VerifyEvidence,
    WORKER_PROTOCOL_VERSION, WorkerArtifactRef, WorkerCapabilities, WorkerCapacity,
    WorkerEventBatchRequest, WorkerEventBatchResponse, WorkerLoad, WorkerPage, WorkerRunEvent,
    WorkerRunEventType, WorkerUpdateCommandPayload, WorkerUpdateResult, WorkerView, WorktreeSpec,
};

/// Base URL for stable schema `$id` values.
pub const SCHEMA_ID_BASE: &str = "https://contracts.atrium.local/schemas/v1/";
/// JSON Schema meta-schema URI used by exported protocol schemas.
pub const JSON_SCHEMA_DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

const OPENAPI_VERSION: &str = "3.1.0";
const CONTRACT_VERSION: &str = "1.0.0";

/// Returns all exported schema artifacts `(file_name, deterministic_pretty_json)` sorted by file
/// name, exactly matching the committed files in `docs/api/`.
#[must_use]
pub fn export_all() -> Vec<(&'static str, String)> {
    let mut artifacts = vec![
        ("capture.v1.schema.json", export_capture_schema()),
        ("errors.schema.json", export_errors_schema()),
        ("events.schema.json", export_events_schema()),
        ("openapi.json", export_openapi()),
        ("renderer-protocol.v1.schema.json", export_renderer_schema()),
        ("worker-protocol.v1.schema.json", export_worker_schema()),
    ];
    artifacts.sort_by(|left, right| left.0.cmp(right.0));
    artifacts
}

/// Exports `docs/api/errors.schema.json`.
#[must_use]
pub fn export_errors_schema() -> String {
    let mut generator = draft_generator();
    let mut root = root_schema::<ApiErrorEnvelope>(&mut generator);
    insert_metadata(
        &mut root,
        "errors.schema.json",
        "Atrium error envelope and validation issue schema",
    );
    let codes: Vec<Value> = ErrorCode::KNOWN
        .iter()
        .map(|code| {
            json!({
                "code": code.as_str(),
                "http_status": code.known_http_status(),
                "retryable": code.default_retryable(),
            })
        })
        .collect();
    if let Some(object) = root.as_object_mut() {
        object.insert("x-atrium-error-codes".to_owned(), Value::Array(codes));
        object.insert("x-atrium-open-enum".to_owned(), Value::Bool(true));
    }
    pretty(&root)
}

/// Exports `docs/api/events.schema.json`.
#[must_use]
pub fn export_events_schema() -> String {
    let mut generator = draft_generator();
    register_event_payload_types(&mut generator);
    let mut root = root_schema::<RawEventEnvelope>(&mut generator);
    insert_metadata(
        &mut root,
        "events.schema.json",
        "Atrium realtime event envelope, payloads and event type catalog",
    );
    let catalog: Vec<Value> = EVENT_CATALOG
        .iter()
        .map(|entry| {
            json!({
                "type": entry.event_type.as_str(),
                "version": entry.version,
                "payload_schema": entry.payload_schema,
                "payload_ref": format!("#/$defs/{}", entry.payload_schema),
            })
        })
        .collect();
    if let Some(object) = root.as_object_mut() {
        object.insert(
            "title".to_owned(),
            Value::String("EventEnvelope".to_owned()),
        );
        object.insert("x-atrium-event-catalog".to_owned(), Value::Array(catalog));
    }
    pretty(&root)
}

/// Exports `docs/api/worker-protocol.v1.schema.json`.
#[must_use]
pub fn export_worker_schema() -> String {
    let mut generator = draft_generator();
    let roots = vec![
        register_type::<RegisterRequest>(&mut generator),
        register_type::<RegisterResponse>(&mut generator),
        register_type::<HeartbeatRequest>(&mut generator),
        register_type::<HeartbeatResponse>(&mut generator),
        register_type::<ClaimRequest>(&mut generator),
        register_type::<ClaimResponse>(&mut generator),
        // Direct-only checkout and update claims both accept {worker_id}.
        // Group the overlapping envelopes into one alternative.
        json!({"anyOf":[
            register_type::<crate::updates::WorkerCheckoutSyncClaimRequest>(&mut generator),
            register_type::<crate::updates::WorkerUpdateClaimRequest>(&mut generator)
        ]}),
        register_type::<crate::updates::WorkerUpdateJobResponse>(&mut generator),
        register_type::<crate::updates::WorkerUpdateStateReport>(&mut generator),
        register_type::<crate::updates::WorkerUpdateStateResponse>(&mut generator),
        register_type::<crate::updates::WorkerCheckoutSyncClaimResponse>(&mut generator),
        register_type::<crate::updates::WorkerCheckoutSyncResultRequest>(&mut generator),
        register_type::<crate::updates::WorkerCheckoutSyncResultResponse>(&mut generator),
        register_type::<crate::capture_chat::Claim>(&mut generator),
        register_type::<crate::capture_chat::Job>(&mut generator),
        register_type::<crate::capture_chat::Completion>(&mut generator),
        register_type::<CommandEnvelope>(&mut generator),
        register_type::<LeaseExtendRequest>(&mut generator),
        register_type::<LeaseExtendResponse>(&mut generator),
        register_type::<CommandResultRequest>(&mut generator),
        register_type::<CommandResultResponse>(&mut generator),
        register_type::<WorkerEventBatchRequest>(&mut generator),
        register_type::<WorkerEventBatchResponse>(&mut generator),
        register_type::<WorkerView>(&mut generator),
        register_type::<ApiErrorEnvelope>(&mut generator),
        register_type::<RenderManifest>(&mut generator),
        register_type::<RenderLimits>(&mut generator),
        register_type::<RenderVariantRequest>(&mut generator),
        register_type::<RendererRegistration>(&mut generator),
    ];
    // Register nested payload/result types explicitly so every one appears in `$defs`.
    register_worker_nested(&mut generator);
    let definitions = take_definitions(&mut generator);
    let command_kinds: Vec<&str> = CommandKind::ALL.iter().map(|kind| kind.as_str()).collect();
    let mut document = json!({
        "$schema": JSON_SCHEMA_DIALECT,
        "title": "WorkerProtocolV1",
        "$id": format!("{SCHEMA_ID_BASE}worker-protocol.v1.schema.json"),
        "description": "Atrium worker protocol v1 envelopes, commands, results and event batches.",
        "oneOf": roots,
        "$defs": definitions,
        "x-atrium-protocol-version": WORKER_PROTOCOL_VERSION,
        "x-atrium-command-kinds": command_kinds,
    });
    canonicalize(&mut document);
    pretty(&document)
}

/// Exports `docs/api/renderer-protocol.v1.schema.json`.
#[must_use]
pub fn export_renderer_schema() -> String {
    let mut generator = draft_generator();
    let roots = vec![
        register_type::<RenderRequest>(&mut generator),
        register_type::<AdapterMessage>(&mut generator),
        register_type::<RenderManifest>(&mut generator),
        register_type::<RendererError>(&mut generator),
        register_type::<RendererRegistration>(&mut generator),
    ];
    let _ = register_type::<AdapterLogMessage>(&mut generator);
    let _ = register_type::<AdapterProgressMessage>(&mut generator);
    let _ = register_type::<AdapterDescriptor>(&mut generator);
    let _ = register_type::<RenderVariantManifest>(&mut generator);
    let _ = register_type::<RenderArtifact>(&mut generator);
    let _ = register_type::<RenderProject>(&mut generator);
    let _ = register_type::<RenderLimits>(&mut generator);
    let _ = register_type::<RenderVariantRequest>(&mut generator);
    let _ = register_type::<Viewport>(&mut generator);
    let _ = register_type::<RendererErrorCode>(&mut generator);
    let definitions = take_definitions(&mut generator);
    let mut document = json!({
        "$schema": JSON_SCHEMA_DIALECT,
        "title": "RendererProtocolV1",
        "$id": format!("{SCHEMA_ID_BASE}renderer-protocol.v1.schema.json"),
        "description": "Atrium renderer adapter protocol v1 NDJSON request/response/manifest DTOs.",
        "oneOf": roots,
        "$defs": definitions,
        "x-atrium-protocol-version": crate::renderer::RENDERER_PROTOCOL_VERSION,
        "x-atrium-manifest-version": crate::renderer::MANIFEST_VERSION,
    });
    canonicalize(&mut document);
    pretty(&document)
}

/// Exports `docs/api/capture.v1.schema.json`.
#[must_use]
pub fn export_capture_schema() -> String {
    let mut generator = draft_generator();
    register_type::<Annotation>(&mut generator);
    register_type::<AnnotationShape>(&mut generator);
    register_type::<AnnotationStyle>(&mut generator);
    register_type::<AnnotationTime>(&mut generator);
    register_type::<Point>(&mut generator);
    register_type::<CaptureViewport>(&mut generator);
    register_type::<CaptureMedia>(&mut generator);
    register_type::<RoundArtifact>(&mut generator);
    register_type::<VisualRound>(&mut generator);
    register_type::<TraceDocument>(&mut generator);
    register_type::<TraceConsoleEntry>(&mut generator);
    register_type::<TraceNetworkEntry>(&mut generator);
    register_type::<TraceActionEntry>(&mut generator);
    let mut root = root_schema::<VisualCapture>(&mut generator);
    insert_metadata(
        &mut root,
        "capture.v1.schema.json",
        "Atrium visual capture, annotation, video timecode and visual round schema v1",
    );
    if let Some(object) = root.as_object_mut() {
        object.insert(
            "x-atrium-schema-version".to_owned(),
            Value::from(crate::capture::CAPTURE_SCHEMA_VERSION),
        );
    }
    pretty(&root)
}

/// Exports `docs/api/openapi.json` (`OpenAPI` 3.1 document for the v1 HTTP API).
#[must_use]
pub fn export_openapi() -> String {
    let mut doc = OpenApiDoc::new();
    build_openapi_paths(&mut doc);
    let api_error_ref = doc.schemas.reference::<ApiErrorEnvelope>();
    let definitions = doc.schemas.definitions();
    let mut document = json!({
        "openapi": OPENAPI_VERSION,
        "info": {
            "title": "Atrium API",
            "version": CONTRACT_VERSION,
            "description": "Self-hosted Atrium v1 HTTP API. Errors use ApiErrorEnvelope. Pagination, revision checks and idempotency support depend on the operation.",
        },
        "jsonSchemaDialect": JSON_SCHEMA_DIALECT,
        "paths": doc.paths,
        "components": {
            "schemas": definitions,
            "responses": {
                "ApiError": {
                    "description": "Typed error envelope.",
                    "content": {
                        "application/json": {
                            "schema": api_error_ref,
                        }
                    }
                }
            },
            "securitySchemes": {
                "sessionCookie": {
                    "type": "apiKey",
                    "in": "cookie",
                    "name": crate::common::COOKIE_SESSION,
                    "description": "Opaque session cookie; unsafe methods require X-CSRF-Token and the atrium_csrf cookie."
                },
                "bearerPat": {
                    "type": "http",
                    "scheme": "bearer",
                    "bearerFormat": "atrium_pat",
                    "description": "Personal access token scoped to projects and scopes."
                },
                "bearerAgentToken": {
                    "type": "http",
                    "scheme": "bearer",
                    "bearerFormat": "atrium_agt",
                    "description": "Agent token restricted to /api/v1/worker/* routes."
                }
            }
        }
    });
    canonicalize(&mut document);
    pretty(&document)
}

/// Writes all exported artifacts to `docs/api/` under the workspace root directory.
///
/// This helper is used by the `export_contracts` example; library consumers normally use
/// [`export_all`].
///
/// # Errors
///
/// Returns an I/O error if a directory or file cannot be written.
pub fn write_all_to(docs_api_dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(docs_api_dir)?;
    for (file_name, content) in export_all() {
        std::fs::write(docs_api_dir.join(file_name), content)?;
    }
    Ok(())
}

fn draft_generator() -> SchemaGenerator {
    SchemaSettings::draft2020_12().into_generator()
}

fn root_schema<T: ?Sized + JsonSchema>(generator: &mut SchemaGenerator) -> Value {
    let mut value = generator.root_schema_for::<T>().to_value();
    canonicalize(&mut value);
    value
}

fn register_type<T: ?Sized + JsonSchema>(generator: &mut SchemaGenerator) -> Value {
    let mut value = generator.subschema_for::<T>().to_value();
    canonicalize(&mut value);
    value
}

fn take_definitions(generator: &mut SchemaGenerator) -> Map<String, Value> {
    let mut definitions = generator.take_definitions(true);
    for schema in definitions.values_mut() {
        canonicalize(schema);
    }
    definitions
}

fn insert_metadata(root: &mut Value, file_name: &str, description: &str) {
    if let Some(object) = root.as_object_mut() {
        object.insert(
            "$schema".to_owned(),
            Value::String(JSON_SCHEMA_DIALECT.to_owned()),
        );
        object.insert(
            "$id".to_owned(),
            Value::String(format!("{SCHEMA_ID_BASE}{file_name}")),
        );
        object.insert(
            "description".to_owned(),
            Value::String(description.to_owned()),
        );
    }
}

fn canonicalize(value: &mut Value) {
    match value {
        Value::Object(map) => {
            let keys: Vec<String> = map.keys().cloned().collect();
            let mut sorted = Map::new();
            for key in keys {
                if let Some(mut child) = map.remove(&key) {
                    canonicalize(&mut child);
                    if key == "required" {
                        sort_string_array(&mut child);
                    }
                    sorted.insert(key, child);
                }
            }
            *map = sorted;
        }
        Value::Array(items) => {
            for item in items {
                canonicalize(item);
            }
        }
        _ => {}
    }
}

fn sort_string_array(value: &mut Value) {
    if let Value::Array(items) = value
        && items.iter().all(Value::is_string)
    {
        items.sort_by(|left, right| left.as_str().cmp(&right.as_str()));
    }
}

fn pretty(value: &Value) -> String {
    let mut output = serde_json::to_string_pretty(value).unwrap_or_default();
    output.push('\n');
    output
}

fn register_event_payload_types(generator: &mut SchemaGenerator) {
    let _ = register_type::<StreamResetPayload>(generator);
    let _ = register_type::<StreamResetReason>(generator);
    let _ = register_type::<ProjectEventPayload>(generator);
    let _ = register_type::<MembershipEventPayload>(generator);
    let _ = register_type::<TokenEventPayload>(generator);
    let _ = register_type::<TaskCreatedPayload>(generator);
    let _ = register_type::<TaskDeletedPayload>(generator);
    let _ = register_type::<TaskUpdatedPayload>(generator);
    let _ = register_type::<TaskStatusChangedPayload>(generator);
    let _ = register_type::<RunCreatedPayload>(generator);
    let _ = register_type::<RunStatusChangedPayload>(generator);
    let _ = register_type::<RunEventPayload>(generator);
    let _ = register_type::<ReviewDecisionPayload>(generator);
    let _ = register_type::<WorkerEventPayload>(generator);
    let _ = register_type::<ArtifactCreatedPayload>(generator);
    let _ = register_type::<LoopUpdatedPayload>(generator);
    let _ = register_type::<CaptureEventPayload>(generator);
    let _ = register_type::<CaptureEvidencePayload>(generator);
    let _ = register_type::<RoundCreatedPayload>(generator);
    let _ = register_type::<DesignStudyEventPayload>(generator);
    let _ = register_type::<DesignGenerationJobEventPayload>(generator);
    let _ = register_type::<DesignVariantReadyPayload>(generator);
    let _ = register_type::<DesignDecisionEventPayload>(generator);
    let _ = register_type::<DesignHandoffEventPayload>(generator);
    let _ = register_type::<KnowledgeProposedPayload>(generator);
    let _ = register_type::<KnowledgeActivatedPayload>(generator);
    let _ = register_type::<KnowledgeSupersededPayload>(generator);
    let _ = register_type::<BudgetUpdatedPayload>(generator);
    let _ = register_type::<BudgetExhaustedPayload>(generator);
    let _ = register_type::<BudgetBoostExpiredPayload>(generator);
    let _ = register_type::<BudgetWaitStartedPayload>(generator);
    let _ = register_type::<BudgetWaitClearedPayload>(generator);
    let _ = register_type::<BudgetBoostGrantedPayload>(generator);
    let _ = register_type::<BudgetBoostRevokedPayload>(generator);
    let _ = register_type::<BudgetSpendRecordedPayload>(generator);
    let _ = register_type::<TaskFeedbackUpdatedEventPayload>(generator);
    let _ = register_type::<TaskUnblockedEventPayload>(generator);
    let _ = register_type::<TaskSplitEventPayload>(generator);
    let _ = register_type::<AuditCreatedPayload>(generator);
    let _ = register_type::<AuditReportCreatedPayload>(generator);
    let _ = register_type::<AuditRemediationCreatedPayload>(generator);
    let _ = register_type::<AuditFindingDismissedPayload>(generator);
    let _ = register_type::<AuditFindingRestoredPayload>(generator);
    let _ = register_type::<AuditRequestCreatedPayload>(generator);
    let _ = register_type::<OpsEventPayload>(generator);
    let _ = register_type::<EnvironmentEventPayload>(generator);
    let _ = register_type::<EnvironmentDeploymentEventPayload>(generator);
    let _ = register_type::<crate::environments::PushObservationEventPayload>(generator);
    let _ = register_type::<EnvironmentCandidateEventPayload>(generator);
    let _ = register_type::<EventResource>(generator);
    let _ = register_type::<EventEnvelope<serde_json::Value>>(generator);
}

fn register_worker_nested(generator: &mut SchemaGenerator) {
    let _ = register_type::<CommandKind>(generator);
    let _ = register_type::<CommandPayload>(generator);
    let _ = register_type::<RunTaskPayload>(generator);
    let _ = register_type::<RunTaskAttachment>(generator);
    let _ = register_type::<OrchestratorPlanPayload>(generator);
    let _ = register_type::<OrchestratorTaskDraft>(generator);
    let _ = register_type::<RunTaskTask>(generator);
    let _ = register_type::<RunTaskProject>(generator);
    let _ = register_type::<ReviewerTemplate>(generator);
    let _ = register_type::<KnowledgeCitation>(generator);
    let _ = register_type::<PromptCitationScope>(generator);
    let _ = register_type::<RunTaskFeedback>(generator);
    let _ = register_type::<RunTaskLimits>(generator);
    let _ = register_type::<MergeRunPayload>(generator);
    let _ = register_type::<ProjectRepoContext>(generator);
    let _ = register_type::<RunTaskResult>(generator);
    let _ = register_type::<CommitSummary>(generator);
    let _ = register_type::<VerifyEvidence>(generator);
    let _ = register_type::<AgentRunStats>(generator);
    let _ = register_type::<ReviewerOutcome>(generator);
    let _ = register_type::<RunTaskFailure>(generator);
    let _ = register_type::<MergeRunResult>(generator);
    let _ = register_type::<OpencodeCommandPayload>(generator);
    let _ = register_type::<CommandCommandPayload>(generator);
    let _ = register_type::<GitCommandPayload>(generator);
    let _ = register_type::<DesignRenderCommandPayload>(generator);
    let _ = register_type::<DesignGenerateCommandPayload>(generator);
    let _ = register_type::<WorkerUpdateCommandPayload>(generator);
    let _ = register_type::<PromptPayload>(generator);
    let _ = register_type::<WorktreeSpec>(generator);
    let _ = register_type::<OpencodeInvocation>(generator);
    let _ = register_type::<CommandBudget>(generator);
    let _ = register_type::<EvidenceRef>(generator);
    let _ = register_type::<CommandResultPayload>(generator);
    let _ = register_type::<OpencodeResult>(generator);
    let _ = register_type::<CommandResult>(generator);
    let _ = register_type::<GitResult>(generator);
    let _ = register_type::<DesignRenderResult>(generator);
    let _ = register_type::<DesignGenerateResult>(generator);
    let _ = register_type::<WorkerUpdateResult>(generator);
    let _ = register_type::<CommandError>(generator);
    let _ = register_type::<WorkerArtifactRef>(generator);
    let _ = register_type::<WorkerCapabilities>(generator);
    let _ = register_type::<WorkerCapacity>(generator);
    let _ = register_type::<ToolchainInfo>(generator);
    let _ = register_type::<OpencodeCapability>(generator);
    let _ = register_type::<WorkerRunEvent>(generator);
    let _ = register_type::<WorkerRunEventType>(generator);
    let _ = register_type::<ActiveLease>(generator);
    let _ = register_type::<WorkerLoad>(generator);
    let _ = register_type::<CommandOutputRef>(generator);
    let _ = register_type::<GitConflictInfo>(generator);
    let _ = register_type::<AdapterVersionInfo>(generator);
    let _ = register_type::<TokenUsage>(generator);
    let _ = register_type::<Metadata>(generator);
    let _ = register_type::<RequestId>(generator);
    let _ = register_type::<ApiErrorEnvelope>(generator);
    let _ = register_type::<ApiErrorBody>(generator);
    let _ = register_type::<ErrorDetails>(generator);
    let _ = register_type::<ValidationIssue>(generator);
    let _ = register_type::<ValidationLocation>(generator);
}

struct OpenApiSchemas {
    generator: SchemaGenerator,
}

impl OpenApiSchemas {
    fn new() -> Self {
        let mut settings = SchemaSettings::draft2020_12();
        settings.definitions_path = "/components/schemas".into();
        settings.meta_schema = None;
        Self {
            generator: SchemaGenerator::new(settings),
        }
    }

    fn reference<T: ?Sized + JsonSchema>(&mut self) -> Value {
        register_type::<T>(&mut self.generator)
    }

    fn definitions(&mut self) -> Map<String, Value> {
        take_definitions(&mut self.generator)
    }
}

struct OpenApiDoc {
    schemas: OpenApiSchemas,
    paths: Map<String, Value>,
}

impl OpenApiDoc {
    fn new() -> Self {
        Self {
            schemas: OpenApiSchemas::new(),
            paths: Map::new(),
        }
    }

    fn insert(&mut self, method: &str, path: &str, operation: Value) {
        let entry = self
            .paths
            .entry(path.to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(map) = entry.as_object_mut() {
            map.insert(method.to_owned(), operation);
        }
    }

    fn add_get<Resp: ?Sized + JsonSchema>(
        &mut self,
        path: &str,
        operation_id: &str,
        tag: &str,
        summary: &str,
        query_params: &[(&str, Value)],
    ) {
        let schema = self.schemas.reference::<Resp>();
        let operation = build_operation(
            path,
            operation_id,
            tag,
            summary,
            None,
            None,
            "200",
            Some(("application/json", schema)),
            query_params,
        );
        self.insert("get", path, operation);
    }

    fn add_delete<Resp: ?Sized + JsonSchema>(
        &mut self,
        path: &str,
        operation_id: &str,
        tag: &str,
        summary: &str,
    ) {
        let schema = self.schemas.reference::<Resp>();
        let operation = build_operation(
            path,
            operation_id,
            tag,
            summary,
            None,
            None,
            "200",
            Some(("application/json", schema)),
            &[],
        );
        self.insert("delete", path, operation);
    }

    fn add_delete_no_content(&mut self, path: &str, operation_id: &str, tag: &str, summary: &str) {
        let operation = build_operation(
            path,
            operation_id,
            tag,
            summary,
            None,
            None,
            "204",
            None,
            &[],
        );
        self.insert("delete", path, operation);
    }

    fn add_post<Req: ?Sized + JsonSchema, Resp: ?Sized + JsonSchema>(
        &mut self,
        path: &str,
        operation_id: &str,
        tag: &str,
        summary: &str,
        success_status: &str,
    ) {
        let request = self.schemas.reference::<Req>();
        let response = self.schemas.reference::<Resp>();
        let operation = build_operation(
            path,
            operation_id,
            tag,
            summary,
            Some(request),
            None,
            success_status,
            Some(("application/json", response)),
            &[],
        );
        self.insert("post", path, operation);
    }

    fn add_patch<Req: ?Sized + JsonSchema, Resp: ?Sized + JsonSchema>(
        &mut self,
        path: &str,
        operation_id: &str,
        tag: &str,
        summary: &str,
    ) {
        let request = self.schemas.reference::<Req>();
        let response = self.schemas.reference::<Resp>();
        let operation = build_operation(
            path,
            operation_id,
            tag,
            summary,
            Some(request),
            None,
            "200",
            Some(("application/json", response)),
            &[],
        );
        self.insert("patch", path, operation);
    }

    fn add_put<Req: ?Sized + JsonSchema, Resp: ?Sized + JsonSchema>(
        &mut self,
        path: &str,
        operation_id: &str,
        tag: &str,
        summary: &str,
    ) {
        let request = self.schemas.reference::<Req>();
        let response = self.schemas.reference::<Resp>();
        let operation = build_operation(
            path,
            operation_id,
            tag,
            summary,
            Some(request),
            None,
            "200",
            Some(("application/json", response)),
            &[],
        );
        self.insert("put", path, operation);
    }
}

#[allow(clippy::too_many_arguments)]
fn build_operation(
    path: &str,
    operation_id: &str,
    tag: &str,
    summary: &str,
    request: Option<Value>,
    request_media_type: Option<&str>,
    success_status: &str,
    success_content: Option<(&str, Value)>,
    query_params: &[(&str, Value)],
) -> Value {
    let mut parameters = Vec::new();
    for segment in path.split('/') {
        if let Some(name) = segment
            .strip_prefix('{')
            .and_then(|value| value.strip_suffix('}'))
        {
            parameters.push(json!({
                "name": name,
                "in": "path",
                "required": true,
                "schema": {"type": "string"}
            }));
        }
    }
    for (name, schema) in query_params {
        parameters.push(json!({
            "name": name,
            "in": "query",
            "required": false,
            "schema": schema,
        }));
    }
    let mut operation = json!({
        "operationId": operation_id,
        "tags": [tag],
        "summary": summary,
    });
    if matches!(tag, "design" | "environments") {
        operation["security"] = json!([{"sessionCookie":[]},{"bearerPat":[]}]);
    }
    if !parameters.is_empty()
        && let Some(object) = operation.as_object_mut()
    {
        object.insert("parameters".to_owned(), Value::Array(parameters));
    }
    if let Some(request_schema) = request
        && let Some(object) = operation.as_object_mut()
    {
        let media_type = request_media_type.unwrap_or("application/json");
        object.insert(
            "requestBody".to_owned(),
            json!({
                "required": true,
                "content": {
                    media_type: {
                        "schema": request_schema,
                    }
                }
            }),
        );
    }
    let success_response = match success_content {
        Some((media_type, schema)) => json!({
            "description": "Success",
            "content": {
                media_type: {
                    "schema": schema,
                }
            }
        }),
        None => json!({"description": "Success"}),
    };
    let mut responses = Map::new();
    responses.insert(success_status.to_owned(), success_response);
    responses.insert(
        "default".to_owned(),
        json!({"$ref": "#/components/responses/ApiError"}),
    );
    if let Some(object) = operation.as_object_mut() {
        object.insert("responses".to_owned(), Value::Object(responses));
    }
    operation
}

fn revisioned(operation: &mut Value) {
    if let Some(params) = operation["parameters"].as_array_mut() {
        params.push(json!({
            "in": "header", "name": crate::common::HEADER_IF_MATCH, "required": false,
            "description": "Use the displayed resource revision. A stale revision returns 409 revision_conflict.",
            "schema": {"type": "string", "example": "W/\"5\""}
        }));
    }
}

fn pagination_params() -> Vec<(&'static str, Value)> {
    vec![
        (
            "limit",
            json!({"type": "integer", "minimum": 1, "maximum": crate::common::MAX_PAGE_LIMIT, "default": crate::common::DEFAULT_PAGE_LIMIT}),
        ),
        ("cursor", json!({"type": "string"})),
    ]
}

fn json_body_limit(op: &mut Value, bytes: usize) {
    op["requestBody"]["x-atrium-max-bytes"] = json!(bytes);
    op["requestBody"]["description"] = json!(format!(
        "UTF-8 JSON, at most {bytes} bytes including escaping and whitespace."
    ));
    op["responses"]["413"] = json!({"$ref":"#/components/responses/ApiError"});
}

fn task_submission_paths(doc: &mut OpenApiDoc) {
    use crate::tasks::{
        GoalIntakeRequest, GoalIntakeResponse, MAX_INTAKE_JSON_BODY_BYTES, MAX_TASK_JSON_BODY_BYTES,
    };

    let tasks = "/api/v1/projects/{project_id}/tasks";
    let intake = "/api/v1/projects/{project_id}/intake";
    doc.add_post::<CreateTaskRequest, TaskView>(
        tasks,
        "tasks_create",
        "tasks",
        "Create a task",
        "200",
    );
    doc.add_post::<GoalIntakeRequest, GoalIntakeResponse>(
        intake,
        "create_goal_intake",
        "tasks",
        "Submit a goal and its attachments for approval or queueing",
        "201",
    );
    for (path, status, lookup_id, bytes, policy) in [
        (
            tasks,
            "200",
            "tasks_replay",
            MAX_TASK_JSON_BODY_BYTES,
            "Requires task:write. The new task stays in the backlog.",
        ),
        (
            intake,
            "201",
            "goal_intake_replay",
            MAX_INTAKE_JSON_BODY_BYTES,
            "Requires task:write and task:queue. Attach at most 5 files \
            (5 MiB each, 10 MiB total after base64 decoding). A pending approver keeps \
            the task in the backlog.",
        ),
    ] {
        let op = &mut doc.paths[path]["post"];
        json_body_limit(op, bytes);
        op["security"] = json!([{"sessionCookie":[]},{"bearerPat":[]}]);
        op["parameters"][0]["schema"]["format"] = json!("uuid");
        op["parameters"]
            .as_array_mut()
            .expect("project path parameter")
            .push(json!({
                "name":"Idempotency-Key","in":"header","required":false,
                "description":"Supply once, with visible ASCII characters excluding comma.",
                "schema":{"type":"string","minLength":1,"maxLength":200,"pattern":"^[!-+\\--~]+$"}
            }));
        let description = format!(
            "{policy} Sessions require CSRF protection. A writable PAT with a team allowlist \
             must supply an allowed team_id; omission or an excluded team returns 404. \
             For other callers omission uses the project default team. A receipt is valid for \
             24 hours per account, project, operation and key. An exact replay requires current \
             access and available evidence and returns the original response and ETag. \
             Changing the payload under the same key returns 409 idempotency_conflict."
        );
        op["description"] = json!(format!(
            "{description} Without a key, or after expiry, each successful POST creates a new task. \
             New submissions require an active custom role in the target team or shared across \
             the project. Unavailable custom roles return 422 validation_failed at /role_key \
             (invalid_reference). Built-in roles retain their defaults. Exact replays do not \
             revalidate role availability."
        ));
        op["responses"][status]["headers"]["ETag"] = json!({
            "description":"Revision of the submitted task.",
            "schema":{"type":"string","example":"W/\"1\""}
        });
        op["responses"][status]["headers"]["X-Atrium-Idempotent-Replay"] = json!({
            "description":"True on an exact replay.","schema":{"type":"boolean"}
        });
        for code in ["400", "401", "403", "404", "409", "415", "422"] {
            op["responses"][code] = json!({"$ref":"#/components/responses/ApiError"});
        }
        let mut lookup = op.clone();
        lookup["operationId"] = json!(lookup_id);
        lookup["summary"] = json!("Check a previous submission");
        lookup["description"] = json!(format!(
            "Send the original JSON and Idempotency-Key. This lookup never creates or queues work. \
             Missing key: 422. Absent or expired receipt: 404. {description}"
        ));
        lookup["parameters"][1]["required"] = json!(true);
        doc.insert("post", &format!("{path}/replay"), lookup);
    }
}

fn team_and_metrics_paths(doc: &mut OpenApiDoc) {
    use crate::metrics::{MAX_METRICS_BUCKETS, ProjectMetricsResponse, ProjectMetricsView};

    let teams = "/api/v1/projects/{project_id}/teams";
    let metrics = "/api/v1/projects/{project_id}/metrics";
    let uuid = json!({
        "type":"string", "format":"uuid",
        "pattern":"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$"
    });
    doc.add_get::<crate::teams::TeamPage>(
        teams,
        "list_project_teams",
        "teams",
        "List visible project teams, including archived teams",
        &pagination_params(),
    );
    let timestamp = json!({
        "type":"string", "format":"date-time", "pattern":crate::time::TIMESTAMP_PATTERN
    });
    // Flattening the snapshot into the HTTP response would otherwise hide the base schema.
    let _ = doc.schemas.reference::<ProjectMetricsView>();
    doc.add_get::<ProjectMetricsResponse>(
        metrics,
        "get_project_metrics",
        "metrics",
        "Read project or team metrics with a per-role breakdown",
        &[
            ("from", timestamp.clone()),
            ("to", timestamp),
            (
                "bucket",
                json!({"type":"string","enum":["hour","day"],"default":"hour"}),
            ),
            ("team_id", uuid.clone()),
            (
                "role_key",
                json!({"type":"string","minLength":1,"maxLength":64,"pattern":r"\S"}),
            ),
        ],
    );
    for (path, details) in [
        (teams, "PAT scope: project:read. The team allowlist applies before pagination. \
            Teams are ordered by created_at then id, both descending. When has_more is true, \
            pass next_cursor as cursor for this project's next page. Otherwise next_cursor is omitted. \
            A malformed or mismatched cursor returns 400 invalid_cursor. A limit that cannot be parsed \
            as u32 returns 400 malformed_request; an out-of-range u32 returns 422 validation_failed.".to_owned()),
        (metrics, format!("PAT scope: project:read or run:read. A PAT with a team allowlist must \
            specify an allowed team_id; omission or a team outside the allowlist returns 404. \
            Otherwise omitting team_id selects the whole project. A malformed team_id returns 400 \
            malformed_request. The UTC window [from, to) must have from < to and intersect at most \
            {MAX_METRICS_BUCKETS} buckets. The default to is the next UTC bucket boundary; from defaults \
            to 24 hours or 7 days before to for hour or day respectively. Timestamps require millisecond \
            precision and Z. The server trims timestamps, bucket and role_key. The trimmed role_key \
            (1–64 characters) filters only role_metrics by exact match and is echoed as role_filter \
            only when supplied. Invalid timestamps, window, bucket or role_key return 422 validation_failed.")),
    ] {
        let op = &mut doc.paths[path]["get"];
        op["parameters"][0]["schema"] = uuid.clone();
        op["security"] = json!([{"sessionCookie":[]},{"bearerPat":[]}]);
        op["description"] = json!(format!(
            "Requires project access via session or PAT (read-only allowed). Project allowlist \
             restrictions apply; missing or inaccessible projects return 404. Agent tokens and \
             insufficient scopes return 403. Unknown or repeated parameters return 400 malformed_request. \
             {details}"
        ));
        for code in ["400", "401", "403", "404", "422"] {
            op["responses"][code] = json!({"$ref":"#/components/responses/ApiError"});
        }
    }
}

fn migration_paths(doc: &mut OpenApiDoc) {
    use crate::migration::{export::ProjectExport, import::ImportReport};

    let project = "/api/v1/ops/exports/projects/{project_id}";
    let artifact = "/api/v1/ops/exports/projects/{project_id}/artifacts/{artifact_id}";
    let imports = "/api/v1/ops/imports";
    let access = "Requires a global owner or admin using a session or an unrestricted writable PAT with ops:admin or ops:action (no project or team restrictions).";
    doc.add_get::<ProjectExport>(
        project,
        "ops_export_project",
        "ops",
        "Export a project manifest and JSON Lines files",
        &[],
    );
    doc.insert(
        "get",
        artifact,
        build_operation(
            artifact,
            "ops_export_artifact",
            "ops",
            "Download verified artifact bytes listed in a project export",
            None,
            None,
            "200",
            Some((
                "application/octet-stream",
                json!({"type":"string","format":"binary"}),
            )),
            &[],
        ),
    );
    for path in [project, artifact] {
        let op = &mut doc.paths[path]["get"];
        op["security"] = json!([{"sessionCookie":[]},{"bearerPat":[]}]);
        op["description"] = json!(format!("{access} Send no query parameters."));
        for param in op["parameters"].as_array_mut().expect("export path IDs") {
            param["schema"]["format"] = json!("uuid");
        }
        op["responses"]["200"]["headers"]["Cache-Control"] =
            json!({"schema":{"type":"string","const":"no-store"}});
    }
    let headers = &mut doc.paths[artifact]["get"]["responses"]["200"]["headers"];
    headers["Content-Disposition"] = json!({"schema":{"type":"string","const":"attachment"}});
    headers["X-Content-Type-Options"] = json!({"schema":{"type":"string","const":"nosniff"}});

    let file = json!({"type":"string","format":"binary","description":"Exact converter JSON bytes, up to 8 MiB."});
    let body = json!({
        "type":"object",
        "description":"Send parts once, in order: mode, plan_sha256 (required for commit, optional for dry_run), import-plan.json, import-payload.json, artifact-manifest.json, then one blob-<lowercase SHA-256 hex> part per distinct manifest blob. Preserve original bytes including final newlines. Media limit: 64 MiB total; request limit: 89 MiB.",
        "required":["mode","import-plan.json","import-payload.json","artifact-manifest.json"],
        "properties":{
            "mode":{"type":"string","enum":["dry_run","commit"]},
            "plan_sha256":{"type":"string","pattern":"^sha256:[0-9a-f]{64}$","description":"Digest of the reviewed import-plan.json bytes returned by dry_run."},
            "import-plan.json":file,
            "import-payload.json":file,
            "artifact-manifest.json":file
        },
        "if":{"properties":{"mode":{"const":"commit"}}},
        "then":{"required":["plan_sha256"]},
        "patternProperties":{"^blob-[0-9a-f]{64}$":{"type":"string","format":"binary"}},
        "additionalProperties":false
    });
    let mut import = build_operation(
        imports,
        "ops_import_history",
        "ops",
        "Validate or commit a normalized legacy history bundle",
        Some(body),
        Some("multipart/form-data"),
        "200",
        Some(("application/json", doc.schemas.reference::<ImportReport>())),
        &[],
    );
    let multipart = &mut import["requestBody"]["content"]["multipart/form-data"];
    for name in [
        "import-plan.json",
        "import-payload.json",
        "artifact-manifest.json",
    ] {
        multipart["encoding"][name] = json!({"contentType":"application/json"});
    }
    import["security"] = json!([{"sessionCookie":[]},{"bearerPat":[]}]);
    import["description"] = json!(format!(
        "{access} Sessions require X-CSRF-Token and the atrium_csrf cookie for both modes. dry_run validates without writes. Repeat commits of the same plan return a replay report."
    ));
    doc.insert("post", imports, import);
}

fn worker_update_paths(doc: &mut OpenApiDoc) {
    use crate::updates::{
        WorkerUpdateClaimRequest, WorkerUpdateJobResponse, WorkerUpdateStateReport,
        WorkerUpdateStateResponse,
    };
    let claim = "/api/v1/worker/update-jobs/claim";
    let state = "/api/v1/worker/update-jobs/{job_id}/state";
    doc.add_post::<WorkerUpdateClaimRequest, WorkerUpdateJobResponse>(
        claim,
        "update_job_claim",
        "worker",
        "Claim an active signed update after all command and checkout leases end",
        "200",
    );
    doc.paths[claim]["post"]["responses"]["204"] = json!({"description":"No eligible job"});
    doc.paths[claim]["post"]["description"] = json!(
        "A managed launcher supplies expected_job_id. An eligible job with a different id \
         returns 409 conflict without incrementing its attempt. Omit the field for an unpinned claim."
    );
    for code in ["400", "409", "422"] {
        doc.paths[claim]["post"]["responses"][code] =
            json!({"$ref":"#/components/responses/ApiError"});
    }
    doc.add_post::<WorkerUpdateStateReport, WorkerUpdateStateResponse>(
        state,
        "update_job_state",
        "worker",
        "Report a transition or repeat its committed evidence for the current delivery",
        "200",
    );
    for path in [claim, state] {
        doc.paths[path]["post"]["security"] = json!([{"bearerAgentToken":[]}]);
    }
    replay_header(doc, state);
}

fn replay_header(doc: &mut OpenApiDoc, path: &str) {
    doc.paths[path]["post"]["responses"]["200"]["headers"] = json!({
        "X-Atrium-Idempotent-Replay":{"description":"Present on an exact replay","schema":{"type":"boolean"}}
    });
}

fn ops_worker_paths(doc: &mut OpenApiDoc) {
    let workers = "/api/v1/ops/workers";
    let detail = "/api/v1/ops/workers/{worker_id}";
    doc.add_get::<crate::metrics::OpsWorkersView>(
        workers,
        "ops_worker_list",
        "ops",
        "List worker health and capacity",
        &[],
    );
    doc.add_get::<crate::ops::OpsWorkerDetailView>(
        detail,
        "ops_worker_detail",
        "ops",
        "Inspect a worker and its active update",
        &[],
    );
    let access = "Global owner or admin with a session or a PAT with ops:read or ops:admin. \
                  Read-only tokens are accepted. No query parameters.";
    for path in [workers, detail] {
        let op = &mut doc.paths[path]["get"];
        op["security"] = json!([{"sessionCookie":[]},{"bearerPat":[]}]);
        op["description"] = json!(access);
        for code in ["401", "403", "422"] {
            op["responses"][code] = json!({"$ref":"#/components/responses/ApiError"});
        }
    }
    let op = &mut doc.paths[detail]["get"];
    op["responses"]["404"] = json!({"$ref":"#/components/responses/ApiError"});
    op["description"] = json!(format!(
        "{access} Use active_update_job_id to inspect a job outside the recent update history. \
         Only an explicit update_recovery_available=true indicates the worker met the offline \
         and lease checks at as_of. This grants no permission. Abandon rechecks them under lock."
    ));
    let allow = "/api/v1/ops/actions/workers/{worker_id}/project-allowlist";
    doc.add_post::<crate::ops_actions::OpsWorkerProjectAllowRequest, crate::ops_actions::OpsWorkerProjectAllowResponse>(
        allow,
        "ops_worker_project_allowlist",
        "ops",
        "Allow one additional paused/stopped project for an existing worker without token rotation",
        "200",
    );
    let op = &mut doc.paths[allow]["post"];
    op["security"] = json!([{"sessionCookie":[]}]);
    op["description"] = json!(
        "Interactive global owner/admin cookie session with CSRF only; PATs, agent tokens and \
         ordinary accounts are denied. Requires a typed reason, explicit project and worker name \
         confirmations, Idempotency-Key replay support, and a single valid unrevoked/unexpired \
         bound agent token with no team restriction and worker:claim scope. The target project \
         must be active with a paused or stopped loop. Adds only one agent_token_projects row; \
         never starts the loop, rotates the token, or changes scopes, expiry or worker identity."
    );
    let parameters = op["parameters"]
        .as_array_mut()
        .expect("worker_id path parameter");
    parameters.push(json!({
        "name":"Idempotency-Key","in":"header","required":false,
        "schema":{"type":"string","minLength":1,"maxLength":200}
    }));
    for code in ["400", "401", "403", "404", "409", "422"] {
        op["responses"][code] = json!({"$ref":"#/components/responses/ApiError"});
    }
    replay_header(doc, allow);
}

fn signed_update_paths(doc: &mut OpenApiDoc) {
    use crate::updates::{
        AbandonUpdateRequest, ScheduleUpdateRequest, ScheduleUpdateResponse, StaleBuildSnapshot,
        UpdateJobListResponse, UpdateJobView,
    };
    worker_update_paths(doc);
    let updates = "/api/v1/ops/updates";
    let detail = "/api/v1/ops/updates/{job_id}";
    let abandon = "/api/v1/ops/updates/{job_id}/abandon";
    let builds = "/api/v1/ops/updates/stale-builds";
    let refresh = "/api/v1/ops/updates/stale-builds/refresh";
    doc.add_get::<UpdateJobListResponse>(
        updates,
        "update_job_list",
        "ops",
        "List recent signed worker updates",
        &[(
            "limit",
            json!({"type":"integer","minimum":1,"maximum":200,"default":50}),
        )],
    );
    doc.add_get::<UpdateJobView>(
        detail,
        "update_job_get",
        "ops",
        "Inspect one worker update and its recorded evidence",
        &[],
    );
    doc.add_post::<AbandonUpdateRequest, UpdateJobView>(
        abandon,
        "update_job_abandon",
        "ops",
        "Mark one interrupted update on a stopped worker as failed",
        "200",
    );
    let op = &mut doc.paths[abandon]["post"];
    op["description"] = json!(
        "Global owner or admin with session and CSRF or a writable ops:admin PAT. \
         Confirm the service is stopped and the local installation has been inspected. \
         Requires an offline worker with no fresh registration, heartbeat or live lease. \
         A changed job or repeated request returns 409. Reload the job before deciding again. \
         This releases the server update hold; it cannot restart or roll back the worker."
    );
    for code in ["400", "401", "403", "404", "409", "422"] {
        op["responses"][code] = json!({"$ref":"#/components/responses/ApiError"});
    }
    doc.add_post::<ScheduleUpdateRequest, ScheduleUpdateResponse>(
        updates,
        "update_job_schedule",
        "ops",
        "Schedule signed updates as a global owner or administrator",
        "200",
    );
    doc.paths[updates]["post"]["parameters"] = json!([{
        "name":"Idempotency-Key","in":"header","required":false,
        "schema":{"type":"string","minLength":1,"maxLength":200}
    }]);
    replay_header(doc, updates);
    doc.add_get::<StaleBuildSnapshot>(
        builds,
        "stale_builds",
        "ops",
        "Inspect worker and renderer freshness",
        &[],
    );
    let snapshot = doc.schemas.reference::<StaleBuildSnapshot>();
    doc.insert(
        "post",
        refresh,
        build_operation(
            refresh,
            "refresh_stale_builds",
            "ops",
            "Recalculate worker and renderer freshness",
            None,
            None,
            "200",
            Some(("application/json", snapshot)),
            &[],
        ),
    );
    for (path, method) in [
        (updates, "get"),
        (updates, "post"),
        (detail, "get"),
        (abandon, "post"),
        (builds, "get"),
        (refresh, "post"),
    ] {
        doc.paths[path][method]["security"] = json!([{"sessionCookie":[]},{"bearerPat":[]}]);
    }
}

fn checkout_sync_paths(doc: &mut OpenApiDoc) {
    use crate::updates::{
        CheckoutSyncJobListResponse, CheckoutSyncReconcileRequest, ProjectCheckoutSyncConfig,
        ProtectedIntegrationReconcileReport, WorkerCheckoutSyncClaimRequest,
        WorkerCheckoutSyncClaimResponse, WorkerCheckoutSyncResultRequest,
        WorkerCheckoutSyncResultResponse,
    };
    let _ = doc.schemas.reference::<ProjectCheckoutSyncConfig>();
    let claim = "/api/v1/worker/checkout-sync/claim";
    let result = "/api/v1/worker/checkout-sync/{job_id}/result";
    doc.add_post::<WorkerCheckoutSyncClaimRequest, WorkerCheckoutSyncClaimResponse>(
        claim,
        "checkout_sync_claim",
        "worker",
        "Claim a checkout sync job; protected phases require explicit worker support",
        "200",
    );
    doc.paths[claim]["post"]["responses"]["204"] = json!({"description":"No eligible job"});
    doc.add_post::<WorkerCheckoutSyncResultRequest, WorkerCheckoutSyncResultResponse>(
        result,
        "checkout_sync_result",
        "worker",
        "Submit the leased Git result for the current phase",
        "200",
    );
    for path in [claim, result] {
        doc.paths[path]["post"]["security"] = json!([{"bearerAgentToken":[]}]);
    }
    let list = "/api/v1/ops/updates/checkout-sync";
    let reconcile = "/api/v1/ops/updates/checkout-sync/reconcile";
    doc.add_get::<CheckoutSyncJobListResponse>(
        list,
        "checkout_sync_list",
        "ops",
        "Read recent checkout sync jobs within scope",
        &[(
            "limit",
            json!({"type":"integer","minimum":1,"maximum":200,"default":50}),
        )],
    );
    doc.paths[list]["get"]["security"] = json!([{"sessionCookie":[]},{"bearerPat":[]}]);
    doc.add_post::<CheckoutSyncReconcileRequest, ProtectedIntegrationReconcileReport>(
        reconcile,
        "checkout_sync_reconcile",
        "ops",
        "Recheck pending protected pull requests as an interactive owner or administrator",
        "200",
    );
    doc.paths[reconcile]["post"]["security"] = json!([{"sessionCookie":[]}]);
}

fn environment_paths(doc: &mut OpenApiDoc) {
    use crate::environments::{
        CreateEnvironmentRequest, CreateEnvironmentSecretBindingRequest,
        EnvironmentDeploymentEventListResponse, EnvironmentDeploymentListResponse,
        EnvironmentListResponse, EnvironmentSecretBindingListResponse,
        EnvironmentSecretBindingView, EnvironmentView, PushObserverConfig,
        TaskDeploymentSummaryView, UpdateEnvironmentRequest,
    };
    let _ = doc.schemas.reference::<PushObserverConfig>();
    let list = "/api/v1/projects/{project_id}/environments";
    let item = "/api/v1/projects/{project_id}/environments/{environment_id}";
    let keys = "/api/v1/projects/{project_id}/environment-secret-bindings";
    let binding = "/api/v1/projects/{project_id}/environment-secret-bindings/{binding_id}";
    let task = "/api/v1/tasks/{task_id}/deployments";
    let deployments = "/api/v1/projects/{project_id}/environments/{environment_id}/deployments";
    let events = "/api/v1/projects/{project_id}/environments/{environment_id}/events";
    doc.add_get::<EnvironmentListResponse>(
        list,
        "environments_list",
        "environments",
        "Read environments and their latest push observations",
        &[],
    );
    doc.add_post::<CreateEnvironmentRequest, EnvironmentView>(
        list,
        "environments_create",
        "environments",
        "Create an environment; observing a push requires an owner session",
        "200",
    );
    doc.add_get::<EnvironmentView>(
        item,
        "environments_get",
        "environments",
        "Read the last confirmed deployment and current observation",
        &[],
    );
    doc.add_patch::<UpdateEnvironmentRequest, EnvironmentView>(
        item,
        "environments_update",
        "environments",
        "Update an environment; observing a push requires an owner session",
    );
    revisioned(&mut doc.paths[item]["patch"]);
    doc.add_delete_no_content(
        item,
        "environments_delete",
        "environments",
        "Delete an unused environment",
    );
    revisioned(&mut doc.paths[item]["delete"]);
    if let Some(params) = doc.paths[item]["delete"]["parameters"].as_array_mut() {
        params.push(json!({
            "in":"query","name":"expected_revision","required":false,
            "description":"Use the displayed environment revision. If both conditions are supplied, both must match.",
            "schema":{"type":"integer","format":"int64","minimum":1,"maximum":i64::MAX}
        }));
    }
    doc.add_get::<EnvironmentSecretBindingListResponse>(
        keys,
        "environment_bindings_list",
        "environments",
        "List reference bindings without secret values",
        &[],
    );
    doc.add_post::<CreateEnvironmentSecretBindingRequest, EnvironmentSecretBindingView>(
        keys,
        "environment_bindings_create",
        "environments",
        "Authorize a reference for an exact destination; push_evidence requires an owner session",
        "200",
    );
    doc.add_delete_no_content(
        binding,
        "environment_bindings_delete",
        "environments",
        "Revoke a reference binding",
    );
    doc.add_get::<TaskDeploymentSummaryView>(
        task,
        "task_deployments",
        "environments",
        "Read current deployment attribution and outstanding push observations",
        &[],
    );
    doc.add_get::<EnvironmentDeploymentListResponse>(
        deployments,
        "environment_deployments",
        "environments",
        "List deployments starting with the most recent",
        &[],
    );
    doc.add_get::<EnvironmentDeploymentEventListResponse>(
        events,
        "environment_deployment_events",
        "environments",
        "Read deployment history",
        &[],
    );
    environment_action_paths(doc, item, deployments);
}

fn environment_action_paths(doc: &mut OpenApiDoc, item: &str, deployments: &str) {
    use crate::environments::{
        CancelDeploymentRequest, CreateCandidateRequest, EnvironmentCandidateListResponse,
        EnvironmentCandidateView, EnvironmentDeploymentView, ProductionDeployRequest,
        ProductionTargetView, PromoteCandidateRequest, RollbackDeploymentRequest,
        TriggerDeploymentRequest,
    };
    let candidates = "/api/v1/projects/{project_id}/environment-candidates";
    let promote = format!("{item}/candidates/{{candidate_id}}/promote");
    let production = format!("{item}/production-deployments");
    let rollback = format!("{item}/rollback");
    let refresh = format!("{deployments}/{{deployment_id}}/refresh");
    let cancel = format!("{deployments}/{{deployment_id}}/cancel");
    doc.add_get::<EnvironmentCandidateListResponse>(
        candidates,
        "environment_candidates_list",
        "environments",
        "Read beta candidate history",
        &[],
    );
    doc.add_post::<CreateCandidateRequest, EnvironmentCandidateView>(
        candidates,
        "environment_candidates_create",
        "environments",
        "Compose and freeze the selected reviewed tasks at the confirmed revisions",
        "200",
    );
    doc.add_post::<PromoteCandidateRequest, EnvironmentDeploymentView>(
        &promote,
        "environment_candidates_promote",
        "environments",
        "Request a deployment of a frozen candidate to its beta environment",
        "200",
    );
    doc.add_post::<TriggerDeploymentRequest, EnvironmentDeploymentView>(
        deployments,
        "environment_deployments_trigger",
        "environments",
        "Request a non-production deployment; beta requires a frozen candidate",
        "200",
    );
    doc.add_get::<ProductionTargetView>(
        &format!("{item}/production-target"),
        "environment_production_target",
        "environments",
        "Read the current stable beta snapshot and production rollback options",
        &[],
    );
    doc.add_post::<ProductionDeployRequest, EnvironmentDeploymentView>(
        &production,
        "environment_production_approve",
        "environments",
        "Approve an exact stable beta snapshot for production as a human manager or owner",
        "200",
    );
    doc.paths[&production]["post"]["security"] = json!([{"sessionCookie":[]}]);
    doc.add_post::<RollbackDeploymentRequest, EnvironmentDeploymentView>(
        &rollback,
        "environment_deployments_rollback",
        "environments",
        "Request rollback to a confirmed snapshot; production requires a human approval session",
        "200",
    );
    doc.add_post::<CancelDeploymentRequest, EnvironmentDeploymentView>(
        &cancel,
        "environment_deployments_cancel",
        "environments",
        "Cancel a deployment; production requires a human approval session",
        "200",
    );
    let response = doc.schemas.reference::<EnvironmentDeploymentView>();
    doc.insert(
        "post",
        &refresh,
        build_operation(
            &refresh,
            "environment_deployments_refresh",
            "environments",
            "Refresh provider status; production requires a human approval session",
            None,
            None,
            "200",
            Some(("application/json", response)),
            &[],
        ),
    );
    for path in [&promote, &cancel] {
        doc.paths[path]["post"]["requestBody"]["required"] = json!(false);
    }
    environment_replay_headers(
        doc,
        candidates,
        [&promote, deployments, &production, &rollback],
    );
}

fn environment_replay_headers(doc: &mut OpenApiDoc, candidates: &str, deployments: [&str; 4]) {
    use crate::common::{HEADER_IDEMPOTENCY_KEY, HEADER_IDEMPOTENT_REPLAY};
    for path in std::iter::once(candidates).chain(deployments) {
        let op = &mut doc.paths[path]["post"];
        op["responses"]["200"]["headers"][HEADER_IDEMPOTENT_REPLAY] = json!({
            "description":"Present when the original result was returned without repeating the action.",
            "schema":{"type":"boolean","const":true}
        });
        if path != candidates
            && let Some(params) = op["parameters"].as_array_mut()
        {
            params.push(json!({
                "in":"header","name":HEADER_IDEMPOTENCY_KEY,"required":false,
                "schema":{"type":"string","minLength":1,"maxLength":200}
            }));
        }
    }
}

fn capture_discussion_paths(doc: &mut OpenApiDoc) {
    use crate::capture_chat::{
        Ask, CaptureConversation, CaptureTurnCancelled, Claim, Completion, Job,
    };
    use crate::visual::{CreateTaskFromCaptureRequest, CreateTaskFromCaptureResponse};
    let path = "/api/v1/projects/{project_id}/captures/{capture_id}/conversation";
    doc.add_get::<CaptureConversation>(
        path,
        "capture_conversation",
        "capture",
        "Read the uploader's private discussion",
        &[],
    );
    doc.add_post::<Ask, CaptureConversation>(
        path,
        "capture_ask",
        "capture",
        "Submit one question or request a draft",
        "200",
    );
    let cancel =
        "/api/v1/projects/{project_id}/captures/{capture_id}/conversation/{turn_id}/cancel";
    let response = doc.schemas.reference::<CaptureTurnCancelled>();
    doc.insert(
        "post",
        cancel,
        build_operation(
            cancel,
            "capture_cancel",
            "capture",
            "Cancel a queued or running turn",
            None,
            None,
            "200",
            Some(("application/json", response)),
            &[],
        ),
    );
    doc.add_post::<CreateTaskFromCaptureRequest, CreateTaskFromCaptureResponse>(
        "/api/v1/captures/{capture_id}/task",
        "capture_create_task",
        "capture",
        "Create a visual task with an optional human-reviewed draft",
        "200",
    );
    doc.add_post::<Claim, Option<Job>>(
        "/api/v1/worker/capture-chat/claim",
        "worker_capture_chat_claim",
        "worker",
        "Claim a private turn with a fixed deadline or return null",
        "200",
    );
    doc.add_post::<Completion, bool>(
        "/api/v1/worker/capture-chat/result",
        "worker_capture_chat_result",
        "worker",
        "Deliver a fenced reply and settle measured usage",
        "200",
    );
}

fn visual_proof_paths(doc: &mut OpenApiDoc) {
    use crate::proof::{VisualProofCompareView, VisualProofProjectView};
    use crate::visual::{ConfirmProofRequest, ConfirmProofResponse};

    let task = "/api/v1/tasks/{task_id}/visual-proof";
    let project = "/api/v1/projects/{project_id}/visual-proof";
    let confirm = "/api/v1/tasks/{task_id}/confirm";
    doc.add_get::<VisualProofCompareView>(
        task,
        "get_task_visual_proof",
        "capture",
        "Compare intake and proof rounds, annotations, artifacts and review status",
        &[],
    );
    doc.add_get::<VisualProofProjectView>(
        project,
        "get_project_visual_proof",
        "capture",
        "List bounded task summaries with visual rounds and reasons for attention",
        &[],
    );
    doc.add_post::<ConfirmProofRequest, ConfirmProofResponse>(
        confirm,
        "confirm_proof",
        "capture",
        "Acknowledge the latest proof round",
        "200",
    );
    for (path, method) in [(task, "get"), (project, "get"), (confirm, "post")] {
        let op = &mut doc.paths[path][method];
        op["parameters"][0]["schema"]["format"] = json!("uuid");
        op["security"] = json!([{"sessionCookie":[]},{"bearerPat":[]}]);
    }
    for path in [task, project] {
        doc.paths[path]["get"]["description"] = json!(concat!(
            "Requires project RunRead access. PATs need task:read, run:read or capture:read. ",
            "Archived projects remain readable. Proof is evidence only and never bypasses ",
            "verification or explicit review."
        ));
    }
    doc.paths[task]["get"]["responses"]["200"]["headers"]["ETag"] = json!({
        "description":"Task revision.", "schema":{"type":"string","example":"W/\"3\""}
    });
    doc.paths[confirm]["post"]["description"] = json!(concat!(
        "Requires project RunAction access. Sessions require X-CSRF-Token; writable PATs ",
        "need capture:write, task:review or run:write. Acknowledgement does not approve ",
        "review or merge. A stale round or incomplete chain returns 409."
    ));
}

fn worker_proof_upload(doc: &mut OpenApiDoc) {
    use crate::proof::{
        MAX_PROOF_ARTIFACTS, MAX_PROOF_METADATA_BYTES, ProofRoundUploadMetadata,
        ProofRoundUploadResponse,
    };

    let path = "/api/v1/worker/runs/{run_id}/proof-rounds";
    let metadata = doc.schemas.reference::<ProofRoundUploadMetadata>();
    let response = doc.schemas.reference::<ProofRoundUploadResponse>();
    let form = json!({
        "type":"object",
        "description":format!(
            "Send JSON metadata before artifact files (metadata limit: {MAX_PROOF_METADATA_BYTES} bytes). \
             Supply one binary part per manifest part_name, with no duplicates or undeclared files."
        ),
        "required":["command_id","lease_id","lease_token","metadata"],
        "properties":{
            "command_id":{"type":"string","format":"uuid"},
            "lease_id":{"type":"string","format":"uuid"},
            "lease_token":{"type":"string","minLength":1,"writeOnly":true},
            "metadata":metadata
        },
        "minProperties":5,
        "maxProperties":4 + MAX_PROOF_ARTIFACTS,
        "additionalProperties":{"type":"string","format":"binary"}
    });
    let mut op = build_operation(
        path,
        "upload_proof_round",
        "worker",
        "Upload a visual proof round for a leased run",
        Some(form),
        Some("multipart/form-data"),
        "200",
        Some(("application/json", response)),
        &[],
    );
    op["description"] = json!(concat!(
        "Requires worker:execute or worker:result and an active command lease for this run. ",
        "Reusing an Idempotency-Key with a different payload returns 409. ",
        "Timed annotations require exactly one visual artifact, a video with a known positive ",
        "duration. The entire point or interval must fit that video's own timeline. ",
        "Proof does not change verification, review or merge state."
    ));
    op["security"] = json!([{"bearerAgentToken":[]}]);
    op["parameters"][0]["schema"]["format"] = json!("uuid");
    if let Some(params) = op["parameters"].as_array_mut() {
        params.push(json!({
            "in":"header","name":crate::HEADER_IDEMPOTENCY_KEY,"required":false,
            "schema":{"type":"string","minLength":1,"maxLength":200}
        }));
    }
    op["requestBody"]["content"]["multipart/form-data"]["encoding"]["metadata"] =
        json!({"contentType":"application/json"});
    op["responses"]["200"]["headers"]["X-Atrium-Idempotent-Replay"] = json!({
        "description":"Present on replay of the same proof upload.",
        "schema":{"type":"boolean","const":true}
    });
    doc.insert("post", path, op);
}

#[allow(clippy::too_many_lines)]
fn build_openapi_paths(doc: &mut OpenApiDoc) {
    team_and_metrics_paths(doc);
    visual_proof_paths(doc);
    worker_proof_upload(doc);
    capture_discussion_paths(doc);
    // Authentication.
    doc.add_post::<LoginRequest, AuthSessionView>(
        "/api/v1/auth/login",
        "auth_login",
        "auth",
        "Log in with email and password",
        "200",
    );
    doc.add_post::<LogoutRequest, LogoutResponse>(
        "/api/v1/auth/logout",
        "auth_logout",
        "auth",
        "Revoke the current session",
        "200",
    );
    doc.add_get::<AuthSessionView>(
        "/api/v1/auth/session",
        "auth_session",
        "auth",
        "Current user, CSRF token and available projects",
        &[],
    );
    doc.add_get::<AuthSessionView>(
        "/api/v1/auth/me",
        "auth_me",
        "auth",
        "Current principal and account",
        &[],
    );
    doc.add_post::<ChangePasswordRequest, AuthSessionView>(
        "/api/v1/auth/change-password",
        "auth_change_password",
        "auth",
        "Change password and rotate the current session",
        "200",
    );
    doc.add_post::<InviteAcceptRequest, InviteAcceptResponse>(
        "/api/v1/auth/invite/accept",
        "auth_invite_accept",
        "auth",
        "Accept a one-time invite and create an account",
        "200",
    );
    doc.add_post::<ForgotPasswordRequest, AcceptedResponse>(
        "/api/v1/auth/password/forgot",
        "auth_password_forgot",
        "auth",
        "Request a password reset (enumeration-safe generic 202)",
        "202",
    );
    doc.add_post::<PasswordResetRequest, PasswordResetCompleteResponse>(
        "/api/v1/auth/password/reset",
        "auth_password_reset",
        "auth",
        "Consume a one-time password reset token",
        "200",
    );

    // Accounts.
    doc.add_get::<AccountPage>(
        "/api/v1/accounts",
        "accounts_list",
        "accounts",
        "List accounts",
        &pagination_params(),
    );
    doc.add_post::<CreateAccountRequest, AccountView>(
        "/api/v1/accounts",
        "accounts_create",
        "accounts",
        "Create an active account",
        "200",
    );
    doc.add_get::<AccountView>(
        "/api/v1/accounts/{account_id}",
        "accounts_get",
        "accounts",
        "Get an account",
        &[],
    );
    doc.add_patch::<UpdateAccountRequest, AccountView>(
        "/api/v1/accounts/{account_id}",
        "accounts_update",
        "accounts",
        "Update an account",
    );
    doc.add_post::<PasswordResetCreateRequest, PasswordResetCreatedResponse>(
        "/api/v1/accounts/{account_id}/password-reset",
        "accounts_create_password_reset",
        "accounts",
        "Issue a one-time password reset token",
        "200",
    );

    // Instance-wide role model defaults (AT-S09).
    doc.add_get::<InstanceModelDefaultsView>(
        "/api/v1/settings/model-defaults",
        "settings_model_defaults_get",
        "settings",
        "Read instance-wide default models per role",
        &[],
    );
    doc.add_put::<UpdateInstanceModelDefaultsRequest, InstanceModelDefaultsView>(
        "/api/v1/settings/model-defaults",
        "settings_model_defaults_put",
        "settings",
        "Replace instance-wide default models for all four roles",
    );
    doc.add_patch::<PatchInstanceModelDefaultsRequest, InstanceModelDefaultsView>(
        "/api/v1/settings/model-defaults",
        "settings_model_defaults_patch",
        "settings",
        "Partially update instance-wide default models per role",
    );
    // AT-S12: agent effective model sources and model availability pauses.
    doc.add_get::<ModelAvailabilityView>(
        "/api/v1/projects/{project_id}/model-availability",
        "projects_model_availability_get",
        "projects",
        "List active model availability pauses for a project",
        &[(
            "include_resolved",
            json!({
                "name": "include_resolved",
                "in": "query",
                "required": false,
                "schema": { "type": "boolean" }
            }),
        )],
    );

    // Invites.
    doc.add_post::<InviteCreateRequest, InviteCreatedResponse>(
        "/api/v1/invites",
        "invites_create",
        "invites",
        "Create an invite and return its one-time token",
        "200",
    );
    doc.add_get::<InvitePage>(
        "/api/v1/invites",
        "invites_list",
        "invites",
        "List invites",
        &pagination_params(),
    );
    doc.add_delete::<InviteView>(
        "/api/v1/invites/{invite_id}",
        "invites_revoke",
        "invites",
        "Revoke a pending invite",
    );

    // Projects and memberships.
    doc.add_get::<ProjectPage>(
        "/api/v1/projects",
        "projects_list",
        "projects",
        "List visible projects",
        &pagination_params(),
    );
    doc.add_post::<CreateProjectRequest, ProjectView>(
        "/api/v1/projects",
        "projects_create",
        "projects",
        "Create a project",
        "200",
    );
    doc.add_get::<ProjectView>(
        "/api/v1/projects/{project_id}",
        "projects_get",
        "projects",
        "Get a project",
        &[],
    );
    doc.add_patch::<UpdateProjectRequest, ProjectView>(
        "/api/v1/projects/{project_id}",
        "projects_update",
        "projects",
        "Update project settings",
    );
    doc.add_delete::<crate::lifecycle::DeleteProjectResponse>(
        "/api/v1/projects/{project_id}",
        "projects_delete",
        "projects",
        "Soft-delete an idle project",
    );
    for (path, operation, label) in [
        (
            "/api/v1/projects/{project_id}/archive",
            "projects_archive",
            "Archive a project (soft archive)",
        ),
        (
            "/api/v1/projects/{project_id}/restore",
            "projects_restore",
            "Restore an archived project",
        ),
    ] {
        doc.add_post::<ArchiveProjectRequest, ProjectView>(
            path, operation, "projects", label, "200",
        );
        doc.paths[path]["post"]["requestBody"]["required"] = json!(false);
    }
    doc.add_post::<PermanentDeleteProjectRequest, PermanentDeleteProjectResponse>(
        "/api/v1/projects/{project_id}/permanent-delete",
        "projects_permanent_delete",
        "projects",
        "Permanently delete a project with exact-name confirmation",
        "200",
    );
    for (path, method) in [
        ("/api/v1/projects", "post"),
        ("/api/v1/projects/{project_id}", "get"),
        ("/api/v1/projects/{project_id}", "patch"),
        ("/api/v1/projects/{project_id}", "delete"),
        ("/api/v1/projects/{project_id}/archive", "post"),
        ("/api/v1/projects/{project_id}/restore", "post"),
    ] {
        let op = &mut doc.paths[path][method];
        if method != "get" && path != "/api/v1/projects" {
            revisioned(op);
        }
        op["responses"]["200"]["headers"]["ETag"] = json!({
            "description":"Project revision after this operation.",
            "schema":{"type":"string","example":"W/\"3\""}
        });
    }
    revisioned(&mut doc.paths["/api/v1/projects/{project_id}/permanent-delete"]["post"]);
    doc.add_get::<MembershipPage>(
        "/api/v1/projects/{project_id}/memberships",
        "memberships_list",
        "projects",
        "List project memberships",
        &pagination_params(),
    );
    doc.add_post::<AddMembershipRequest, MembershipView>(
        "/api/v1/projects/{project_id}/memberships",
        "memberships_add",
        "projects",
        "Add a project membership",
        "200",
    );
    doc.add_patch::<UpdateMembershipRequest, MembershipView>(
        "/api/v1/projects/{project_id}/memberships/{account_id}",
        "memberships_update",
        "projects",
        "Change a project membership role",
    );
    doc.add_delete_no_content(
        "/api/v1/projects/{project_id}/memberships/{account_id}",
        "memberships_remove",
        "projects",
        "Remove a project membership",
    );

    // Roles and agents.
    doc.add_get::<RolePage>(
        "/api/v1/projects/{project_id}/roles",
        "roles_list",
        "projects",
        "List project roles",
        &pagination_params(),
    );
    doc.add_post::<CreateRoleRequest, RoleView>(
        "/api/v1/projects/{project_id}/roles",
        "roles_create",
        "projects",
        "Create a project role definition",
        "200",
    );
    doc.add_patch::<UpdateRoleRequest, RoleView>(
        "/api/v1/projects/{project_id}/roles/{role_id}",
        "roles_update",
        "projects",
        "Update a project role definition",
    );
    doc.add_get::<AgentInstancePage>(
        "/api/v1/projects/{project_id}/agents",
        "agents_list",
        "projects",
        "List project agent instances",
        &pagination_params(),
    );
    doc.add_post::<CreateAgentRequest, AgentInstanceView>(
        "/api/v1/projects/{project_id}/agents",
        "agents_create",
        "projects",
        "Create a project agent instance",
        "200",
    );
    doc.add_patch::<UpdateAgentRequest, AgentInstanceView>(
        "/api/v1/projects/{project_id}/agents/{agent_id}",
        "agents_update",
        "projects",
        "Update/disable a project agent instance",
    );

    // Tokens.
    doc.add_get::<PatPage>(
        "/api/v1/tokens",
        "tokens_list",
        "tokens",
        "List personal access tokens",
        &pagination_params(),
    );
    doc.add_post::<CreateTokenRequest, PatCreateResponse>(
        "/api/v1/tokens",
        "tokens_create",
        "tokens",
        "Create a personal access token (plaintext shown once)",
        "200",
    );
    doc.add_post::<RotateTokenRequest, PatCreateResponse>(
        "/api/v1/tokens/{token_id}/rotate",
        "tokens_rotate",
        "tokens",
        "Rotate a personal access token (plaintext shown once)",
        "200",
    );
    doc.add_delete::<PatRevokeResponse>(
        "/api/v1/tokens/{token_id}",
        "tokens_revoke",
        "tokens",
        "Revoke a personal access token",
    );
    doc.add_get::<AgentTokenPage>(
        "/api/v1/agent-tokens",
        "agent_tokens_list",
        "tokens",
        "List agent tokens",
        &pagination_params(),
    );
    doc.add_post::<CreateAgentTokenRequest, AgentTokenCreateResponse>(
        "/api/v1/agent-tokens",
        "agent_tokens_create",
        "tokens",
        "Create an agent token (plaintext shown once)",
        "200",
    );
    doc.add_post::<RotateTokenRequest, AgentTokenCreateResponse>(
        "/api/v1/agent-tokens/{token_id}/rotate",
        "agent_tokens_rotate",
        "tokens",
        "Rotate an agent token (plaintext shown once)",
        "200",
    );
    doc.add_delete::<AgentTokenRevokeResponse>(
        "/api/v1/agent-tokens/{token_id}",
        "agent_tokens_revoke",
        "tokens",
        "Revoke an agent token",
    );

    // Audit.
    doc.add_get::<AuditEventPage>(
        "/api/v1/audit-events",
        "audit_events_list",
        "audit",
        "List redacted audit events (owner/admin)",
        &pagination_params(),
    );
    doc.add_get::<AuditReportPage>(
        "/api/v1/projects/{project_id}/audit-reports",
        "audit_reports_list",
        "audit",
        "List project audit reports with finding statuses",
        &pagination_params(),
    );
    doc.add_get::<AuditReportPage>(
        "/api/v1/tasks/{task_id}/audit-reports",
        "audit_reports_list_by_task",
        "audit",
        "List audit reports for a task",
        &pagination_params(),
    );
    doc.add_get::<AuditReportPage>(
        "/api/v1/runs/{run_id}/audit-reports",
        "audit_reports_list_by_run",
        "audit",
        "List audit reports for a run",
        &pagination_params(),
    );
    doc.add_get::<AuditReportView>(
        "/api/v1/audit-reports/{report_id}",
        "audit_reports_get",
        "audit",
        "Get one audit report with findings, statuses and remediation links",
        &[],
    );
    doc.add_post::<CreateRemediationTasksRequest, CreateRemediationTasksResponse>(
        "/api/v1/audit-reports/{report_id}/remediation-tasks",
        "audit_remediation_tasks_create",
        "audit",
        "Generate remediation tasks for audit findings",
        "200",
    );
    doc.add_post::<DismissFindingRequest, AuditReportView>(
        "/api/v1/audit-reports/{report_id}/findings/{finding_key}/dismiss",
        "audit_findings_dismiss",
        "audit",
        "Dismiss an open audit finding with an optional bounded reason",
        "200",
    );
    doc.add_post::<RestoreFindingRequest, AuditReportView>(
        "/api/v1/audit-reports/{report_id}/findings/{finding_key}/restore",
        "audit_findings_restore",
        "audit",
        "Restore a dismissed audit finding to open",
        "200",
    );
    doc.add_get::<AuditRequestPage>(
        "/api/v1/projects/{project_id}/audit-requests",
        "audit_requests_list",
        "audit",
        "List project audit requests with creation controls and task/report status",
        &pagination_params(),
    );
    doc.add_post::<AuditRequestStartRequest, AuditRequestView>(
        "/api/v1/projects/{project_id}/audit-requests",
        "audit_requests_create",
        "audit",
        "Create a read-only audit request and queued audit task with creation controls",
        "201",
    );

    // Brief navigation and project designations.
    doc.add_get::<crate::brief::BriefIndexPage>(
        "/api/v1/projects/{project_id}/briefs/index",
        "briefs_index",
        "briefs",
        "List active brief metadata without workspaces, newest created first",
        &pagination_params(),
    );
    doc.add_get::<crate::brief::BriefDocumentView>(
        "/api/v1/projects/{project_id}/briefs/{brief_id}",
        "briefs_get",
        "briefs",
        "Read a brief with its workspace and current designations",
        &[],
    );
    doc.add_patch::<crate::brief::ClassifyBriefRequest, crate::brief::BriefIndexItem>(
        "/api/v1/projects/{project_id}/briefs/{brief_id}/classification",
        "briefs_classify",
        "briefs",
        "Set reference lock or primary designation, demoting the previous primary (project managers and administrators)",
    );

    // Tasks.
    let mut board_params = pagination_params();
    board_params.extend([
        ("tab", json!({"type": "string"})),
        (
            "status",
            json!({"type": "array", "items": {"type": "string"}}),
        ),
        (
            "kind",
            json!({"type": "array", "items": {"type": "string"}}),
        ),
        ("priority", json!({"type": "integer"})),
        ("team_id", json!({"type": "string", "format": "uuid"})),
        ("q", json!({"type": "string"})),
        (
            "expanded",
            json!({"type": "array", "items": {"type": "string", "format": "uuid"}}),
        ),
        ("include_cancelled", json!({"type": "boolean"})),
    ]);
    doc.add_get::<crate::board::BoardSnapshotView>(
        "/api/v1/projects/{project_id}/board",
        "tasks_board",
        "tasks",
        "Get the project board with optionally expanded children",
        &board_params,
    );
    doc.add_get::<crate::board::BoardChildPageView>(
        "/api/v1/tasks/{task_id}/children",
        "tasks_children",
        "tasks",
        "List direct child tasks",
        &pagination_params(),
    );
    doc.add_get::<serde_json::Value>(
        "/api/v1/projects/{project_id}/acceptance",
        "acceptance_list",
        "tasks",
        "List original requests, versioned checks and measured service status",
        &[],
    );
    doc.add_post::<crate::acceptance::ObservationReport, serde_json::Value>(
        "/api/v1/tasks/{task_id}/acceptance",
        "acceptance_report",
        "tasks",
        "Submit a measured check with a dedicated single-project acceptance:verify PAT",
        "200",
    );
    doc.add_post::<crate::acceptance::RepeatAcceptance, serde_json::Value>(
        "/api/v1/tasks/{task_id}/acceptance/recheck",
        "acceptance_recheck",
        "tasks",
        "Request fresh checks without re-running implementation",
        "200",
    );
    doc.add_get::<TaskPage>(
        "/api/v1/projects/{project_id}/tasks",
        "tasks_list",
        "tasks",
        "List project tasks",
        &pagination_params(),
    );
    task_submission_paths(doc);
    doc.add_get::<TaskView>(
        "/api/v1/tasks/{task_id}",
        "tasks_get",
        "tasks",
        "Get a task",
        &[],
    );
    doc.add_patch::<UpdateTaskRequest, TaskView>(
        "/api/v1/tasks/{task_id}",
        "tasks_update",
        "tasks",
        "Update a task",
    );
    json_body_limit(
        &mut doc.paths["/api/v1/tasks/{task_id}"]["patch"],
        crate::tasks::MAX_TASK_JSON_BODY_BYTES,
    );
    doc.add_delete::<crate::lifecycle::DeleteTaskResponse>(
        "/api/v1/tasks/{task_id}",
        "tasks_delete",
        "tasks",
        "Soft-delete an inactive task",
    );
    doc.add_post::<TaskQueueRequest, TaskQueueResponse>(
        "/api/v1/tasks/{task_id}/queue",
        "tasks_queue",
        "tasks",
        "Queue a Backlog task for execution",
        "200",
    );
    doc.add_post::<crate::tasks::VerifyExistingRequest, crate::tasks::VerifyExistingResponse>(
        "/api/v1/tasks/{task_id}/verify-existing",
        "tasks_verify_existing",
        "tasks",
        "Verify a prepared task commit and request independent review without a builder",
        "200",
    );
    doc.add_post::<TaskCancelRequest, TaskCancelResponse>(
        "/api/v1/tasks/{task_id}/cancel",
        "tasks_cancel",
        "tasks",
        "Cancel a task and its active commands",
        "200",
    );
    doc.add_post::<PermanentDeleteTaskRequest, PermanentDeleteTaskResponse>(
        "/api/v1/tasks/{task_id}/permanent-delete",
        "tasks_permanent_delete",
        "tasks",
        "Permanently delete a task with exact-title confirmation",
        "200",
    );
    for method in ["delete", "patch"] {
        revisioned(&mut doc.paths["/api/v1/tasks/{task_id}"][method]);
    }
    for suffix in ["queue", "cancel", "permanent-delete"] {
        revisioned(&mut doc.paths[&format!("/api/v1/tasks/{{task_id}}/{suffix}")]["post"]);
    }
    doc.add_get::<crate::runs::RunPage>(
        "/api/v1/tasks/{task_id}/runs",
        "tasks_runs_list",
        "runs",
        "List runs for a task",
        &pagination_params(),
    );

    // Runs and review.
    doc.add_get::<RunDetailView>(
        "/api/v1/runs/{run_id}",
        "runs_get",
        "runs",
        "Get run detail and evidence",
        &[],
    );
    doc.add_get::<crate::runs::RunEventPage>(
        "/api/v1/runs/{run_id}/events",
        "runs_events_list",
        "runs",
        "List run evidence events",
        &pagination_params(),
    );
    doc.add_post::<ReviewSubmitRequest, ReviewSubmitResponse>(
        "/api/v1/runs/{run_id}/review",
        "runs_review_submit",
        "review",
        "Submit a human review decision",
        "200",
    );
    doc.add_post::<RunCancelRequest, RunCancelResponse>(
        "/api/v1/runs/{run_id}/cancel",
        "runs_cancel",
        "runs",
        "Stop a run before merge starts and block the task for explicit requeue",
        "200",
    );
    revisioned(&mut doc.paths["/api/v1/runs/{run_id}/review"]["post"]);
    let stop = &mut doc.paths["/api/v1/runs/{run_id}/cancel"]["post"];
    revisioned(stop);
    stop["requestBody"]["required"] = json!(false);

    // Artifacts, loop, events, health.
    let artifact_ref = doc.schemas.reference::<ArtifactView>();
    let multipart_operation = build_operation(
        "/api/v1/runs/{run_id}/artifacts",
        "runs_artifacts_upload",
        "artifacts",
        "Upload a bounded artifact for a run",
        None,
        None,
        "200",
        Some(("application/json", artifact_ref)),
        &[],
    );
    let mut multipart_operation = multipart_operation;
    if let Some(object) = multipart_operation.as_object_mut() {
        object.insert(
            "requestBody".to_owned(),
            json!({
                "required": true,
                "content": {
                    "multipart/form-data": {
                        "schema": {
                            "type": "object",
                            "required": ["file"],
                            "properties": {
                                "file": {"type": "string", "format": "binary"},
                                "kind": {"type": "string"}
                            }
                        }
                    }
                }
            }),
        );
    }
    doc.insert(
        "post",
        "/api/v1/runs/{run_id}/artifacts",
        multipart_operation,
    );

    let download_operation = build_operation(
        "/api/v1/artifacts/{artifact_id}",
        "artifacts_download",
        "artifacts",
        "Download artifact content with access checks",
        None,
        None,
        "200",
        Some((
            "application/octet-stream",
            json!({"type": "string", "format": "binary"}),
        )),
        &[],
    );
    doc.insert("get", "/api/v1/artifacts/{artifact_id}", download_operation);

    doc.add_get::<ProjectLoopView>(
        "/api/v1/projects/{project_id}/loop",
        "loop_get",
        "loop",
        "Get project loop state and counts",
        &[],
    );
    doc.add_post::<LoopActionRequest, ProjectLoopView>(
        "/api/v1/projects/{project_id}/loop/pause",
        "loop_pause",
        "loop",
        "Pause claim eligibility for a project loop",
        "200",
    );
    doc.add_post::<LoopActionRequest, ProjectLoopView>(
        "/api/v1/projects/{project_id}/loop/resume",
        "loop_resume",
        "loop",
        "Resume claim eligibility for a project loop",
        "200",
    );
    doc.add_post::<LoopActionRequest, ProjectLoopView>(
        "/api/v1/projects/{project_id}/loop/drain",
        "loop_drain",
        "loop",
        "Drain a project loop",
        "200",
    );
    doc.add_post::<LoopActionRequest, ProjectLoopView>(
        "/api/v1/projects/{project_id}/loop/start",
        "loop_start",
        "loop",
        "Start or restart a project loop",
        "200",
    );
    doc.add_post::<LoopStopRequest, ProjectLoopView>(
        "/api/v1/projects/{project_id}/loop/stop",
        "loop_stop",
        "loop",
        "Stop a project loop with a typed reason and detail",
        "200",
    );
    doc.add_get::<ReadyWaitView>(
        "/api/v1/projects/{project_id}/supervisor/ready-wait",
        "supervisor_ready_wait_get",
        "supervisor",
        "Get deterministic long-waiting Ready work explanation, recommendation and incidents",
        &[],
    );

    let sse_operation = build_operation(
        "/api/v1/events",
        "events_stream",
        "events",
        "Realtime SSE event stream (Last-Event-ID resume, stream.reset on gap)",
        None,
        None,
        "200",
        Some(("text/event-stream", json!({"type": "string"}))),
        &[],
    );
    doc.insert("get", "/api/v1/events", sse_operation);

    doc.add_get::<HealthLiveResponse>(
        "/health/live",
        "health_live",
        "health",
        "Liveness probe",
        &[],
    );
    doc.add_get::<HealthReadyResponse>(
        "/health/ready",
        "health_ready",
        "health",
        "Readiness probe",
        &[],
    );

    // Worker protocol routes.
    doc.add_post::<RegisterRequest, RegisterResponse>(
        "/api/v1/worker/register",
        "worker_register",
        "worker",
        "Register or idempotently re-register a worker",
        "200",
    );
    doc.add_post::<HeartbeatRequest, HeartbeatResponse>(
        "/api/v1/worker/heartbeat",
        "worker_heartbeat",
        "worker",
        "Report worker heartbeat and receive desired state/cancellations",
        "200",
    );
    doc.add_post::<ClaimRequest, ClaimResponse>(
        "/api/v1/worker/claim",
        "worker_claim",
        "worker",
        "Claim one queued command (200) or none (204)",
        "200",
    );
    doc.add_post::<ClaimRequest, ClaimResponse>(
        "/api/v1/worker/commands/claim",
        "worker_commands_claim",
        "worker",
        "Claim one queued command (200 CommandEnvelope or 204 no command)",
        "200",
    );
    doc.add_post::<LeaseExtendRequest, LeaseExtendResponse>(
        "/api/v1/worker/leases/{lease_id}/extend",
        "worker_lease_extend",
        "worker",
        "Extend a lease before half its TTL elapses",
        "200",
    );
    doc.add_post::<LeaseExtendRequest, LeaseExtendResponse>(
        "/api/v1/worker/leases/{lease_id}/heartbeat",
        "worker_lease_heartbeat",
        "worker",
        "Lease heartbeat alias for the same extend request",
        "200",
    );
    doc.add_post::<WorkerEventBatchRequest, WorkerEventBatchResponse>(
        "/api/v1/worker/commands/{command_id}/events",
        "worker_command_events",
        "worker",
        "Submit an idempotent ordered run-event batch",
        "200",
    );
    doc.add_post::<CommandResultRequest, CommandResultResponse>(
        "/api/v1/worker/commands/{command_id}/result",
        "worker_command_result",
        "worker",
        "Submit an idempotent terminal command result",
        "200",
    );
    doc.add_get::<WorkerPage>(
        "/api/v1/workers",
        "workers_list",
        "worker",
        "List registered workers",
        &pagination_params(),
    );
    doc.add_get::<WorkerView>(
        "/api/v1/workers/{worker_id}",
        "workers_get",
        "worker",
        "Get a registered worker",
        &[],
    );
    migration_paths(doc);
    ops_worker_paths(doc);
    signed_update_paths(doc);
    checkout_sync_paths(doc);
    environment_paths(doc);
    studio::paths(doc);
    // Schemars numbers generic CursorPage definitions in registration order.
    // Append new page types to keep the existing generated client models stable.
    captures::paths(doc);
}
