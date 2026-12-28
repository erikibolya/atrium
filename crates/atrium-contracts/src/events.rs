//! Realtime event envelope, event type registry, payloads, SSE framing and WebSocket frames.
//!
//! # Reconnect and snapshot recovery rules
//!
//! * Event rows are written in the same Postgres transaction as the domain mutation and delivered
//!   at least once. Clients apply events idempotently keyed by `id` and `resource.revision`.
//! * SSE responses use `Content-Type: text/event-stream; charset=utf-8`, send `retry: 3000` on
//!   connect, write `: keepalive` comments every 15 seconds, and frame each event as
//!   `id: <seq>\nevent: <type>\ndata: <envelope JSON>\n\n`.
//! * Reconnect sends `Last-Event-ID: <seq>` (or `?last_event_id=<seq>` only for `EventSource`
//!   fallback without credentials). The server replays retained events with `seq > last` from a
//!   bounded window (minimum 5 minutes / 1000 events per stream).
//! * If the cursor is older than the retained window or the stream reset, the server first emits
//!   `stream.reset` at the current head with `{reason, snapshot_required: true}` and continues
//!   with live events.
//! * Clients treat `stream.reset`, any `seq` gap, or a typed reconnect failure as "refetch the
//!   authoritative snapshot (store `as_of_seq` or `X-Atrium-Stream-Seq`), open the stream with
//!   `Last-Event-ID: as_of_seq`, buffer live events until the snapshot applies, drop events with
//!   `seq <= as_of_seq`, then resume".
//! * WebSocket `GET /api/v1/ws` carries the identical JSON envelope. Inbound frames are
//!   `subscribe`/`unsubscribe`/`ping`; `last_seq` plays the role of `Last-Event-ID`. Worker/agent
//!   tokens are not accepted on realtime streams.
//! * Consumers ignore unknown fields and unknown event types; event types are additive within a
//!   version and open enums are represented as tolerant strings.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

use crate::capture::{CaptureKind, CaptureSource, RoundKind};
use crate::common::{ActorRef, Metadata};
use crate::design::{DesignDecisionKind, DesignStudyStatus};
use crate::domain::{RunStatus, TaskKind, TaskStatus};
use crate::errors::ApiErrorBody;
use crate::ids::{
    AccountId, AgentInstanceId, ArtifactId, AuditEventId, CaptureId, DesignDecisionId,
    DesignStudyId, DesignVariantId, EventId, KnowledgeDocumentId, ProjectId, ReviewDecisionId,
    RoundId, RunId, Sha256Hash, TaskId, TemporaryAgentId, WorkerId,
};
use crate::projects::{ProjectRole, ProjectStatus};
use crate::reviews::{ReviewDecisionSource, ReviewDecisionVerdict};
use crate::scopes::Scope;
use crate::time::Timestamp;
use crate::validation::{ValidationIssue, sort_issues};

/// Event envelope schema version for v1.
pub const EVENT_SCHEMA_VERSION: u32 = 1;
/// SSE retry hint sent on connect, in milliseconds.
pub const SSE_RETRY_MS: u32 = 3000;
/// Interval between SSE `: keepalive` comments, in seconds.
pub const SSE_KEEPALIVE_SECS: u64 = 15;
/// Minimum retained replay window per stream, in events.
pub const MIN_RETAINED_EVENTS: u64 = 1000;
/// Minimum retained replay window per stream, in seconds.
pub const MIN_RETAINED_SECS: u64 = 300;

/// Stream namespace prefix.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum StreamType {
    /// Project event stream (`project:<project_id>`).
    Project,
    /// Account event stream (`account:<account_id>`).
    Account,
    /// Run event stream (`run:<run_id>`).
    Run,
}

impl StreamType {
    /// Returns the stable lowercase prefix.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Account => "account",
            Self::Run => "run",
        }
    }
}

/// Stream identifier string such as `project:0193...` or `account:0193...`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StreamId {
    stream_type: StreamType,
    entity_id: Uuid,
}

impl StreamId {
    /// Creates a project stream id.
    #[must_use]
    pub fn project(project_id: ProjectId) -> Self {
        Self {
            stream_type: StreamType::Project,
            entity_id: project_id.as_uuid(),
        }
    }

    /// Creates an account stream id.
    #[must_use]
    pub fn account(account_id: AccountId) -> Self {
        Self {
            stream_type: StreamType::Account,
            entity_id: account_id.as_uuid(),
        }
    }

    /// Creates a run stream id.
    #[must_use]
    pub fn run(run_id: RunId) -> Self {
        Self {
            stream_type: StreamType::Run,
            entity_id: run_id.as_uuid(),
        }
    }

    /// Returns the stream namespace.
    #[must_use]
    pub const fn stream_type(self) -> StreamType {
        self.stream_type
    }

    /// Returns the entity UUID carried by the stream id.
    #[must_use]
    pub const fn entity_id(self) -> Uuid {
        self.entity_id
    }

    /// Parses `<project|account|run>:<uuidv7>`.
    ///
    /// # Errors
    ///
    /// Returns an error string when the prefix or `UUIDv7` is invalid.
    pub fn parse(value: &str) -> Result<Self, StreamIdError> {
        let Some((prefix, id)) = value.split_once(':') else {
            return Err(StreamIdError);
        };
        let stream_type = match prefix {
            "project" => StreamType::Project,
            "account" => StreamType::Account,
            "run" => StreamType::Run,
            _ => return Err(StreamIdError),
        };
        if !crate::ids::is_canonical_uuid_v7(id) {
            return Err(StreamIdError);
        }
        let entity_id = Uuid::parse_str(id).map_err(|_| StreamIdError)?;
        Ok(Self {
            stream_type,
            entity_id,
        })
    }
}

/// Error returned when parsing a stream id fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StreamIdError;

impl fmt::Display for StreamIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("stream id must be project|account|run:<uuidv7>")
    }
}

impl std::error::Error for StreamIdError {}

impl fmt::Display for StreamId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}:{}",
            self.stream_type.as_str(),
            self.entity_id.hyphenated()
        )
    }
}

impl FromStr for StreamId {
    type Err = StreamIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl Serialize for StreamId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for StreamId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(D::Error::custom)
    }
}

impl JsonSchema for StreamId {
    fn schema_name() -> Cow<'static, str> {
        "StreamId".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::StreamId").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": r"^(project|account|run):[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$",
            "description": "Realtime stream id: project:<project_id>, account:<account_id> or run:<run_id>.",
            "examples": ["project:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00"],
        })
    }
}

