//! Atrium wire contracts: API DTOs, errors, realtime events, worker/renderer protocols and the
//! visual capture/annotation schema.
//!
//! `atrium-contracts` is the single source of truth for JSON wire shapes shared by the server,
//! worker, renderer orchestrator, CLI and desktop client. Pure domain rules stay in `atrium-core`;
//! this crate mirrors domain enums as wire enums with explicit conversions and re-uses serde
//! conventions from `docs/CONTRACTS.md`.
//!
//! Versioning constants:
//!
//! - REST API base: [`API_BASE_PATH`] (`/api/v1`)
//! - REST contract version: [`CONTRACT_VERSION`] (`"1"`)
//! - Event envelope version: [`EVENT_SCHEMA_VERSION`] (1)
//! - Worker protocol version: [`WORKER_PROTOCOL_VERSION`] (1)
//! - Renderer protocol/manifest version: [`RENDERER_PROTOCOL_VERSION`] /
//!   [`MANIFEST_VERSION`] (1)
//! - Capture/annotation schema version: [`CAPTURE_SCHEMA_VERSION`] (1)
//!
//! Committed schema artifacts live under `docs/api/` and are produced deterministically by
//! [`schema::export_all`]; tests assert the committed files are current.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod acceptance;
pub mod artifacts;
pub mod audit_tasks;
pub mod auth;
pub mod board;
pub mod brief;
pub mod brief_links;
pub mod budgets;
pub mod capabilities;
pub mod capture;
pub mod capture_chat;
pub mod common;
pub mod design;
pub mod design_brief_link;
pub mod domain;
pub mod environments;
pub mod errors;
pub mod events;
pub mod feedback;
pub mod ids;
pub mod knowledge;
pub mod lifecycle;
pub mod mcp;
pub mod metrics;
pub mod migration;
pub mod model_defaults;
pub mod openai_signin;
pub mod ops;
pub mod ops_actions;
pub mod ops_admin;
pub mod orchestrator;
pub mod preferences;
pub mod preview;
pub mod projects;
pub mod proof;
pub mod quota;
pub mod remediation_chat;
pub mod renderer;
pub mod reviews;
pub mod runs;
pub mod schema;
pub mod scopes;
pub mod supervisor;
pub mod tasks;
pub mod teams;
pub mod temporary_boosts;
pub mod time;
pub mod tokens;
pub mod updates;
pub mod validation;
pub mod visual;
pub mod worker;

/// REST API base path for v1.
pub const API_BASE_PATH: &str = "/api/v1";
/// REST contract major version string.
pub const CONTRACT_VERSION: &str = "1";