/// Known realtime event types in v1 (closed registry; [`EventType`] remains open on the wire).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum KnownEventType {
    /// Stream cursor expired/reset; clients must refetch snapshots.
    #[serde(rename = "stream.reset")]
    StreamReset,
    /// Project created.
    #[serde(rename = "project.created")]
    ProjectCreated,
    /// Project fields updated.
    #[serde(rename = "project.updated")]
    ProjectUpdated,
    /// Project archived.
    #[serde(rename = "project.archived")]
    ProjectArchived,
    /// Archived project activated, including a replacement selected on deletion.
    #[serde(rename = "project.restored")]
    ProjectRestored,
    /// Project removed from the visible lists.
    #[serde(rename = "project.deleted")]
    ProjectDeleted,
    /// Project permanently deleted.
    #[serde(rename = "project.permanently_deleted")]
    ProjectPermanentlyDeleted,
    /// Membership added.
    #[serde(rename = "membership.added")]
    MembershipAdded,
    /// Membership role changed.
    #[serde(rename = "membership.updated")]
    MembershipUpdated,
    /// Membership removed.
    #[serde(rename = "membership.removed")]
    MembershipRemoved,
    /// Token created (metadata/prefix only, never plaintext).
    #[serde(rename = "token.created")]
    TokenCreated,
    /// Token rotated.
    #[serde(rename = "token.rotated")]
    TokenRotated,
    /// Token revoked.
    #[serde(rename = "token.revoked")]
    TokenRevoked,
    /// Task created.
    #[serde(rename = "task.created")]
    TaskCreated,
    /// Task fields updated.
    #[serde(rename = "task.updated")]
    TaskUpdated,
    /// Task removed from the board.
    #[serde(rename = "task.deleted")]
    TaskDeleted,
    /// Task permanently deleted.
    #[serde(rename = "task.permanently_deleted")]
    TaskPermanentlyDeleted,
    /// Task status changed.
    #[serde(rename = "task.status_changed")]
    TaskStatusChanged,
    /// Task retry guidance/feedback metadata updated.
    #[serde(rename = "task.feedback_updated")]
    TaskFeedbackUpdated,
    /// Task unblocked by a human.
    #[serde(rename = "task.unblocked")]
    TaskUnblocked,
    /// Task split into children.
    #[serde(rename = "task.split")]
    TaskSplit,
    /// Run created/claimed.
    #[serde(rename = "run.created")]
    RunCreated,
    /// Run status changed.
    #[serde(rename = "run.status_changed")]
    RunStatusChanged,
    /// Run evidence event summary.
    #[serde(rename = "run.event")]
    RunEvent,
    /// Review decision recorded.
    #[serde(rename = "review.decision")]
    ReviewDecision,
    /// Worker registered.
    #[serde(rename = "worker.registered")]
    WorkerRegistered,
    /// Worker status/presence changed.
    #[serde(rename = "worker.status_changed")]
    WorkerStatusChanged,
    /// Worker build/adapter version is stale.
    #[serde(rename = "worker.stale_build")]
    WorkerStaleBuild,
    /// Artifact metadata created.
    #[serde(rename = "artifact.created")]
    ArtifactCreated,
    /// Project loop state changed.
    #[serde(rename = "loop.updated")]
    LoopUpdated,
    /// Visual capture created.
    #[serde(rename = "capture.created")]
    CaptureCreated,
    /// Visual capture updated.
    #[serde(rename = "capture.updated")]
    CaptureUpdated,
    /// Required Capture inputs can no longer be verified.
    #[serde(rename = "capture.evidence_missing")]
    CaptureEvidenceMissing,
    /// All Capture inputs for the task have been verified again.
    #[serde(rename = "capture.evidence_restored")]
    CaptureEvidenceRestored,
    /// Visual round created.
    #[serde(rename = "round.created")]
    RoundCreated,
    /// Design study created.
    #[serde(rename = "design.study_created")]
    DesignStudyCreated,
    /// Design generation job requested/queued.
    #[serde(rename = "design.generation_requested")]
    DesignGenerationRequested,
    /// Design generation job claimed/started on a worker.
    #[serde(rename = "design.generation_started")]
    DesignGenerationStarted,
    /// Design generation job completed and variants are ready.
    #[serde(rename = "design.generation_completed")]
    DesignGenerationCompleted,
    /// Design generation job failed.
    #[serde(rename = "design.generation_failed")]
    DesignGenerationFailed,
    /// Design generation job cancelled.
    #[serde(rename = "design.generation_cancelled")]
    DesignGenerationCancelled,
    /// Design variant rendered and ready.
    #[serde(rename = "design.variant_ready")]
    DesignVariantReady,
    /// Human design decision recorded.
    #[serde(rename = "design.decision_recorded")]
    DesignDecisionRecorded,
    /// A human selection created a linked implementation task.
    #[serde(rename = "design.handoff_created")]
    DesignHandoffCreated,
    /// Required references for a linked implementation became unavailable.
    #[serde(rename = "design.handoff_pending_rebuild")]
    DesignHandoffPendingRebuild,
    /// The approved references are available again.
    #[serde(rename = "design.handoff_restored")]
    DesignHandoffRestored,
    /// Knowledge document proposed.
    #[serde(rename = "knowledge.proposed")]
    KnowledgeProposed,
    /// Knowledge document activated.
    #[serde(rename = "knowledge.activated")]
    KnowledgeActivated,
    /// Knowledge document superseded.
    #[serde(rename = "knowledge.superseded")]
    KnowledgeSuperseded,
    /// Knowledge document approved/activated by a human.
    #[serde(rename = "knowledge.approved")]
    KnowledgeApproved,
    /// Knowledge document rejected by a human.
    #[serde(rename = "knowledge.rejected")]
    KnowledgeRejected,
    /// Knowledge guideline curated by the trusted auto-curator.
    #[serde(rename = "knowledge.curated")]
    KnowledgeCurated,
    /// Budget state/spend updated.
    #[serde(rename = "budget.updated")]
    BudgetUpdated,
    /// Budget exhausted.
    #[serde(rename = "budget.exhausted")]
    BudgetExhausted,
    /// Task started waiting for budget/boost/rollover.
    #[serde(rename = "budget.wait_started")]
    BudgetWaitStarted,
    /// Task budget wait cleared.
    #[serde(rename = "budget.wait_cleared")]
    BudgetWaitCleared,
    /// Temporary boost granted.
    #[serde(rename = "budget.boost_granted")]
    BudgetBoostGranted,
    /// Temporary boost revoked.
    #[serde(rename = "budget.boost_revoked")]
    BudgetBoostRevoked,
    /// Temporary boost expired.
    #[serde(rename = "budget.boost_expired")]
    BudgetBoostExpired,
    /// Run spend recorded in the ledger.
    #[serde(rename = "budget.spend_recorded")]
    BudgetSpendRecorded,
    /// Audit event recorded summary (redacted).
    #[serde(rename = "audit.created")]
    AuditCreated,
    /// Structured audit report created.
    #[serde(rename = "audit.report_created")]
    AuditReportCreated,
    /// Remediation tasks generated from an audit report.
    #[serde(rename = "audit.remediation_created")]
    AuditRemediationCreated,
    /// An audit finding was dismissed with a bounded reason.
    #[serde(rename = "audit.finding_dismissed")]
    AuditFindingDismissed,
    /// A dismissed audit finding was restored to open.
    #[serde(rename = "audit.finding_restored")]
    AuditFindingRestored,
    /// Audit request and audit task were created with creation controls.
    #[serde(rename = "audit.request_created")]
    AuditRequestCreated,
    /// Supervisor published an immutable scheduling plan.
    #[serde(rename = "supervisor.plan_published")]
    SupervisorPlanPublished,
    /// Supervisor queue started.
    #[serde(rename = "supervisor.queue_started")]
    SupervisorQueueStarted,
    /// Supervisor queue stopped (empty).
    #[serde(rename = "supervisor.queue_stopped")]
    SupervisorQueueStopped,
    /// Supervisor cancelled a queued command (budget wait).
    #[serde(rename = "supervisor.command_cancelled")]
    SupervisorCommandCancelled,
    /// Project loop drained to zero active leases.
    #[serde(rename = "supervisor.project_drained")]
    SupervisorProjectDrained,
    /// Deploy-wide drain started.
    #[serde(rename = "supervisor.deploy_drain_started")]
    SupervisorDeployDrainStarted,
    /// Deploy-wide drain completed.
    #[serde(rename = "supervisor.deploy_drain_drained")]
    SupervisorDeployDrainDrained,
    /// Deploy-wide drain timed out.
    #[serde(rename = "supervisor.deploy_drain_timed_out")]
    SupervisorDeployDrainTimedOut,
    /// Deploy-wide drain resumed.
    #[serde(rename = "supervisor.deploy_drain_resumed")]
    SupervisorDeployDrainResumed,
    /// Long-waiting Ready work opened a supervisor incident.
    #[serde(rename = "supervisor.ready_incident_opened")]
    SupervisorReadyIncidentOpened,
    /// Long-waiting Ready work incident resolved automatically.
    #[serde(rename = "supervisor.ready_incident_resolved")]
    SupervisorReadyIncidentResolved,
    /// Worker update requested.
    #[serde(rename = "worker.update_requested")]
    WorkerUpdateRequested,
    /// Worker update verified.
    #[serde(rename = "worker.update_verified")]
    WorkerUpdateVerified,
    /// Worker update draining active work.
    #[serde(rename = "worker.update_draining")]
    WorkerUpdateDraining,
    /// Worker update installed.
    #[serde(rename = "worker.update_installed")]
    WorkerUpdateInstalled,
    /// Worker restarted on the new build.
    #[serde(rename = "worker.update_restarted")]
    WorkerUpdateRestarted,
    /// Worker update failed.
    #[serde(rename = "worker.update_failed")]
    WorkerUpdateFailed,
    /// Checkout sync job requested.
    #[serde(rename = "checkout.sync_requested")]
    CheckoutSyncRequested,
    /// Checkout sync completed.
    #[serde(rename = "checkout.sync_completed")]
    CheckoutSyncCompleted,
    /// Checkout sync skipped (no remote).
    #[serde(rename = "checkout.sync_skipped")]
    CheckoutSyncSkipped,
    /// Checkout sync failed.
    #[serde(rename = "checkout.sync_failed")]
    CheckoutSyncFailed,
    /// Checkout sync retry scheduled.
    #[serde(rename = "checkout.sync_retry_scheduled")]
    CheckoutSyncRetryScheduled,
    /// Environment created.
    #[serde(rename = "environment.created")]
    EnvironmentCreated,
    /// Environment updated.
    #[serde(rename = "environment.updated")]
    EnvironmentUpdated,
    /// Environment deleted.
    #[serde(rename = "environment.deleted")]
    EnvironmentDeleted,
    /// Environment deployment status changed or provider-confirmed.
    #[serde(rename = "environment.deployment_status_changed")]
    EnvironmentDeploymentStatusChanged,
    /// An existing push workflow, image or readiness check changed.
    #[serde(rename = "environment.push_observed")]
    EnvironmentPushObserved,
    /// Environment beta candidate manifest frozen.
    #[serde(rename = "environment.candidate_created")]
    EnvironmentCandidateCreated,
}

impl KnownEventType {
    /// Every known event type in registration order.
    pub const ALL: &'static [Self] = &[
        Self::StreamReset,
        Self::ProjectCreated,
        Self::ProjectUpdated,
        Self::ProjectArchived,
        Self::ProjectRestored,
        Self::ProjectDeleted,
        Self::ProjectPermanentlyDeleted,
        Self::MembershipAdded,
        Self::MembershipUpdated,
        Self::MembershipRemoved,
        Self::TokenCreated,
        Self::TokenRotated,
        Self::TokenRevoked,
        Self::TaskCreated,
        Self::TaskUpdated,
        Self::TaskDeleted,
        Self::TaskPermanentlyDeleted,
        Self::TaskStatusChanged,
        Self::TaskFeedbackUpdated,
        Self::TaskUnblocked,
        Self::TaskSplit,
        Self::RunCreated,
        Self::RunStatusChanged,
        Self::RunEvent,
        Self::ReviewDecision,
        Self::WorkerRegistered,
        Self::WorkerStatusChanged,
        Self::WorkerStaleBuild,
        Self::ArtifactCreated,
        Self::LoopUpdated,
        Self::CaptureCreated,
        Self::CaptureUpdated,
        Self::CaptureEvidenceMissing,
        Self::CaptureEvidenceRestored,
        Self::RoundCreated,
        Self::DesignStudyCreated,
        Self::DesignGenerationRequested,
        Self::DesignGenerationStarted,
        Self::DesignGenerationCompleted,
        Self::DesignGenerationFailed,
        Self::DesignGenerationCancelled,
        Self::DesignVariantReady,
        Self::DesignDecisionRecorded,
        Self::DesignHandoffCreated,
        Self::DesignHandoffPendingRebuild,
        Self::DesignHandoffRestored,
        Self::KnowledgeProposed,
        Self::KnowledgeActivated,
        Self::KnowledgeSuperseded,
        Self::KnowledgeApproved,
        Self::KnowledgeRejected,
        Self::KnowledgeCurated,
        Self::BudgetUpdated,
        Self::BudgetExhausted,
        Self::BudgetWaitStarted,
        Self::BudgetWaitCleared,
        Self::BudgetBoostGranted,
        Self::BudgetBoostRevoked,
        Self::BudgetBoostExpired,
        Self::BudgetSpendRecorded,
        Self::AuditCreated,
        Self::AuditReportCreated,
        Self::AuditRemediationCreated,
        Self::AuditFindingDismissed,
        Self::AuditFindingRestored,
        Self::AuditRequestCreated,
        Self::SupervisorPlanPublished,
        Self::SupervisorQueueStarted,
        Self::SupervisorQueueStopped,
        Self::SupervisorCommandCancelled,
        Self::SupervisorProjectDrained,
        Self::SupervisorDeployDrainStarted,
        Self::SupervisorDeployDrainDrained,
        Self::SupervisorDeployDrainTimedOut,
        Self::SupervisorDeployDrainResumed,
        Self::SupervisorReadyIncidentOpened,
        Self::SupervisorReadyIncidentResolved,
        Self::WorkerUpdateRequested,
        Self::WorkerUpdateVerified,
        Self::WorkerUpdateDraining,
        Self::WorkerUpdateInstalled,
        Self::WorkerUpdateRestarted,
        Self::WorkerUpdateFailed,
        Self::CheckoutSyncRequested,
        Self::CheckoutSyncCompleted,
        Self::CheckoutSyncSkipped,
        Self::CheckoutSyncFailed,
        Self::CheckoutSyncRetryScheduled,
        Self::EnvironmentCreated,
        Self::EnvironmentUpdated,
        Self::EnvironmentDeleted,
        Self::EnvironmentDeploymentStatusChanged,
        Self::EnvironmentPushObserved,
        Self::EnvironmentCandidateCreated,
    ];

    /// Returns the stable dotted lowercase wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StreamReset => "stream.reset",
            Self::ProjectCreated => "project.created",
            Self::ProjectUpdated => "project.updated",
            Self::ProjectArchived => "project.archived",
            Self::ProjectRestored => "project.restored",
            Self::ProjectDeleted => "project.deleted",
            Self::ProjectPermanentlyDeleted => "project.permanently_deleted",
            Self::MembershipAdded => "membership.added",
            Self::MembershipUpdated => "membership.updated",
            Self::MembershipRemoved => "membership.removed",
            Self::TokenCreated => "token.created",
            Self::TokenRotated => "token.rotated",
            Self::TokenRevoked => "token.revoked",
            Self::TaskCreated => "task.created",
            Self::TaskUpdated => "task.updated",
            Self::TaskDeleted => "task.deleted",
            Self::TaskPermanentlyDeleted => "task.permanently_deleted",
            Self::TaskStatusChanged => "task.status_changed",
            Self::TaskFeedbackUpdated => "task.feedback_updated",
            Self::TaskUnblocked => "task.unblocked",
            Self::TaskSplit => "task.split",
            Self::RunCreated => "run.created",
            Self::RunStatusChanged => "run.status_changed",
            Self::RunEvent => "run.event",
            Self::ReviewDecision => "review.decision",
            Self::WorkerRegistered => "worker.registered",
            Self::WorkerStatusChanged => "worker.status_changed",
            Self::WorkerStaleBuild => "worker.stale_build",
            Self::ArtifactCreated => "artifact.created",
            Self::LoopUpdated => "loop.updated",
            Self::CaptureCreated => "capture.created",
            Self::CaptureUpdated => "capture.updated",
            Self::CaptureEvidenceMissing => "capture.evidence_missing",
            Self::CaptureEvidenceRestored => "capture.evidence_restored",
            Self::RoundCreated => "round.created",
            Self::DesignStudyCreated => "design.study_created",
            Self::DesignGenerationRequested => "design.generation_requested",
            Self::DesignGenerationStarted => "design.generation_started",
            Self::DesignGenerationCompleted => "design.generation_completed",
            Self::DesignGenerationFailed => "design.generation_failed",
            Self::DesignGenerationCancelled => "design.generation_cancelled",
            Self::DesignVariantReady => "design.variant_ready",
            Self::DesignDecisionRecorded => "design.decision_recorded",
            Self::DesignHandoffCreated => "design.handoff_created",
            Self::DesignHandoffPendingRebuild => "design.handoff_pending_rebuild",
            Self::DesignHandoffRestored => "design.handoff_restored",
            Self::KnowledgeProposed => "knowledge.proposed",
            Self::KnowledgeActivated => "knowledge.activated",
            Self::KnowledgeSuperseded => "knowledge.superseded",
            Self::KnowledgeApproved => "knowledge.approved",
            Self::KnowledgeRejected => "knowledge.rejected",
            Self::KnowledgeCurated => "knowledge.curated",
            Self::BudgetUpdated => "budget.updated",
            Self::BudgetExhausted => "budget.exhausted",
            Self::BudgetWaitStarted => "budget.wait_started",
            Self::BudgetWaitCleared => "budget.wait_cleared",
            Self::BudgetBoostGranted => "budget.boost_granted",
            Self::BudgetBoostRevoked => "budget.boost_revoked",
            Self::BudgetBoostExpired => "budget.boost_expired",
            Self::BudgetSpendRecorded => "budget.spend_recorded",
            Self::AuditCreated => "audit.created",
            Self::AuditReportCreated => "audit.report_created",
            Self::AuditRemediationCreated => "audit.remediation_created",
            Self::AuditFindingDismissed => "audit.finding_dismissed",
            Self::AuditFindingRestored => "audit.finding_restored",
            Self::AuditRequestCreated => "audit.request_created",
            Self::SupervisorPlanPublished => "supervisor.plan_published",
            Self::SupervisorQueueStarted => "supervisor.queue_started",
            Self::SupervisorQueueStopped => "supervisor.queue_stopped",
            Self::SupervisorCommandCancelled => "supervisor.command_cancelled",
            Self::SupervisorProjectDrained => "supervisor.project_drained",
            Self::SupervisorDeployDrainStarted => "supervisor.deploy_drain_started",
            Self::SupervisorDeployDrainDrained => "supervisor.deploy_drain_drained",
            Self::SupervisorDeployDrainTimedOut => "supervisor.deploy_drain_timed_out",
            Self::SupervisorDeployDrainResumed => "supervisor.deploy_drain_resumed",
            Self::SupervisorReadyIncidentOpened => "supervisor.ready_incident_opened",
            Self::SupervisorReadyIncidentResolved => "supervisor.ready_incident_resolved",
            Self::WorkerUpdateRequested => "worker.update_requested",
            Self::WorkerUpdateVerified => "worker.update_verified",
            Self::WorkerUpdateDraining => "worker.update_draining",
            Self::WorkerUpdateInstalled => "worker.update_installed",
            Self::WorkerUpdateRestarted => "worker.update_restarted",
            Self::WorkerUpdateFailed => "worker.update_failed",
            Self::CheckoutSyncRequested => "checkout.sync_requested",
            Self::CheckoutSyncCompleted => "checkout.sync_completed",
            Self::CheckoutSyncSkipped => "checkout.sync_skipped",
            Self::CheckoutSyncFailed => "checkout.sync_failed",
            Self::CheckoutSyncRetryScheduled => "checkout.sync_retry_scheduled",
            Self::EnvironmentCreated => "environment.created",
            Self::EnvironmentUpdated => "environment.updated",
            Self::EnvironmentDeleted => "environment.deleted",
            Self::EnvironmentDeploymentStatusChanged => "environment.deployment_status_changed",
            Self::EnvironmentPushObserved => "environment.push_observed",
            Self::EnvironmentCandidateCreated => "environment.candidate_created",
        }
    }

    /// Returns the current payload schema version for this event type.
    #[must_use]
    pub const fn version(self) -> u32 {
        EVENT_SCHEMA_VERSION
    }

    /// Maps a wire string to a known type when it exists.
    #[must_use]
    pub fn from_wire(value: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|event_type| event_type.as_str() == value)
    }
}