pub use auth::{
    AcceptedResponse, AccountPage, AccountStatus, AccountView, AuthSessionView,
    ChangePasswordRequest, ChangePasswordResponse, CreateAccountRequest, ForgotPasswordRequest,
    GlobalRole, InviteAcceptRequest, InviteAcceptResponse, InviteCreateRequest,
    InviteCreatedResponse, InviteListQuery, InvitePage, InviteStatus, InviteView, LoginRequest,
    LoginResponse, LogoutRequest, LogoutResponse, PasswordResetCompleteResponse,
    PasswordResetCreateRequest, PasswordResetCreatedResponse, PasswordResetRequest,
    PasswordResetStatus, PasswordResetView, PrincipalKind, PrincipalView, ProjectAccessView,
    SessionResponse, UpdateAccountRequest,
};
pub use capture::{
    Annotation, AnnotationShape, AnnotationStyle, AnnotationTime, AnnotationTimePoint,
    AnnotationTimeRange, CaptureKind, CaptureMedia, CaptureSource, CaptureViewport, Point,
    RoundArtifact, RoundArtifactKind, RoundKind, VisualCapture, VisualRound,
};
pub use common::{
    ActorKind, ActorRef, COOKIE_CSRF, COOKIE_SESSION, CursorPage, DEFAULT_PAGE_LIMIT,
    HEADER_ATRIUM_PROTOCOL, HEADER_CSRF_TOKEN, HEADER_IDEMPOTENCY_KEY, HEADER_IDEMPOTENT_REPLAY,
    HEADER_IF_MATCH, HEADER_LAST_EVENT_ID, HEADER_REQUEST_ID, HEADER_RETRY_AFTER,
    HEADER_STREAM_SEQ, HEADER_WWW_AUTHENTICATE, MAX_PAGE_LIMIT, Metadata, PageQuery,
    SnapshotEnvelope, TokenUsage, weak_etag,
};
pub use domain::{
    FailureClass, FailureReason, MergePolicy, ProtocolFailureClass, ReviewEvidence,
    ReviewFeedbackAction, ReviewFeedbackReason, ReviewFinding, ReviewFindingSeverity,
    ReviewVerdict, RunStatus, TaskKind, TaskStatus,
};
pub use errors::{ApiErrorBody, ApiErrorEnvelope, ErrorCode, ErrorDetails};
pub use events::{
    EVENT_CATALOG, EVENT_SCHEMA_VERSION, EventCatalogEntry, EventEnvelope, EventResource,
    EventType, KnownEventType, RawEventEnvelope, SseFrame, StreamId, StreamResetPayload,
    StreamResetReason, StreamType, WsClientFrame, WsServerFrame, format_sse_event,
    format_sse_keepalive, format_sse_retry, parse_sse_frames,
};
pub use ids::{
    AccountId, AgentInstanceId, AgentTokenId, AnnotationId, ArtifactId, AuditEventId,
    AutonomyProposalId, AutonomySessionId, CaptureId, CommandId, DesignDecisionId, DesignStudyId,
    DesignVariantId, EventId, InviteId, KnowledgeDocumentId, LeaseId, PasswordResetId, PatId,
    ProjectId, RenderRequestId, RequestId, ReviewDecisionId, RoleId, RoundId, RunId, SessionId,
    Sha256Hash, TaskId, TeamId, WireIdError, WorkerId,
};
pub use lifecycle::{
    DeleteCleanupInventory, DeleteCleanupJobStatus, DeleteCleanupJobView,
    DeleteCleanupResultStatus, PermanentDeleteProjectRequest, PermanentDeleteProjectResponse,
    PermanentDeleteSummary, PermanentDeleteTargetType, PermanentDeleteTaskRequest,
    PermanentDeleteTaskResponse, WorkerDeleteCleanupClaimRequest, WorkerDeleteCleanupClaimResponse,
    WorkerDeleteCleanupJobDispatch, WorkerDeleteCleanupResultRequest,
    WorkerDeleteCleanupResultResponse,
};
pub use ops::{
    AuditEventPage, AuditEventView, AuditOutcome, AuditTarget, ComponentStatus, HealthChecks,
    HealthLiveResponse, HealthReadyResponse, LivenessStatus, LoopActionRequest, LoopCounts,
    LoopStopRequest, ProjectLoopState, ProjectLoopStopReason, ProjectLoopView, ReadinessStatus,
};
pub use orchestrator::{
    MAX_ORCHESTRATOR_PLAN_INPUT_BYTES, MAX_ORCHESTRATOR_TASKS, ORCHESTRATOR_PLAN_PROMPT_CONTRACT,
    ORCHESTRATOR_ROLE_KEY, OrchestratorDisposition, OrchestratorPlanPayload, OrchestratorTaskDraft,
};
pub use projects::{
    AddMembershipRequest, AgentInstancePage, AgentInstanceView, AgentStatus, ArchiveProjectRequest,
    CANONICAL_ROLE_KEYS, CreateAgentRequest, CreateProjectRequest, CreateRoleRequest,
    MembershipPage, MembershipView, OUTPUT_LANGUAGE_SETTING_KEY, OutputLanguage, ProjectPage,
    ProjectRole, ProjectStatus, ProjectView, RolePage, RoleView, UpdateAgentRequest,
    UpdateMembershipRequest, UpdateProjectRequest, UpdateRoleRequest,
    output_language_from_settings, output_language_from_settings_value, validate_project_settings,
};
pub use remediation_chat::{
    MAX_REMEDIATION_CHAT_ANSWER_CHARS, MAX_REMEDIATION_CHAT_CONTEXT_CHARS,
    MAX_REMEDIATION_CHAT_MESSAGE_CHARS, RemediationChatAuthor, RemediationChatMessageKind,
    RemediationChatMessageView, RemediationChatOpenRequest, RemediationChatSendRequest,
    RemediationChatStatus, RemediationChatView,
};
pub use renderer::{
    AdapterDescriptor, AdapterLogMessage, AdapterMessage, AdapterProgressMessage, LogLevel,
    MANIFEST_VERSION, MIN_VIEWPORT_DIMENSION, RenderAction, RenderArtifact, RenderArtifactKind,
    RenderLimits, RenderManifest, RenderPhase, RenderProject, RenderRequest, RenderVariantManifest,
    RenderVariantRequest, RendererAdapter, RendererError, RendererErrorCode, RendererRegistration,
    Viewport, parse_ndjson_line, validate_renderer_error,
};
pub use reviews::{
    ReviewDecisionSource, ReviewDecisionVerdict, ReviewDecisionView, ReviewSubmitRequest,
    ReviewSubmitResponse, ReviewSummaryView,
};
pub use runs::{
    FailureSummaryView, RunCancelRequest, RunCancelResponse, RunDetailView, RunEventListQuery,
    RunEventPage, RunEventView, RunEvidenceView, RunListQuery, RunPage, RunUsageStatus,
    RunUsageView, RunView, UsageCompleteness, VerifyResultView,
};
pub use schema::{
    export_all, export_capture_schema, export_errors_schema, export_events_schema, export_openapi,
    export_renderer_schema, export_worker_schema,
};
pub use scopes::{
    SCOPE_CATALOG, Scope, ScopeError, WORKER_SCOPE_CATALOG, is_known_scope, is_known_scope_str,
    is_worker_scope,
};
pub use supervisor::{
    ReadyWaitCause, ReadyWaitIncidentStatus, ReadyWaitIncidentView, ReadyWaitResolution,
    ReadyWaitSeverity, ReadyWaitState, ReadyWaitView,
};
pub use tasks::{
    CreateTaskRequest, GoalIntakeRequest, GoalIntakeResponse, GoalSummaryView,
    IntakeAttachmentInput, MAX_INTAKE_ATTACHMENT_BYTES, MAX_INTAKE_ATTACHMENTS,
    MAX_INTAKE_MESSAGE_CHARS, MAX_INTAKE_TOTAL_ATTACHMENT_BYTES, TaskCancelRequest,
    TaskCancelResponse, TaskListQuery, TaskPage, TaskQueueRequest, TaskQueueResponse, TaskView,
    UpdateTaskRequest,
};
pub use time::{Timestamp, TimestampError};
pub use tokens::{
    AgentTokenCreateResponse, AgentTokenListQuery, AgentTokenPage, AgentTokenRevokeResponse,
    AgentTokenRotateResponse, AgentTokenView, CreateAgentTokenRequest, CreateTokenRequest,
    PatCreateResponse, PatListQuery, PatPage, PatRevokeResponse, PatRotateResponse,
    PersonalAccessTokenView, RotateTokenRequest,
};
pub use validation::{Validate, ValidationIssue, ValidationLocation, sort_issues};
pub use worker::{
    ActiveLease, AgentRunStats, ClaimRequest, ClaimResponse, CommandBudget, CommandCommandPayload,
    CommandEnvelope, CommandError, CommandKind, CommandPayload, CommandResult,
    CommandResultPayload, CommandResultRequest, CommandResultResponse, CommandResultStatus,
    CommitSummary, DesignRenderCommandPayload, DesignRenderResult, EvidenceKind, EvidenceRef,
    GitAction, GitCommandPayload, GitConflictInfo, GitResult, HeartbeatRequest, HeartbeatResponse,
    KnowledgeCitation, LeaseExtendRequest, LeaseExtendResponse, MergeRunPayload, MergeRunResult,
    OpencodeCapability, OpencodeCommandPayload, OpencodeInvocation, OpencodeResult,
    ProjectRepoContext, PromptCitationScope, PromptPayload, RegisterRequest, RegisterResponse,
    ReviewerOutcome, ReviewerTemplate, RunTaskAttachment, RunTaskFailure, RunTaskFeedback,
    RunTaskLimits, RunTaskPayload, RunTaskProject, RunTaskResult, RunTaskTask, SandboxMode,
    ToolchainInfo, ToolchainPathClass, VerifyEvidence, WORKER_PROTOCOL_VERSION, WorkerArtifactRef,
    WorkerCapabilities, WorkerCapacity, WorkerDesiredState, WorkerErrorEnvelope,
    WorkerEventBatchRequest, WorkerEventBatchResponse, WorkerLoad, WorkerRestartPolicy,
    WorkerRunEvent, WorkerRunEventType, WorkerRuntimeStatus, WorkerUpdateCommandPayload,
    WorkerUpdateResult, WorkerView, WorkerViewStatus,
};