impl fmt::Display for KnownEventType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<KnownEventType> for EventType {
    fn from(value: KnownEventType) -> Self {
        Self(value.as_str().to_owned())
    }
}

/// Open event type string; unknown future event types are preserved rather than rejected.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EventType(String);

impl EventType {
    /// Creates an event type from a non-empty dotted string.
    ///
    /// # Errors
    ///
    /// Returns an error when the value is empty, too long or contains whitespace/control chars.
    pub fn parse(value: &str) -> Result<Self, EventTypeError> {
        if value.is_empty()
            || value.len() > 128
            || !value.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.' || byte == b'_'
            })
        {
            return Err(EventTypeError);
        }
        Ok(Self(value.to_owned()))
    }

    /// Returns the wire event type string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the known registry entry when recognized.
    #[must_use]
    pub fn known(&self) -> Option<KnownEventType> {
        KnownEventType::from_wire(&self.0)
    }
}

/// Error returned when constructing an invalid [`EventType`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EventTypeError;

impl fmt::Display for EventTypeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("event type must be lowercase dotted identifier text")
    }
}

impl std::error::Error for EventTypeError {}

impl fmt::Display for EventType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for EventType {
    type Err = EventTypeError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl JsonSchema for EventType {
    fn schema_name() -> Cow<'static, str> {
        "EventType".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::EventType").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        let known: Vec<&str> = KnownEventType::ALL
            .iter()
            .map(|event_type| event_type.as_str())
            .collect();
        json_schema!({
            "type": "string",
            "minLength": 1,
            "maxLength": 128,
            "pattern": r"^[a-z0-9][a-z0-9._]*$",
            "description": "Event type (<entity>.<past_tense_verb>). Open enum: unknown future types must be tolerated.",
            "examples": known,
            "x-atrium-known-types": known,
        })
    }
}

/// Entity reference attached to an event envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EventResource {
    /// Resource kind (`task`, `run`, `project`, `worker`, `capture`, `design_study`, ...).
    pub kind: String,
    /// Resource id or stable key.
    pub id: String,
    /// Resulting resource revision when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
}

/// Versioned realtime event envelope.
///
/// `P` is the typed payload struct for the event type; use `serde_json::Value` when consuming
/// unknown/future event types (`EventEnvelope<serde_json::Value>`). Consumers ignore unknown
/// fields and unknown event types.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EventEnvelope<P = serde_json::Value> {
    /// Event `UUIDv7`.
    pub id: EventId,
    /// Strictly increasing sequence per stream.
    pub seq: u64,
    /// Stream id (`project:<id>`, `account:<id>` or `run:<id>`).
    pub stream_id: StreamId,
    /// Event type string (`<entity>.<verb>`).
    #[serde(rename = "type")]
    pub event_type: EventType,
    /// Event payload schema version (starts at 1).
    pub version: u32,
    /// Owning project; null only on account/global streams.
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    /// Timestamp when the event occurred.
    pub occurred_at: Timestamp,
    /// Actor descriptor.
    pub actor: ActorRef,
    /// Entity the event concerns, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<EventResource>,
    /// Event-specific payload.
    pub payload: P,
}

impl<P> EventEnvelope<P> {
    /// Creates an envelope with version 1 and no resource reference.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: EventId,
        seq: u64,
        stream_id: StreamId,
        event_type: impl Into<EventType>,
        project_id: Option<ProjectId>,
        occurred_at: Timestamp,
        actor: ActorRef,
        payload: P,
    ) -> Self {
        Self {
            id,
            seq,
            stream_id,
            event_type: event_type.into(),
            version: EVENT_SCHEMA_VERSION,
            project_id,
            occurred_at,
            actor,
            resource: None,
            payload,
        }
    }

    /// Attaches a resource descriptor.
    #[must_use]
    pub fn with_resource(mut self, resource: EventResource) -> Self {
        self.resource = Some(resource);
        self
    }

    /// Validates structural envelope invariants.
    ///
    /// # Errors
    ///
    /// Returns sorted validation issues for version, stream/project consistency or missing actor.
    pub fn validate_envelope(&self) -> Result<(), Vec<ValidationIssue>> {
        let mut issues = Vec::new();
        if self.version == 0 {
            issues.push(ValidationIssue::body(
                "/version",
                "out_of_range",
                "Event version must be at least 1.",
            ));
        }
        if self.seq == 0 {
            issues.push(ValidationIssue::body(
                "/seq",
                "out_of_range",
                "Event sequence must be at least 1.",
            ));
        }
        if self.stream_id.stream_type() == StreamType::Project {
            match self.project_id {
                Some(project_id) if self.stream_id.entity_id() == project_id.as_uuid() => {}
                _ => issues.push(ValidationIssue::body(
                    "/project_id",
                    "conflict",
                    "Project stream events must carry the matching project_id.",
                )),
            }
        }
        if self.actor.id.is_empty() {
            issues.push(ValidationIssue::body(
                "/actor/id",
                "required",
                "Actor id must not be empty.",
            ));
        }
        if issues.is_empty() {
            Ok(())
        } else {
            sort_issues(&mut issues);
            Err(issues)
        }
    }
}

/// Realtime event envelope with an untyped JSON payload for tolerant consumption.
pub type RawEventEnvelope = EventEnvelope<serde_json::Value>;

/// Payload of a `stream.reset` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StreamResetPayload {
    /// Why the stream was reset.
    pub reason: StreamResetReason,
    /// Clients must refetch authoritative snapshots before resuming.
    pub snapshot_required: bool,
}

/// Reason for a `stream.reset` event.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum StreamResetReason {
    /// Client cursor is older than the retained replay window.
    CursorExpired,
    /// Server restarted or data was reset.
    StreamReset,
}

/// Project mutation payload (`project.updated` carries changed fields only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectEventPayload {
    /// New project name when changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// New slug when changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    /// New status when changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<ProjectStatus>,
    /// Archived timestamp for archive events.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<Timestamp>,
    /// Changed field names.
    #[serde(default)]
    pub changed_fields: Vec<String>,
}

/// Membership mutation payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MembershipEventPayload {
    /// Account affected.
    pub account_id: AccountId,
    /// Project role after the change (for removals, the previous role).
    pub role: ProjectRole,
    /// Changed field names.
    #[serde(default)]
    pub changed_fields: Vec<String>,
}

/// Token kind in token lifecycle events.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum TokenKind {
    /// Personal access token.
    Pat,
    /// Agent token.
    AgentToken,
}

/// Token lifecycle payload; carries metadata/prefix only, never plaintext or hashes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TokenEventPayload {
    /// Token kind.
    pub token_kind: TokenKind,
    /// Token metadata id.
    pub token_id: String,
    /// Token display name.
    pub name: String,
    /// Non-secret display prefix.
    pub token_prefix: String,
    /// Scopes granted.
    #[serde(default)]
    pub scopes: Vec<Scope>,
    /// Read-only flag for PATs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only: Option<bool>,
}

/// Task created payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskCreatedPayload {
    /// Task title.
    pub title: String,
    /// Task kind.
    pub kind: TaskKind,
    /// Initial status.
    pub status: TaskStatus,
    /// Priority.
    pub priority: i32,
    /// Parent goal when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<TaskId>,
}

/// Task identifier shared by soft and permanent deletion events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskDeletedPayload {
    /// Task to remove from local snapshots.
    pub task_id: TaskId,
}

/// Availability of all required Capture inputs for a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CaptureEvidencePayload {
    /// Task whose claim or review was affected.
    pub task_id: TaskId,
    /// True until the required inputs have been restored and verified.
    pub missing: bool,
}

/// Task updated payload (changed fields only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskUpdatedPayload {
    /// New title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// New status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<TaskStatus>,
    /// New priority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i32>,
    /// New kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<TaskKind>,
    /// New parent id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<TaskId>,
    /// New role key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Changed field names.
    #[serde(default)]
    pub changed_fields: Vec<String>,
}

/// Task status transition payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskStatusChangedPayload {
    /// Previous status.
    pub from_status: TaskStatus,
    /// New status.
    pub to_status: TaskStatus,
    /// Block/needs-attention reason when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Run created payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunCreatedPayload {
    /// Task id.
    pub task_id: TaskId,
    /// Attempt number starting at 1.
    pub attempt_number: u32,
    /// Initial status.
    pub status: RunStatus,
    /// Assigned permanent roster agent, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<AgentInstanceId>,
    /// Assigned temporary externalist agent, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporary_agent_id: Option<TemporaryAgentId>,
}

/// Run status changed payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunStatusChangedPayload {
    /// Task containing the run, absent from older events.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Previous status.
    pub from_status: RunStatus,
    /// New status.
    pub to_status: RunStatus,
    /// Failure class when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_class: Option<crate::domain::FailureClass>,
    /// Failure reason when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<crate::domain::FailureReason>,
}

/// Run evidence event summary payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunEventPayload {
    /// Run id.
    pub run_id: RunId,
    /// Associated task on server-generated evidence events.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Bounded event summary type (`run.log`, `run.progress`, ...).
    pub event_type: EventType,
    /// Bounded summary text or reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Assigned permanent roster agent, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<AgentInstanceId>,
    /// Assigned temporary externalist agent, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporary_agent_id: Option<TemporaryAgentId>,
}

/// Review decision payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewDecisionPayload {
    /// Decision id.
    pub decision_id: ReviewDecisionId,
    /// Run id.
    pub run_id: RunId,
    /// Task id.
    pub task_id: TaskId,
    /// Decision source.
    pub source: ReviewDecisionSource,
    /// Decision verdict.
    pub verdict: ReviewDecisionVerdict,
    /// Canonical feedback signature when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback_signature: Option<String>,
}

/// Worker lifecycle status payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerEventPayload {
    /// Worker id.
    pub worker_id: WorkerId,
    /// Worker name.
    pub name: String,
    /// Worker version.
    pub version: String,
    /// Build commit.
    pub build_commit: String,
    /// Current status string.
    pub status: String,
    /// Stale-build flag for `worker.stale_build` events.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale_build: Option<bool>,
}

/// Artifact created payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ArtifactCreatedPayload {
    /// Artifact id.
    pub artifact_id: ArtifactId,
    /// Optional artifact kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Lowercase MIME type.
    pub mime: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// Content hash.
    pub sha256: Sha256Hash,
    /// Linked task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Linked run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
}

/// Project loop state updated payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LoopUpdatedPayload {
    /// New loop state.
    pub state: crate::ops::ProjectLoopState,
    /// Machine-readable reason for an automatic configuration/auth pause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_reason: Option<String>,
    /// Bounded human-readable explanation/next step for an automatic pause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_detail: Option<String>,
    /// Account that changed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<AccountId>,
    /// Typed stop or pause reason, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<crate::ops::ProjectLoopStopReason>,
    /// Bounded human-readable stop/pause detail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_detail: Option<String>,
    /// When the loop was stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_at: Option<Timestamp>,
    /// Optional wall-clock loop deadline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_at: Option<Timestamp>,
}

/// Capture created/updated payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CaptureEventPayload {
    /// Capture id.
    pub capture_id: CaptureId,
    /// Capture kind.
    pub kind: CaptureKind,
    /// Capture source.
    pub source: CaptureSource,
    /// Linked round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_id: Option<RoundId>,
    /// Linked task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Linked run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
}

/// Visual round created payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RoundCreatedPayload {
    /// Round id.
    pub round_id: RoundId,
    /// Capture id.
    pub capture_id: CaptureId,
    /// Round kind.
    pub kind: RoundKind,
    /// Monotonic round number.
    pub round_number: u32,
    /// Linked task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Linked run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
}

/// Design study created payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignStudyEventPayload {
    /// Study id.
    pub study_id: DesignStudyId,
    /// Backing task id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Study status.
    pub status: DesignStudyStatus,
}

/// Design variant ready payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignVariantReadyPayload {
    /// Study id.
    pub study_id: DesignStudyId,
    /// Variant id.
    pub variant_id: DesignVariantId,
    /// Variant display name.
    pub name: String,
}

/// Design decision recorded payload (human-only decisions).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignDecisionEventPayload {
    /// Decision id.
    pub decision_id: DesignDecisionId,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Variant id when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<DesignVariantId>,
    /// Decision kind.
    pub decision: DesignDecisionKind,
    /// Implementation task created after approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implementation_task_id: Option<TaskId>,
}

/// Knowledge scope kind.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeScope {
    /// Project-wide knowledge document.
    Project,
    /// Role-scoped knowledge document.
    Role,
}

/// Knowledge document proposed payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KnowledgeProposedPayload {
    /// Document id.
    pub document_id: KnowledgeDocumentId,
    /// Scope.
    pub scope: KnowledgeScope,
    /// Stable key when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Title.
    pub title: String,
}

/// Knowledge document activated payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KnowledgeActivatedPayload {
    /// Document id.
    pub document_id: KnowledgeDocumentId,
    /// Scope.
    pub scope: KnowledgeScope,
    /// Stable key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Activated revision/version number.
    pub version: u32,
}

/// Knowledge document superseded payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KnowledgeSupersededPayload {
    /// Superseded document id.
    pub document_id: KnowledgeDocumentId,
    /// Replacing document id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<KnowledgeDocumentId>,
}

/// Budget scope.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BudgetScope {
    /// Per-task budget.
    Task,
    /// Per-project budget.
    Project,
    /// Daily global/project budget bucket.
    Daily,
}

/// Budget updated payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetUpdatedPayload {
    /// Scope updated.
    pub scope: BudgetScope,
    /// Configured limit in micro-units when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_micros: Option<u64>,
    /// Spend observed in micro-units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spent_micros: Option<u64>,
}

/// Budget exhausted payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetExhaustedPayload {
    /// Exhausted scope.
    pub scope: BudgetScope,
    /// Limit in micro-units.
    pub limit_micros: u64,
    /// Spend in micro-units.
    pub spent_micros: u64,
}

/// Budget boost expired payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetBoostExpiredPayload {
    /// Boost identifier.
    pub boost_id: String,
    /// Released capacity slots.
    pub released_slots: u32,
}

/// Audit event realtime summary payload (redacted, no secrets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditCreatedPayload {
    /// Audit event id.
    pub audit_event_id: AuditEventId,
    /// Audit action key.
    pub action: String,
    /// Outcome.
    pub outcome: crate::ops::AuditOutcome,
}

/// Generic bounded/redacted payload for additive supervisor/update/checkout events.
///
/// Individual event families carry their own documented bounded fields; this schema keeps the
/// event catalog complete without tightening additive payloads into breaking shapes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OpsEventPayload {
    /// Redacted, bounded event fields.
    #[serde(flatten)]
    pub fields: Metadata,
}

/// Event catalog entry mapping a known type to its version and payload schema name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EventCatalogEntry {
    /// Known event type.
    pub event_type: KnownEventType,
    /// Payload schema version.
    pub version: u32,
    /// Payload schema type name (or `serde_json::Value` for untyped payloads).
    pub payload_schema: &'static str,
}

/// Deterministic event type registry used by schema export and tests.
pub const EVENT_CATALOG: &[EventCatalogEntry] = &[
    EventCatalogEntry {
        event_type: KnownEventType::StreamReset,
        version: 1,
        payload_schema: "StreamResetPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::ProjectCreated,
        version: 1,
        payload_schema: "ProjectEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::ProjectUpdated,
        version: 1,
        payload_schema: "ProjectEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::ProjectArchived,
        version: 1,
        payload_schema: "ProjectEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::ProjectRestored,
        version: 1,
        payload_schema: "ProjectEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::ProjectDeleted,
        version: 1,
        payload_schema: "ProjectEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::ProjectPermanentlyDeleted,
        version: 1,
        payload_schema: "ProjectEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::MembershipAdded,
        version: 1,
        payload_schema: "MembershipEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::MembershipUpdated,
        version: 1,
        payload_schema: "MembershipEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::MembershipRemoved,
        version: 1,
        payload_schema: "MembershipEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::TokenCreated,
        version: 1,
        payload_schema: "TokenEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::TokenRotated,
        version: 1,
        payload_schema: "TokenEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::TokenRevoked,
        version: 1,
        payload_schema: "TokenEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::TaskCreated,
        version: 1,
        payload_schema: "TaskCreatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::TaskUpdated,
        version: 1,
        payload_schema: "TaskUpdatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::TaskDeleted,
        version: 1,
        payload_schema: "TaskDeletedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::TaskPermanentlyDeleted,
        version: 1,
        payload_schema: "TaskDeletedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::TaskStatusChanged,
        version: 1,
        payload_schema: "TaskStatusChangedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::TaskFeedbackUpdated,
        version: 1,
        payload_schema: "TaskFeedbackUpdatedEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::TaskUnblocked,
        version: 1,
        payload_schema: "TaskUnblockedEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::TaskSplit,
        version: 1,
        payload_schema: "TaskSplitEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::RunCreated,
        version: 1,
        payload_schema: "RunCreatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::RunStatusChanged,
        version: 1,
        payload_schema: "RunStatusChangedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::RunEvent,
        version: 1,
        payload_schema: "RunEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::ReviewDecision,
        version: 1,
        payload_schema: "ReviewDecisionPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::WorkerRegistered,
        version: 1,
        payload_schema: "WorkerEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::WorkerStatusChanged,
        version: 1,
        payload_schema: "WorkerEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::WorkerStaleBuild,
        version: 1,
        payload_schema: "WorkerEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::ArtifactCreated,
        version: 1,
        payload_schema: "ArtifactCreatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::LoopUpdated,
        version: 1,
        payload_schema: "LoopUpdatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::CaptureCreated,
        version: 1,
        payload_schema: "CaptureEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::CaptureUpdated,
        version: 1,
        payload_schema: "CaptureEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::CaptureEvidenceMissing,
        version: 1,
        payload_schema: "CaptureEvidencePayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::CaptureEvidenceRestored,
        version: 1,
        payload_schema: "CaptureEvidencePayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::RoundCreated,
        version: 1,
        payload_schema: "RoundCreatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::DesignStudyCreated,
        version: 1,
        payload_schema: "DesignStudyEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::DesignGenerationRequested,
        version: 1,
        payload_schema: "DesignGenerationJobEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::DesignGenerationStarted,
        version: 1,
        payload_schema: "DesignGenerationJobEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::DesignGenerationCompleted,
        version: 1,
        payload_schema: "DesignGenerationJobEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::DesignGenerationFailed,
        version: 1,
        payload_schema: "DesignGenerationJobEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::DesignGenerationCancelled,
        version: 1,
        payload_schema: "DesignGenerationJobEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::DesignVariantReady,
        version: 1,
        payload_schema: "DesignVariantReadyPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::DesignDecisionRecorded,
        version: 1,
        payload_schema: "DesignDecisionEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::DesignHandoffCreated,
        version: 1,
        payload_schema: "DesignHandoffEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::DesignHandoffPendingRebuild,
        version: 1,
        payload_schema: "DesignHandoffEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::DesignHandoffRestored,
        version: 1,
        payload_schema: "DesignHandoffEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::KnowledgeProposed,
        version: 1,
        payload_schema: "KnowledgeProposedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::KnowledgeActivated,
        version: 1,
        payload_schema: "KnowledgeActivatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::KnowledgeSuperseded,
        version: 1,
        payload_schema: "KnowledgeSupersededPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::KnowledgeApproved,
        version: 1,
        payload_schema: "KnowledgeActivatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::KnowledgeRejected,
        version: 1,
        payload_schema: "KnowledgeActivatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::KnowledgeCurated,
        version: 1,
        payload_schema: "KnowledgeActivatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::BudgetUpdated,
        version: 1,
        payload_schema: "BudgetUpdatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::BudgetExhausted,
        version: 1,
        payload_schema: "BudgetExhaustedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::BudgetWaitStarted,
        version: 1,
        payload_schema: "BudgetWaitStartedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::BudgetWaitCleared,
        version: 1,
        payload_schema: "BudgetWaitClearedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::BudgetBoostGranted,
        version: 1,
        payload_schema: "BudgetBoostGrantedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::BudgetBoostRevoked,
        version: 1,
        payload_schema: "BudgetBoostRevokedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::BudgetBoostExpired,
        version: 1,
        payload_schema: "BudgetBoostExpiredPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::BudgetSpendRecorded,
        version: 1,
        payload_schema: "BudgetSpendRecordedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::AuditCreated,
        version: 1,
        payload_schema: "AuditCreatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::AuditReportCreated,
        version: 1,
        payload_schema: "AuditReportCreatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::AuditRemediationCreated,
        version: 1,
        payload_schema: "AuditRemediationCreatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::AuditFindingDismissed,
        version: 1,
        payload_schema: "AuditFindingDismissedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::AuditFindingRestored,
        version: 1,
        payload_schema: "AuditFindingRestoredPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::AuditRequestCreated,
        version: 1,
        payload_schema: "AuditRequestCreatedPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::SupervisorPlanPublished,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::SupervisorQueueStarted,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::SupervisorQueueStopped,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::SupervisorCommandCancelled,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::SupervisorProjectDrained,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::SupervisorDeployDrainStarted,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::SupervisorDeployDrainDrained,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::SupervisorDeployDrainTimedOut,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::SupervisorDeployDrainResumed,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::SupervisorReadyIncidentOpened,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::SupervisorReadyIncidentResolved,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::WorkerUpdateRequested,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::WorkerUpdateVerified,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::WorkerUpdateDraining,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::WorkerUpdateInstalled,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::WorkerUpdateRestarted,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::WorkerUpdateFailed,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::CheckoutSyncRequested,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::CheckoutSyncCompleted,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::CheckoutSyncSkipped,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::CheckoutSyncFailed,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::CheckoutSyncRetryScheduled,
        version: 1,
        payload_schema: "OpsEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::EnvironmentCreated,
        version: 1,
        payload_schema: "EnvironmentEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::EnvironmentUpdated,
        version: 1,
        payload_schema: "EnvironmentEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::EnvironmentDeleted,
        version: 1,
        payload_schema: "EnvironmentEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::EnvironmentDeploymentStatusChanged,
        version: 1,
        payload_schema: "EnvironmentDeploymentEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::EnvironmentPushObserved,
        version: 1,
        payload_schema: "PushObservationEventPayload",
    },
    EventCatalogEntry {
        event_type: KnownEventType::EnvironmentCandidateCreated,
        version: 1,
        payload_schema: "EnvironmentCandidateEventPayload",
    },
];

/// Parsed SSE frame fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SseFrame {
    /// `id:` line (stream sequence number as text).
    pub id: String,
    /// `event:` line (event type).
    pub event: String,
    /// `data:` line containing the envelope JSON.
    pub data: String,
}

/// Formats one envelope as an SSE frame: `id: <seq>\nevent: <type>\ndata: <json>\n\n`.
///
/// # Errors
///
/// Returns a serialization error when the envelope cannot be serialized.
pub fn format_sse_event<P: Serialize>(
    envelope: &EventEnvelope<P>,
) -> Result<String, serde_json::Error> {
    let data = serde_json::to_string(envelope)?;
    Ok(format!(
        "id: {}\nevent: {}\ndata: {}\n\n",
        envelope.seq, envelope.event_type, data
    ))
}

/// Returns the SSE `retry: 3000\n\n` preamble sent on connect.
#[must_use]
pub fn format_sse_retry() -> String {
    format!("retry: {SSE_RETRY_MS}\n\n")
}

/// Returns the SSE keepalive comment frame.
#[must_use]
pub fn format_sse_keepalive() -> &'static str {
    ": keepalive\n\n"
}

/// Parses SSE frames from a text stream (used by contract tests and clients).
///
/// Comments (`:` prefix), `retry:` lines and blank separators are skipped; multi-line `data:`
/// fields are concatenated with `\n`.
#[must_use]
pub fn parse_sse_frames(input: &str) -> Vec<SseFrame> {
    let mut frames = Vec::new();
    let mut id = String::new();
    let mut event = String::new();
    let mut data_lines: Vec<String> = Vec::new();
    for raw_line in input.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            if !id.is_empty() && !event.is_empty() && !data_lines.is_empty() {
                frames.push(SseFrame {
                    id: std::mem::take(&mut id),
                    event: std::mem::take(&mut event),
                    data: data_lines.join("\n"),
                });
            }
            id.clear();
            event.clear();
            data_lines.clear();
            continue;
        }
        if line.starts_with(':') || line.starts_with("retry:") {
            continue;
        }
        if let Some(value) = line.strip_prefix("id:") {
            value.trim_start().clone_into(&mut id);
        } else if let Some(value) = line.strip_prefix("event:") {
            value.trim_start().clone_into(&mut event);
        } else if let Some(value) = line.strip_prefix("data:") {
            data_lines.push(value.trim_start().to_owned());
        }
    }
    if !id.is_empty() && !event.is_empty() && !data_lines.is_empty() {
        frames.push(SseFrame {
            id,
            event,
            data: data_lines.join("\n"),
        });
    }
    frames
}

/// Inbound WebSocket client frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum WsClientFrame {
    /// Subscribe to a stream, optionally resuming after `last_seq`.
    Subscribe {
        /// Stream to subscribe to.
        stream_id: StreamId,
        /// Last sequence already applied by the client (0 starts from current/retained start).
        #[serde(default)]
        last_seq: u64,
    },
    /// Unsubscribe from a stream.
    Unsubscribe {
        /// Stream to unsubscribe from.
        stream_id: StreamId,
    },
    /// Keepalive ping; server replies with `pong`.
    Ping,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WsClientSubscribeWire {
    #[serde(rename = "type")]
    kind: String,
    stream_id: StreamId,
    #[serde(default)]
    last_seq: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WsClientUnsubscribeWire {
    #[serde(rename = "type")]
    kind: String,
    stream_id: StreamId,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WsClientPingWire {
    #[serde(rename = "type")]
    kind: String,
}

impl<'de> Deserialize<'de> for WsClientFrame {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        let Some(kind) = value
            .as_object()
            .and_then(|object| object.get("type"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
        else {
            return Err(D::Error::custom(
                "WebSocket client frame requires a string type",
            ));
        };
        match kind.as_str() {
            "subscribe" => {
                let wire: WsClientSubscribeWire =
                    serde_json::from_value(value).map_err(D::Error::custom)?;
                if wire.kind != "subscribe" {
                    return Err(D::Error::custom("invalid subscribe frame"));
                }
                Ok(Self::Subscribe {
                    stream_id: wire.stream_id,
                    last_seq: wire.last_seq,
                })
            }
            "unsubscribe" => {
                let wire: WsClientUnsubscribeWire =
                    serde_json::from_value(value).map_err(D::Error::custom)?;
                if wire.kind != "unsubscribe" {
                    return Err(D::Error::custom("invalid unsubscribe frame"));
                }
                Ok(Self::Unsubscribe {
                    stream_id: wire.stream_id,
                })
            }
            "ping" => {
                let wire: WsClientPingWire =
                    serde_json::from_value(value).map_err(D::Error::custom)?;
                if wire.kind != "ping" {
                    return Err(D::Error::custom("invalid ping frame"));
                }
                Ok(Self::Ping)
            }
            _ => Err(D::Error::custom("unknown WebSocket client frame type")),
        }
    }
}

/// Outbound WebSocket server frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsServerFrame {
    /// Reply to [`WsClientFrame::Ping`].
    Pong,
    /// Event delivery carrying the identical JSON event envelope.
    Event {
        /// Event envelope.
        event: RawEventEnvelope,
    },
    /// Protocol error frame carrying the REST error body shape.
    Error {
        /// Error body.
        error: ApiErrorBody,
    },
}
