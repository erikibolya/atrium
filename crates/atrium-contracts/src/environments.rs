//! Additive wire contracts for Environment Management (AT-S16).
//!
//! Environments connect a project to real alpha/beta/production/custom deployment lanes. Deploys
//! are durable, auditable, idempotent and project-scoped; production is never automatic and a
//! task is only considered deployed when a provider/CI confirmation for the exact commit/tag is
//! persisted (`status = succeeded`). Provider configuration carries no secrets — only secret
//! references (`secret://`, `env://`, `vault://`, `ref://`).
//!
//! Event type constants and payload structs for `environment.*` are defined here additively;
//! the known event registry/schema export consumes them.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use atrium_core::environments as core_rules;

use crate::common::Metadata;
use crate::ids::{AccountId, ProjectId, TaskId, WireIdError, is_canonical_uuid_v7};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_optional_text, push_required_text};

/// Event emitted when an environment is created.
pub const ENVIRONMENT_CREATED_EVENT: &str = "environment.created";
/// Event emitted when an environment is updated/disabled.
pub const ENVIRONMENT_UPDATED_EVENT: &str = "environment.updated";
/// Event emitted when an environment is deleted.
pub const ENVIRONMENT_DELETED_EVENT: &str = "environment.deleted";
/// Event emitted when a deployment status changes.
pub const DEPLOYMENT_STATUS_CHANGED_EVENT: &str = "environment.deployment_status_changed";
/// A read-only push observation changed for an automatic alpha.
pub const PUSH_OBSERVED_EVENT: &str = "environment.push_observed";
/// Event emitted when a beta candidate manifest is frozen.
pub const CANDIDATE_CREATED_EVENT: &str = "environment.candidate_created";

/// Maximum environment name characters.
pub const MAX_ENVIRONMENT_NAME_CHARS: usize = core_rules::MAX_ENVIRONMENT_NAME_CHARS;
/// Maximum environment slug characters.
pub const MAX_ENVIRONMENT_SLUG_CHARS: usize = core_rules::MAX_ENVIRONMENT_SLUG_CHARS;
/// Maximum environment URL characters.
pub const MAX_ENVIRONMENT_URL_CHARS: usize = core_rules::MAX_ENVIRONMENT_URL_CHARS;
/// Maximum deployment reason characters.
pub const MAX_DEPLOYMENT_REASON_CHARS: usize = core_rules::MAX_DEPLOYMENT_REASON_CHARS;
/// Maximum candidate name characters.
pub const MAX_CANDIDATE_NAME_CHARS: usize = core_rules::MAX_CANDIDATE_NAME_CHARS;
/// Retained for callers that referenced the former candidate-task ceiling. Candidate selection
/// has no lifetime history cap; it must remain a contiguous prefix of merged history.
pub const MAX_CANDIDATE_TASKS: usize = core_rules::MAX_CANDIDATE_TASKS;

macro_rules! define_environment_id {
    ($(#[$meta:meta])* $name:ident, $doc:literal) => {
        $(#[$meta])*
        #[doc = concat!("UUIDv7 identifier (", $doc, ").")]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(Uuid);

        impl $name {
            /// Creates the identifier from a UUID value.
            #[must_use]
            pub const fn from_uuid(value: Uuid) -> Self {
                Self(value)
            }

            /// Returns the wrapped UUID.
            #[must_use]
            pub const fn as_uuid(self) -> Uuid {
                self.0
            }

            /// Parses a canonical `UUIDv7` string.
            ///
            /// # Errors
            ///
            /// Returns [`WireIdError`] when the value is not a canonical `UUIDv7`.
            pub fn parse(value: &str) -> Result<Self, WireIdError> {
                parse_uuid_v7(value).map(Self)
            }
        }

        impl From<$name> for Uuid {
            fn from(value: $name) -> Self {
                value.0
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> String {
                value.0.to_string()
            }
        }

        impl TryFrom<String> for $name {
            type Error = WireIdError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::parse(&value)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(formatter)
            }
        }

        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }

            fn schema_id() -> Cow<'static, str> {
                concat!(module_path!(), "::", stringify!($name)).into()
            }

            fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
                json_schema!({
                    "type": "string",
                    "pattern": crate::ids::UUID_V7_PATTERN,
                    "description": concat!("UUIDv7 identifier (", $doc, ")."),
                })
            }
        }
    };
}

fn parse_uuid_v7(value: &str) -> Result<Uuid, WireIdError> {
    if !is_canonical_uuid_v7(value) {
        return Err(WireIdError::InvalidFormat);
    }
    Uuid::parse_str(value).map_err(|_| WireIdError::InvalidFormat)
}

define_environment_id!(EnvironmentId, "environment");
define_environment_id!(EnvironmentDeploymentId, "environment deployment");
define_environment_id!(EnvironmentCandidateId, "environment candidate");
define_environment_id!(EnvironmentSecretBindingId, "environment secret binding");

/// Wire environment lane/kind.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentKind {
    /// Automatic alpha lane.
    Alpha,
    /// Selective manual beta lane.
    Beta,
    /// Manual-only production lane.
    Production,
    /// Project-defined custom environment.
    Custom,
}

impl EnvironmentKind {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Alpha => "alpha",
            Self::Beta => "beta",
            Self::Production => "production",
            Self::Custom => "custom",
        }
    }

    /// Parses a persisted/wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "alpha" => Some(Self::Alpha),
            "beta" => Some(Self::Beta),
            "production" => Some(Self::Production),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }

    /// Converts to the pure core enum.
    #[must_use]
    pub const fn to_core(self) -> core_rules::EnvironmentKind {
        match self {
            Self::Alpha => core_rules::EnvironmentKind::Alpha,
            Self::Beta => core_rules::EnvironmentKind::Beta,
            Self::Production => core_rules::EnvironmentKind::Production,
            Self::Custom => core_rules::EnvironmentKind::Custom,
        }
    }

    /// Converts from the pure core enum.
    #[must_use]
    pub const fn from_core(value: core_rules::EnvironmentKind) -> Self {
        match value {
            core_rules::EnvironmentKind::Alpha => Self::Alpha,
            core_rules::EnvironmentKind::Beta => Self::Beta,
            core_rules::EnvironmentKind::Production => Self::Production,
            core_rules::EnvironmentKind::Custom => Self::Custom,
        }
    }
}

/// Wire deployment policy.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DeployPolicy {
    /// Automatic (alpha only).
    Auto,
    /// Manual trigger.
    Manual,
    /// Approval required (mandatory for production).
    Approval,
}

impl DeployPolicy {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
            Self::Approval => "approval",
        }
    }

    /// Parses a persisted/wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "manual" => Some(Self::Manual),
            "approval" => Some(Self::Approval),
            _ => None,
        }
    }

    /// Converts to the pure core enum.
    #[must_use]
    pub const fn to_core(self) -> core_rules::DeployPolicy {
        match self {
            Self::Auto => core_rules::DeployPolicy::Auto,
            Self::Manual => core_rules::DeployPolicy::Manual,
            Self::Approval => core_rules::DeployPolicy::Approval,
        }
    }

    /// Converts from the pure core enum.
    #[must_use]
    pub const fn from_core(value: core_rules::DeployPolicy) -> Self {
        match value {
            core_rules::DeployPolicy::Auto => Self::Auto,
            core_rules::DeployPolicy::Manual => Self::Manual,
            core_rules::DeployPolicy::Approval => Self::Approval,
        }
    }
}

/// Wire environment status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentStatus {
    /// Active and deployable.
    Active,
    /// Disabled/read-only.
    Disabled,
}

impl EnvironmentStatus {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
        }
    }

    /// Parses a persisted/wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }

    /// Converts from the pure core enum.
    #[must_use]
    pub const fn from_core(value: core_rules::EnvironmentStatus) -> Self {
        match value {
            core_rules::EnvironmentStatus::Active => Self::Active,
            core_rules::EnvironmentStatus::Disabled => Self::Disabled,
        }
    }

    /// Converts to the pure core enum.
    #[must_use]
    pub const fn to_core(self) -> core_rules::EnvironmentStatus {
        match self {
            Self::Active => core_rules::EnvironmentStatus::Active,
            Self::Disabled => core_rules::EnvironmentStatus::Disabled,
        }
    }
}

/// Wire deployment source type.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentSourceType {
    /// Branch head.
    Branch,
    /// Release tag.
    Tag,
    /// Exact commit.
    Commit,
    /// Task merge commit.
    Task,
    /// Immutable candidate manifest.
    Candidate,
}

impl DeploymentSourceType {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Branch => "branch",
            Self::Tag => "tag",
            Self::Commit => "commit",
            Self::Task => "task",
            Self::Candidate => "candidate",
        }
    }

    /// Parses a persisted/wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "branch" => Some(Self::Branch),
            "tag" => Some(Self::Tag),
            "commit" => Some(Self::Commit),
            "task" => Some(Self::Task),
            "candidate" => Some(Self::Candidate),
            _ => None,
        }
    }

    /// Converts to the pure core enum.
    #[must_use]
    pub const fn to_core(self) -> core_rules::DeploymentSourceType {
        match self {
            Self::Branch => core_rules::DeploymentSourceType::Branch,
            Self::Tag => core_rules::DeploymentSourceType::Tag,
            Self::Commit => core_rules::DeploymentSourceType::Commit,
            Self::Task => core_rules::DeploymentSourceType::Task,
            Self::Candidate => core_rules::DeploymentSourceType::Candidate,
        }
    }

    /// Converts from the pure core enum.
    #[must_use]
    pub const fn from_core(value: core_rules::DeploymentSourceType) -> Self {
        match value {
            core_rules::DeploymentSourceType::Branch => Self::Branch,
            core_rules::DeploymentSourceType::Tag => Self::Tag,
            core_rules::DeploymentSourceType::Commit => Self::Commit,
            core_rules::DeploymentSourceType::Task => Self::Task,
            core_rules::DeploymentSourceType::Candidate => Self::Candidate,
        }
    }
}

/// Wire deployment status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentStatus {
    /// Accepted, awaiting provider dispatch.
    Queued,
    /// Provider build/CI running.
    Building,
    /// Provider rollout in progress.
    Deploying,
    /// Provider/CI confirmed exact commit/tag and success.
    Succeeded,
    /// Terminal failure.
    Failed,
    /// Cancelled before completion.
    Cancelled,
    /// Superseded by a rollback.
    RolledBack,
}

impl DeploymentStatus {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Building => "building",
            Self::Deploying => "deploying",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::RolledBack => "rolled_back",
        }
    }

    /// Parses a persisted/wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "building" => Some(Self::Building),
            "deploying" => Some(Self::Deploying),
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            "rolled_back" => Some(Self::RolledBack),
            _ => None,
        }
    }

    /// Converts from the pure core enum.
    #[must_use]
    pub const fn from_core(value: core_rules::DeploymentStatus) -> Self {
        match value {
            core_rules::DeploymentStatus::Queued => Self::Queued,
            core_rules::DeploymentStatus::Building => Self::Building,
            core_rules::DeploymentStatus::Deploying => Self::Deploying,
            core_rules::DeploymentStatus::Succeeded => Self::Succeeded,
            core_rules::DeploymentStatus::Failed => Self::Failed,
            core_rules::DeploymentStatus::Cancelled => Self::Cancelled,
            core_rules::DeploymentStatus::RolledBack => Self::RolledBack,
        }
    }

    /// Converts to the pure core enum.
    #[must_use]
    pub const fn to_core(self) -> core_rules::DeploymentStatus {
        match self {
            Self::Queued => core_rules::DeploymentStatus::Queued,
            Self::Building => core_rules::DeploymentStatus::Building,
            Self::Deploying => core_rules::DeploymentStatus::Deploying,
            Self::Succeeded => core_rules::DeploymentStatus::Succeeded,
            Self::Failed => core_rules::DeploymentStatus::Failed,
            Self::Cancelled => core_rules::DeploymentStatus::Cancelled,
            Self::RolledBack => core_rules::DeploymentStatus::RolledBack,
        }
    }

    /// True once terminal.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        self.to_core().is_terminal()
    }
}

/// Wire candidate status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CandidateStatus {
    /// Draft.
    Draft,
    /// Validated immutable snapshot.
    Frozen,
    /// Promoted to a beta deployment.
    Promoted,
    /// Superseded.
    Superseded,
}

impl CandidateStatus {
    /// Stable `snake_case` label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Frozen => "frozen",
            Self::Promoted => "promoted",
            Self::Superseded => "superseded",
        }
    }

    /// Parses a persisted/wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "draft" => Some(Self::Draft),
            "frozen" => Some(Self::Frozen),
            "promoted" => Some(Self::Promoted),
            "superseded" => Some(Self::Superseded),
            _ => None,
        }
    }
}

/// Environment read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentView {
    /// Environment id.
    pub id: EnvironmentId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Display name.
    pub name: String,
    /// Stable project-unique slug.
    pub slug: String,
    /// Environment lane/kind.
    pub kind: EnvironmentKind,
    /// Display sort order.
    pub order: i32,
    /// Public environment URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Target branch for the lane when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_branch: Option<String>,
    /// Target tag for the lane when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_tag: Option<String>,
    /// Deployment policy.
    pub deploy_policy: DeployPolicy,
    /// Non-secret provider configuration (secret references only).
    #[serde(default)]
    pub provider_config: Metadata,
    /// Required approvals (production always >= 1).
    pub required_approvals: u32,
    /// Protected flag (always true for production).
    pub protected: bool,
    /// Currently live deployment (only set after provider confirmation).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_deployment_id: Option<EnvironmentDeploymentId>,
    /// Environment status.
    pub status: EnvironmentStatus,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Latest deployment for list/summary rendering (may be failed/cancelled even when a
    /// previous deployment is still live).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_deployment: Option<EnvironmentDeploymentView>,
    /// Currently live deployment loaded from `current_deployment_id` (only set after provider
    /// confirmation; distinct from `last_deployment`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_deployment: Option<EnvironmentDeploymentView>,
    /// A confirmed checkout is waiting in the automatic alpha queue.
    #[serde(default)]
    pub pending_alpha: bool,
    /// A provider dispatch was claimed but no matching result has been stored.
    #[serde(default)]
    pub unresolved_dispatch: bool,
    /// Latest progress of an owner-configured, read-only push workflow observer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push_observation: Option<PushObservationView>,
}

/// Owner-supplied `provider_config` for watching an existing Gitea workflow.
/// Available only on an unprotected automatic alpha targeting `dev`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PushObserverConfig {
    /// Must be `gitea_actions`.
    pub provider: String,
    /// Gitea base URL, matching the protected checkout.
    pub base_url: String,
    /// Exact `owner/repo` of the protected checkout.
    pub repository: String,
    /// Workflow file name, e.g. `ci.yml`.
    pub workflow: String,
    /// Preserved for a future change of mode. Never dispatched by an observer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_workflow: Option<String>,
    /// Must be `dev`.
    #[serde(rename = "ref")]
    pub branch: String,
    /// Registry and repository without a mutable tag.
    pub image_repository: String,
    /// Owner-bound Gitea read credential reference.
    pub secret_ref: String,
    /// Exact publish and evidence sources. Presence disables deployment operations.
    pub observe_push: PushEvidenceSource,
}

/// Read-only inputs for checking publication, activation, and readiness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PushEvidenceSource {
    /// Exact display name of the single publish job.
    pub publish_job: String,
    /// Owner-bound endpoint that attests to the registry and running digests.
    pub evidence_url: String,
    /// Independent readiness endpoint on the alpha origin.
    pub readiness_url: String,
    /// Separate `push_evidence` key reference, resolved only on the server.
    pub secret_ref: String,
}

/// Observing a push has no deploy, cancel, or rollback authority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PushObservationView {
    /// Observed alpha environment.
    pub environment_id: EnvironmentId,
    /// Human-readable environment name.
    pub environment_name: String,
    /// Full post-merge commit on the authorized branch.
    pub commit_sha: String,
    /// Last observation stage.
    pub stage: PushObservationStage,
    /// Stable diagnostic code. No provider text or logs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Gitea workflow run ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<i64>,
    /// Gitea run attempt, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_attempt: Option<i64>,
    /// Attempt URL derived from the approved repository and the observed numeric IDs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_run_url: Option<String>,
    /// Verified registry manifest digest for this run, even while waiting for activation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_digest: Option<String>,
    /// Last state change.
    pub updated_at: Timestamp,
}

/// Delivery progress of an existing push pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PushObservationStage {
    /// Waiting for an exact, post-merge push run.
    PushCi,
    /// Waiting for the configured publish job.
    Publish,
    /// Checking signed registry and runtime evidence.
    Activation,
    /// Verifying the environment is serving requests.
    Readiness,
    /// The environment was confirmed serving this digest.
    Confirmed,
    /// Another build or destination took precedence.
    Superseded,
}

/// Event and audit payload. It contains only identifiers and safe status codes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PushObservationEventPayload {
    /// Alpha environment.
    pub environment_id: EnvironmentId,
    /// Checkout whose Git verification led to the observation.
    pub job_id: String,
    /// Originating task.
    pub task_id: Option<TaskId>,
    /// Latest delivery step.
    pub stage: PushObservationStage,
    /// Safe diagnostic code.
    pub reason: Option<String>,
    /// Full commit from the merged PR.
    pub commit_sha: String,
    /// Original reviewed local merge.
    pub local_commit: String,
    /// Gitea Actions run identifier.
    pub run_id: Option<i64>,
    /// Attempt within that run.
    pub run_attempt: Option<i64>,
    /// Verified publish job.
    pub publish_job_id: Option<i64>,
    /// Immutable digest from the registry evidence.
    pub image_digest: Option<String>,
    /// Set only after confirmation.
    pub deployment_id: Option<EnvironmentDeploymentId>,
}

/// Deployment read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentDeploymentView {
    /// Deployment id.
    pub id: EnvironmentDeploymentId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Environment id.
    pub environment_id: EnvironmentId,
    /// Source descriptor type.
    pub source_type: DeploymentSourceType,
    /// Source reference (branch/tag/task/candidate) when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    /// Exact commit sha.
    pub commit_sha: String,
    /// Version/tag when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_tag: Option<String>,
    /// Deployment status.
    pub status: DeploymentStatus,
    /// Requesting account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_by: Option<AccountId>,
    /// Approving account (production).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_by: Option<AccountId>,
    /// Reason/approval note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// External CI/build run URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_run_url: Option<String>,
    /// Redacted failure/cancel error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Durable idempotency key.
    pub idempotency_key: String,
    /// Immutable request snapshot.
    #[serde(default)]
    pub snapshot: Metadata,
    /// Candidate snapshot when deployed from beta candidate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_id: Option<EnvironmentCandidateId>,
    /// Source task when task-originated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Previous deployment superseded by this rollback deployment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rollback_of_deployment_id: Option<EnvironmentDeploymentId>,
    /// Exact commit confirmed by provider/CI (only set on confirmed success).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_commit_sha: Option<String>,
    /// Exact tag/version confirmed by provider/CI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_version_tag: Option<String>,
    /// Provider status raw label/result summary (non-secret).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_status: Option<String>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Provider dispatch start timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Timestamp>,
    /// Terminal timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
}

/// Deployment timeline event read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentDeploymentEventView {
    /// Monotonic event id.
    pub id: u64,
    /// Deployment id.
    pub deployment_id: EnvironmentDeploymentId,
    /// Environment id.
    pub environment_id: EnvironmentId,
    /// Event type label.
    pub event_type: String,
    /// Previous status when a status change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_status: Option<DeploymentStatus>,
    /// New status when a status change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_status: Option<DeploymentStatus>,
    /// Actor account/worker id/type summary.
    pub actor_id: String,
    /// Redacted event payload.
    #[serde(default)]
    pub payload: Metadata,
    /// Event timestamp.
    pub created_at: Timestamp,
}

/// Candidate task item in a manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CandidateTaskView {
    /// Done task id.
    pub task_id: TaskId,
    /// Exact merge commit sha.
    pub merge_commit: String,
    /// Task branch base commit used for candidate composition, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_commit: Option<String>,
    /// Task branch head commit used as the composed candidate source commit, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_commit: Option<String>,
}

/// Immutable candidate manifest view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CandidateManifestView {
    /// Candidate display name.
    pub name: String,
    /// Exact head commit representing the composed candidate snapshot.
    pub head_commit: String,
    /// Sorted selected tasks/merge commits.
    pub tasks: Vec<CandidateTaskView>,
    /// Test evidence summary.
    pub test_summary: String,
    /// Deterministic SHA-256 manifest digest.
    pub digest: String,
    /// True when the server verified every selected task from persisted verification/review
    /// evidence; unverified or client-attested-only candidates are never frozen or promoted.
    #[serde(default)]
    pub verified: bool,
    /// True when the selected tasks form a contiguous block in persisted merge history.
    #[serde(default)]
    pub selection_contiguous: bool,
    /// Exact git tree SHA of the composed candidate snapshot, when verified by a provider/CI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree_sha: Option<String>,
    /// Immutable artifact/bundle digest (`sha256:<hex>`) of the composed candidate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_digest: Option<String>,
    /// Deterministic request digest used for idempotent candidate composition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_digest: Option<String>,
    /// Proven persisted baseline commit the candidate tree was composed on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_commit: Option<String>,
    /// Commits the provider/CI verified as ancestors of the composed candidate head.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verified_ancestors: Vec<String>,
}

/// Beta candidate read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentCandidateView {
    /// Candidate id.
    pub id: EnvironmentCandidateId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Beta environment when scoped to one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_id: Option<EnvironmentId>,
    /// Candidate name.
    pub name: String,
    /// Candidate status.
    pub status: CandidateStatus,
    /// Manifest digest.
    pub digest: String,
    /// Immutable manifest snapshot.
    pub manifest: CandidateManifestView,
    /// Creating account.
    pub created_by: AccountId,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Frozen timestamp.
    pub frozen_at: Timestamp,
    /// Deployment created from promotion when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub promoted_deployment_id: Option<EnvironmentDeploymentId>,
}

/// `POST /api/v1/projects/{project_id}/environments` request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateEnvironmentRequest {
    /// Display name.
    pub name: String,
    /// Stable slug.
    pub slug: String,
    /// Lane/kind.
    pub kind: EnvironmentKind,
    /// Sort order (defaults to 100).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
    /// Public URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Target branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_branch: Option<String>,
    /// Target tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_tag: Option<String>,
    /// Deploy policy (production defaults to approval; others manual).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deploy_policy: Option<DeployPolicy>,
    /// Non-secret provider config. See `PushObserverConfig` for the owner-only `observe_push` mode.
    #[serde(default)]
    pub provider_config: Metadata,
    /// Required approvals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_approvals: Option<u32>,
    /// Protected flag (production always protected).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected: Option<bool>,
    /// Initial status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<EnvironmentStatus>,
}

impl Validate for CreateEnvironmentRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/name", &self.name, MAX_ENVIRONMENT_NAME_CHARS);
        let slug = self.slug.trim();
        if slug.is_empty() {
            issues.push(ValidationIssue::body(
                "/slug",
                "required",
                "Must not be empty.",
            ));
        } else if core_rules::validate_environment_slug(slug).is_err() {
            issues.push(ValidationIssue::body(
                "/slug",
                "invalid_format",
                "Slug must be lowercase letters, digits and single hyphens (max 64).",
            ));
        }
        if let Some(url) = self.url.as_deref()
            && core_rules::validate_environment_url(url).is_err()
        {
            issues.push(ValidationIssue::body(
                "/url",
                "invalid_format",
                "URL must be http(s), without embedded credentials.",
            ));
        }
        if let Some(branch) = self.target_branch.as_deref()
            && core_rules::validate_deploy_ref(core_rules::DeploymentSourceType::Branch, branch)
                .is_err()
        {
            issues.push(ValidationIssue::body(
                "/target_branch",
                "invalid_value",
                "Target branch is invalid or protected (main/master are forbidden).",
            ));
        }
        if let Some(tag) = self.target_tag.as_deref()
            && core_rules::validate_deploy_ref(core_rules::DeploymentSourceType::Tag, tag).is_err()
        {
            issues.push(ValidationIssue::body(
                "/target_tag",
                "invalid_value",
                "Target tag is invalid.",
            ));
        }
        if let Some(required) = self.required_approvals
            && !(1..=10).contains(&required)
        {
            issues.push(ValidationIssue::body(
                "/required_approvals",
                "out_of_range",
                "Must be between 1 and 10.",
            ));
        }
        let policy = self.deploy_policy.unwrap_or(match self.kind {
            EnvironmentKind::Production => DeployPolicy::Approval,
            _ => DeployPolicy::Manual,
        });
        let protected = self
            .protected
            .unwrap_or(self.kind == EnvironmentKind::Production);
        if let Err(error) = core_rules::validate_environment_config(
            self.kind.to_core(),
            policy.to_core(),
            protected,
        ) {
            issues.push(ValidationIssue::body(
                "/deploy_policy",
                "invalid_value",
                error.to_string(),
            ));
        }
        if core_rules::validate_provider_config(&serde_json::Value::Object(
            self.provider_config.clone(),
        ))
        .is_err()
        {
            issues.push(ValidationIssue::body(
                "/provider_config",
                "forbidden_secret",
                "Provider configuration must not contain secret material; use secret_ref.",
            ));
        }
        issues
    }
}

/// `PATCH /api/v1/projects/{project_id}/environments/{environment_id}` request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateEnvironmentRequest {
    /// New display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// New kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<EnvironmentKind>,
    /// New sort order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
    /// New URL (null clears).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub url: Option<Option<String>>,
    /// New target branch (null clears).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub target_branch: Option<Option<String>>,
    /// New target tag (null clears).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub target_tag: Option<Option<String>>,
    /// New policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deploy_policy: Option<DeployPolicy>,
    /// New provider config. Entering or leaving `PushObserverConfig` requires an owner session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_config: Option<Metadata>,
    /// New required approvals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_approvals: Option<u32>,
    /// New protected flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected: Option<bool>,
    /// New status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<EnvironmentStatus>,
    /// Optimistic concurrency precondition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for UpdateEnvironmentRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(name) = self.name.as_deref() {
            push_required_text(&mut issues, "/name", name, MAX_ENVIRONMENT_NAME_CHARS);
        }
        if let Some(Some(url)) = &self.url
            && core_rules::validate_environment_url(url).is_err()
        {
            issues.push(ValidationIssue::body(
                "/url",
                "invalid_format",
                "URL must be http(s), without embedded credentials.",
            ));
        }
        if let Some(Some(branch)) = &self.target_branch
            && core_rules::validate_deploy_ref(core_rules::DeploymentSourceType::Branch, branch)
                .is_err()
        {
            issues.push(ValidationIssue::body(
                "/target_branch",
                "invalid_value",
                "Target branch is invalid or protected (main/master are forbidden).",
            ));
        }
        if let Some(tag) = self.target_tag.as_ref().and_then(|value| value.as_deref())
            && core_rules::validate_deploy_ref(core_rules::DeploymentSourceType::Tag, tag).is_err()
        {
            issues.push(ValidationIssue::body(
                "/target_tag",
                "invalid_value",
                "Target tag is invalid.",
            ));
        }
        if let Some(required) = self.required_approvals
            && !(1..=10).contains(&required)
        {
            issues.push(ValidationIssue::body(
                "/required_approvals",
                "out_of_range",
                "Must be between 1 and 10.",
            ));
        }
        if let (Some(kind), Some(policy)) = (self.kind, self.deploy_policy) {
            let protected = self
                .protected
                .unwrap_or(kind == EnvironmentKind::Production)
                || kind == EnvironmentKind::Production;
            if let Err(error) =
                core_rules::validate_environment_config(kind.to_core(), policy.to_core(), protected)
            {
                issues.push(ValidationIssue::body(
                    "/deploy_policy",
                    "invalid_value",
                    error.to_string(),
                ));
            }
        }
        if let Some(config) = &self.provider_config
            && core_rules::validate_provider_config(&serde_json::Value::Object(config.clone()))
                .is_err()
        {
            issues.push(ValidationIssue::body(
                "/provider_config",
                "forbidden_secret",
                "Provider configuration must not contain secret material; use secret_ref.",
            ));
        }
        issues
    }
}

/// Request to trigger a deployment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TriggerDeploymentRequest {
    /// Source descriptor type.
    pub source_type: DeploymentSourceType,
    /// Source ref (branch/tag or free task/candidate ref).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    /// Exact commit sha.
    pub commit_sha: String,
    /// Version/tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_tag: Option<String>,
    /// Source task id when task-originated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Candidate snapshot id when candidate-originated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_id: Option<EnvironmentCandidateId>,
    /// Reason/note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Optimistic concurrency precondition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for TriggerDeploymentRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !core_rules::is_full_commit_sha(&self.commit_sha) {
            issues.push(ValidationIssue::body(
                "/commit_sha",
                "invalid_format",
                "Commit sha must be a full 40 or 64 character hex id.",
            ));
        }
        if matches!(
            self.source_type,
            DeploymentSourceType::Branch | DeploymentSourceType::Tag
        ) {
            let Some(reference) = self.source_ref.as_deref() else {
                issues.push(ValidationIssue::body(
                    "/source_ref",
                    "required",
                    "Branch/tag deployments require source_ref.",
                ));
                return issues;
            };
            if core_rules::validate_deploy_ref(self.source_type.to_core(), reference).is_err() {
                issues.push(ValidationIssue::body(
                    "/source_ref",
                    "invalid_value",
                    "Source ref is invalid or targets a protected branch.",
                ));
            }
        }
        if let Some(tag) = self
            .version_tag
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            && core_rules::validate_deploy_ref(core_rules::DeploymentSourceType::Tag, tag).is_err()
        {
            issues.push(ValidationIssue::body(
                "/version_tag",
                "invalid_value",
                "Version tag is invalid (must be a safe tag ref of at most 256 characters).",
            ));
        }
        if let Some(reason) = self.reason.as_deref() {
            push_optional_text(
                &mut issues,
                "/reason",
                Some(reason),
                MAX_DEPLOYMENT_REASON_CHARS,
            );
        }
        issues
    }
}

/// Request to approve and trigger a production deployment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProductionDeployRequest {
    /// Succeeded beta deployment snapshot being promoted.
    pub beta_deployment_id: EnvironmentDeploymentId,
    /// Explicit human approval reason (required).
    pub reason: String,
    /// Explicit human confirmation flag (must be true).
    #[serde(default)]
    pub confirmed: bool,
    /// Optimistic concurrency precondition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for ProductionDeployRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.reason.trim().is_empty() {
            issues.push(ValidationIssue::body(
                "/reason",
                "required",
                "Production deployment requires a non-empty reason.",
            ));
        } else if self.reason.chars().count() > MAX_DEPLOYMENT_REASON_CHARS {
            issues.push(ValidationIssue::body(
                "/reason",
                "too_long",
                format!("Must be at most {MAX_DEPLOYMENT_REASON_CHARS} characters."),
            ));
        }
        if !self.confirmed {
            issues.push(ValidationIssue::body(
                "/confirmed",
                "required",
                "Production deployment requires explicit confirmation.",
            ));
        }
        issues
    }
}

/// Request to roll back an environment to a previous succeeded deployment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RollbackDeploymentRequest {
    /// Previous succeeded deployment to restore.
    pub target_deployment_id: EnvironmentDeploymentId,
    /// Reason/note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Optimistic concurrency precondition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for RollbackDeploymentRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(reason) = self.reason.as_deref() {
            push_optional_text(
                &mut issues,
                "/reason",
                Some(reason),
                MAX_DEPLOYMENT_REASON_CHARS,
            );
        }
        issues
    }
}

/// Request to cancel a deployment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CancelDeploymentRequest {
    /// Cancellation reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl Validate for CancelDeploymentRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(reason) = self.reason.as_deref() {
            push_optional_text(
                &mut issues,
                "/reason",
                Some(reason),
                MAX_DEPLOYMENT_REASON_CHARS,
            );
        }
        issues
    }
}

/// `POST /api/v1/projects/{project_id}/environment-candidates` request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateCandidateRequest {
    /// Candidate display name.
    pub name: String,
    /// Selected done task ids.
    pub task_ids: Vec<TaskId>,
    /// One positive revision per selected task, in the same order as `task_ids`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_task_revisions: Option<Vec<u64>>,
    /// Whether the composed candidate's tests passed.
    #[serde(default)]
    pub tests_passed: bool,
    /// Test evidence summary/reference.
    #[serde(default)]
    pub test_summary: String,
    /// Optional explicit conflict markers detected before freezing.
    #[serde(default)]
    pub conflicts: Vec<String>,
    /// Optional beta environment scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_id: Option<EnvironmentId>,
    /// Revision of the explicitly selected beta environment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for CreateCandidateRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/name", &self.name, MAX_CANDIDATE_NAME_CHARS);
        if self.task_ids.is_empty() {
            issues.push(ValidationIssue::body(
                "/task_ids",
                "required",
                "Select at least one done task.",
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for (index, id) in self.task_ids.iter().enumerate() {
            if !seen.insert(id.as_uuid()) {
                issues.push(ValidationIssue::body(
                    format!("/task_ids/{index}"),
                    "duplicate",
                    "Task is selected more than once.",
                ));
            }
        }
        if self
            .expected_task_revisions
            .as_ref()
            .is_some_and(|revisions| {
                revisions.len() != self.task_ids.len() || revisions.contains(&0)
            })
        {
            issues.push(ValidationIssue::body(
                "/expected_task_revisions",
                "invalid_value",
                "Provide one positive revision per selected task in task_ids order.",
            ));
        }
        if self
            .expected_revision
            .is_some_and(|revision| revision == 0 || self.environment_id.is_none())
        {
            issues.push(ValidationIssue::body(
                "/expected_revision",
                "invalid_value",
                "Select a beta environment and provide its positive revision.",
            ));
        }
        if !self.tests_passed {
            issues.push(ValidationIssue::body(
                "/tests_passed",
                "required",
                "Candidate tests must pass before freezing.",
            ));
        }
        if self.test_summary.trim().is_empty() {
            issues.push(ValidationIssue::body(
                "/test_summary",
                "required",
                "Test summary is required.",
            ));
        }
        if !self.conflicts.is_empty() {
            issues.push(ValidationIssue::body(
                "/conflicts",
                "conflict",
                "Resolve candidate conflicts before freezing.",
            ));
        }
        issues
    }
}

/// Request to promote a frozen candidate to its beta environment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PromoteCandidateRequest {
    /// Reason/note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Optional version/tag label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_tag: Option<String>,
    /// Optimistic concurrency precondition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for PromoteCandidateRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(tag) = self
            .version_tag
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            && core_rules::validate_deploy_ref(core_rules::DeploymentSourceType::Tag, tag).is_err()
        {
            issues.push(ValidationIssue::body(
                "/version_tag",
                "invalid_value",
                "Version tag is invalid (must be a safe tag ref of at most 256 characters).",
            ));
        }
        if let Some(reason) = self.reason.as_deref() {
            push_optional_text(
                &mut issues,
                "/reason",
                Some(reason),
                MAX_DEPLOYMENT_REASON_CHARS,
            );
        }
        issues
    }
}

/// List response for environments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentListResponse {
    /// Environments ordered by sort order/name.
    pub items: Vec<EnvironmentView>,
}

/// List response for deployment timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentDeploymentListResponse {
    /// Deployments newest first.
    pub items: Vec<EnvironmentDeploymentView>,
}

/// List response for deployment events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentDeploymentEventListResponse {
    /// Timeline events oldest first.
    pub items: Vec<EnvironmentDeploymentEventView>,
}

/// List response for beta candidates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentCandidateListResponse {
    /// Candidates newest first.
    pub items: Vec<EnvironmentCandidateView>,
}

/// Production page projection: latest stable beta snapshot, current production deployment and
/// rollback target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProductionTargetView {
    /// Production environment id.
    pub environment_id: EnvironmentId,
    /// Project id.
    pub project_id: ProjectId,
    /// Latest succeeded beta deployment (candidate snapshot) or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_stable_beta: Option<EnvironmentDeploymentView>,
    /// Currently live production deployment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_deployment: Option<EnvironmentDeploymentView>,
    /// Previous succeeded production deployment available for rollback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_succeeded_deployment: Option<EnvironmentDeploymentView>,
    /// True when the caller/rules allow triggering production approval.
    pub requires_approval: bool,
}

/// Task deployment summary: which environments' **current snapshot** actually has a confirmed
/// successful deployment that includes this task. Superseded or rolled-back deployments never
/// count as currently deployed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskDeploymentView {
    /// Environment id.
    pub environment_id: EnvironmentId,
    /// Environment name.
    pub environment_name: String,
    /// Environment kind.
    pub environment_kind: EnvironmentKind,
    /// Deployment for this task in the environment (the environment's current confirmed
    /// deployment when it includes the task, otherwise the latest relevant pending/terminal one).
    pub deployment_id: EnvironmentDeploymentId,
    /// Deployment status.
    pub status: DeploymentStatus,
    /// Exact commit sha.
    pub commit_sha: String,
    /// Version/tag label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_tag: Option<String>,
    /// True only when the deployment was confirmed succeeded by provider/CI and is the
    /// environment's current live deployment containing this task.
    pub deployed: bool,
    /// True when this entry is the environment's current confirmed deployment snapshot.
    #[serde(default)]
    pub is_current: bool,
    /// Environment public URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_url: Option<String>,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Task deployment projection returned by `GET /api/v1/tasks/{task_id}/deployments`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskDeploymentSummaryView {
    /// Task id.
    pub task_id: TaskId,
    /// Project id.
    pub project_id: ProjectId,
    /// Task status.
    pub task_status: crate::domain::TaskStatus,
    /// True only when at least one environment's current confirmed snapshot includes this task.
    pub deployed: bool,
    /// Current-snapshot environment visibility plus in-flight/terminal relevant deployments.
    pub deployments: Vec<TaskDeploymentView>,
    /// Current push observations for this task, with failures independent of checkout status.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub push_observations: Vec<PushObservationView>,
    /// True when checkout sync failed with needs-attention and the task must not be presented as
    /// deployed.
    pub checkout_sync_needs_attention: bool,
    /// Redacted checkout sync failure message when needs attention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout_sync_message: Option<String>,
    /// Latest checkout sync status for this task when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout_sync_status: Option<String>,
}

/// Event payload for environment lifecycle events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentEventPayload {
    /// Environment id.
    pub environment_id: EnvironmentId,
    /// Environment slug.
    pub slug: String,
    /// Environment kind.
    pub kind: EnvironmentKind,
    /// Environment status.
    pub status: EnvironmentStatus,
    /// Changed fields.
    #[serde(default)]
    pub changed_fields: Vec<String>,
}

/// Event payload for deployment status transitions and provider confirmations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentDeploymentEventPayload {
    /// Deployment id.
    pub deployment_id: EnvironmentDeploymentId,
    /// Environment id.
    pub environment_id: EnvironmentId,
    /// Environment kind.
    pub environment_kind: EnvironmentKind,
    /// Source type.
    pub source_type: DeploymentSourceType,
    /// Exact commit sha.
    pub commit_sha: String,
    /// Version/tag label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_tag: Option<String>,
    /// Previous status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_status: Option<DeploymentStatus>,
    /// New status.
    pub to_status: DeploymentStatus,
    /// External CI/build URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_run_url: Option<String>,
    /// Redacted error when failed/cancelled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    /// True when this transition needs human attention.
    #[serde(default)]
    pub needs_attention: bool,
}

/// Event payload for frozen beta candidate manifests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentCandidateEventPayload {
    /// Candidate id.
    pub candidate_id: EnvironmentCandidateId,
    /// Scoped environment when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_id: Option<EnvironmentId>,
    /// Candidate status.
    pub status: CandidateStatus,
    /// Immutable manifest digest.
    pub digest: String,
    /// Selected task ids.
    pub task_ids: Vec<TaskId>,
}

/// Returns true when a provider configuration value is safe (no raw secrets).
#[must_use]
pub fn provider_config_is_safe(config: &Metadata) -> bool {
    core_rules::validate_provider_config(&serde_json::Value::Object(config.clone())).is_ok()
}

/// Parses an environment kind label for tolerant clients.
#[must_use]
pub fn parse_environment_kind(value: &str) -> Option<EnvironmentKind> {
    EnvironmentKind::parse(value)
}

impl FromStr for EnvironmentKind {
    type Err = WireIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value).ok_or(WireIdError::InvalidFormat)
    }
}

/// Owner-authorized provider secret binding view (never contains secret values).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentSecretBindingView {
    /// Binding id.
    pub id: EnvironmentSecretBindingId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Binding purpose (`gitea_actions`, `generic_webhook` or `push_evidence`).
    pub provider: String,
    /// Non-secret secret reference (`secret://`, `env://`, `vault://`, `ref://`).
    pub secret_ref: String,
    /// Normalized provider destination authorized for the reference.
    pub destination: String,
    /// Global owner/admin account that authorized the binding.
    pub authorized_by: AccountId,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// List response for owner-authorized provider secret bindings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvironmentSecretBindingListResponse {
    /// Bindings ordered by provider/secret reference/destination.
    pub items: Vec<EnvironmentSecretBindingView>,
}

/// Request to authorize a provider secret reference for a project and destination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateEnvironmentSecretBindingRequest {
    /// Binding purpose (`gitea_actions`, `generic_webhook` or `push_evidence`).
    pub provider: String,
    /// Non-secret secret reference.
    pub secret_ref: String,
    /// Provider destination URL (Gitea repository URL or webhook/status/cancel URL).
    pub destination: String,
}

impl Validate for CreateEnvironmentSecretBindingRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let provider = self.provider.trim().to_ascii_lowercase();
        if !matches!(
            provider.as_str(),
            "gitea_actions" | "gitea" | "generic_webhook" | "webhook" | "push_evidence"
        ) {
            issues.push(ValidationIssue::body(
                "/provider",
                "invalid_value",
                "Provider must be gitea_actions, generic_webhook or push_evidence.",
            ));
        }
        let secret_ref = self.secret_ref.trim();
        if !core_rules::is_allowed_secret_reference(secret_ref)
            || core_rules::looks_like_raw_secret(secret_ref)
        {
            issues.push(ValidationIssue::body(
                "/secret_ref",
                "forbidden_secret",
                "Use a non-secret secret reference such as secret://...",
            ));
        }
        if core_rules::validate_environment_url(&self.destination).is_err() {
            issues.push(ValidationIssue::body(
                "/destination",
                "invalid_format",
                "Destination must be an http(s) URL without credentials, query or fragment.",
            ));
        }
        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn uuid7() -> Uuid {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let value = COUNTER.fetch_add(1, Ordering::Relaxed);
        Uuid::parse_str(&format!("0193b7a2-5c1e-7f30-9a44-{value:012x}")).expect("uuid7")
    }

    #[test]
    fn create_environment_validation_rejects_secrets_protected_branch_and_auto_production() {
        let valid = CreateEnvironmentRequest {
            name: "Alpha".to_owned(),
            slug: "alpha".to_owned(),
            kind: EnvironmentKind::Alpha,
            order: None,
            url: Some("https://alpha.example.invalid".to_owned()),
            target_branch: Some("dev".to_owned()),
            target_tag: None,
            deploy_policy: Some(DeployPolicy::Auto),
            provider_config: Metadata::new(),
            required_approvals: None,
            protected: None,
            status: None,
        };
        assert!(valid.validate().is_ok());

        let mut production_auto = valid.clone();
        production_auto.kind = EnvironmentKind::Production;
        production_auto.deploy_policy = Some(DeployPolicy::Auto);
        production_auto.protected = Some(true);
        assert!(production_auto.validate().is_err());

        let mut production_manual = valid.clone();
        production_manual.kind = EnvironmentKind::Production;
        production_manual.deploy_policy = Some(DeployPolicy::Manual);
        production_manual.protected = Some(true);
        assert!(production_manual.validate().is_err());

        let mut production_ok = valid.clone();
        production_ok.kind = EnvironmentKind::Production;
        production_ok.deploy_policy = Some(DeployPolicy::Approval);
        production_ok.protected = Some(true);
        assert!(production_ok.validate().is_ok());

        for kind in [
            EnvironmentKind::Alpha,
            EnvironmentKind::Beta,
            EnvironmentKind::Custom,
        ] {
            let mut approval_non_production = valid.clone();
            approval_non_production.kind = kind;
            approval_non_production.deploy_policy = Some(DeployPolicy::Approval);
            approval_non_production.protected = Some(false);
            let issues = approval_non_production
                .validate()
                .expect_err("approval is production-only");
            assert!(issues.iter().any(|issue| issue.path == "/deploy_policy"));
        }

        let update_approval = UpdateEnvironmentRequest {
            deploy_policy: Some(DeployPolicy::Approval),
            kind: Some(EnvironmentKind::Beta),
            ..UpdateEnvironmentRequest::default()
        };
        let issues = update_approval
            .validate()
            .expect_err("unsupported update approval policy rejected");
        assert!(issues.iter().any(|issue| issue.path == "/deploy_policy"));

        let update_production_manual = UpdateEnvironmentRequest {
            deploy_policy: Some(DeployPolicy::Manual),
            kind: Some(EnvironmentKind::Production),
            protected: Some(true),
            ..UpdateEnvironmentRequest::default()
        };
        let issues = update_production_manual
            .validate()
            .expect_err("production manual policy rejected");
        assert!(issues.iter().any(|issue| issue.path == "/deploy_policy"));

        let update_production_ok = UpdateEnvironmentRequest {
            deploy_policy: Some(DeployPolicy::Approval),
            kind: Some(EnvironmentKind::Production),
            ..UpdateEnvironmentRequest::default()
        };
        assert!(update_production_ok.validate().is_ok());

        let mut secret = valid.clone();
        secret.provider_config = json!({"provider": "gitea_actions", "token": "raw"})
            .as_object()
            .cloned()
            .expect("object");
        assert!(secret.validate().is_err());

        let mut safe_ref = valid.clone();
        safe_ref.provider_config = json!({
            "provider": "gitea_actions",
            "workflow": ".gitea/workflows/deploy.yml",
            "secret_ref": "secret://atrium/gitea-token"
        })
        .as_object()
        .cloned()
        .expect("object");
        assert!(safe_ref.validate().is_ok());

        let mut protected_branch = valid.clone();
        protected_branch.target_branch = Some("main".to_owned());
        assert!(protected_branch.validate().is_err());

        let mut credential_url = valid.clone();
        credential_url.url = Some("https://user:pass@alpha.invalid".to_owned());
        assert!(credential_url.validate().is_err());
    }

    #[test]
    fn deployment_and_production_requests_validate_required_fields() {
        let sha = "a".repeat(40);
        let base_trigger = TriggerDeploymentRequest {
            source_type: DeploymentSourceType::Commit,
            source_ref: None,
            commit_sha: sha.clone(),
            version_tag: Some("v1.2.3".to_owned()),
            task_id: None,
            candidate_id: None,
            reason: None,
            expected_revision: None,
        };
        assert!(base_trigger.validate().is_ok());
        let mut short = base_trigger.clone();
        short.commit_sha = "abc".to_owned();
        assert!(short.validate().is_err());
        let mut branch = base_trigger.clone();
        branch.source_type = DeploymentSourceType::Branch;
        branch.source_ref = Some("main".to_owned());
        assert!(branch.validate().is_err());
        let mut branch_ok = base_trigger.clone();
        branch_ok.source_type = DeploymentSourceType::Branch;
        branch_ok.source_ref = Some("dev".to_owned());
        assert!(branch_ok.validate().is_ok());
        let mut missing_ref = base_trigger.clone();
        missing_ref.source_type = DeploymentSourceType::Tag;
        assert!(missing_ref.validate().is_err());
        let mut max_tag = base_trigger.clone();
        max_tag.version_tag = Some("t".repeat(256));
        assert!(max_tag.validate().is_ok());
        let mut too_long_tag = base_trigger.clone();
        too_long_tag.version_tag = Some("t".repeat(257));
        let tag_issues = too_long_tag.validate().expect_err("tag too long");
        assert!(tag_issues.iter().any(|issue| issue.path == "/version_tag"));
        let unsafe_tag = PromoteCandidateRequest {
            version_tag: Some("v1@bad".to_owned()),
            ..Default::default()
        };
        assert!(unsafe_tag.validate().is_err());
        let promote_max_tag = PromoteCandidateRequest {
            version_tag: Some("t".repeat(256)),
            ..Default::default()
        };
        assert!(promote_max_tag.validate().is_ok());
        let promote_too_long = PromoteCandidateRequest {
            version_tag: Some("t".repeat(257)),
            ..Default::default()
        };
        assert!(
            promote_too_long
                .validate()
                .expect_err("tag too long")
                .iter()
                .any(|issue| issue.path == "/version_tag")
        );

        let production = ProductionDeployRequest {
            beta_deployment_id: EnvironmentDeploymentId::from_uuid(uuid7()),
            reason: " ".to_owned(),
            confirmed: false,
            expected_revision: None,
        };
        let issues = production.validate().expect_err("invalid");
        assert!(issues.iter().any(|issue| issue.path == "/reason"));
        assert!(issues.iter().any(|issue| issue.path == "/confirmed"));
        let production_ok = ProductionDeployRequest {
            beta_deployment_id: EnvironmentDeploymentId::from_uuid(uuid7()),
            reason: "Promote stable beta".to_owned(),
            confirmed: true,
            expected_revision: Some(2),
        };
        assert!(production_ok.validate().is_ok());
    }

    #[test]
    fn candidate_request_requires_done_selection_tests_and_no_conflicts() {
        let good = CreateCandidateRequest {
            name: "Beta 1".to_owned(),
            task_ids: vec![TaskId::from_uuid(uuid7())],
            expected_task_revisions: None,
            tests_passed: true,
            test_summary: "cargo test".to_owned(),
            conflicts: vec![],
            environment_id: None,
            expected_revision: None,
        };
        assert!(good.validate().is_ok());

        let mut selected = good.clone();
        selected.expected_revision = Some(3);
        assert!(selected.validate().is_err());
        selected.environment_id = Some(EnvironmentId::from_uuid(uuid7()));
        for revisions in [vec![], vec![0], vec![2, 1]] {
            selected.expected_task_revisions = Some(revisions);
            assert!(selected.validate().is_err());
        }
        selected.expected_task_revisions = Some(vec![2]);
        assert!(selected.validate().is_ok());
        selected.expected_revision = Some(0);
        assert!(selected.validate().is_err());

        let mut duplicate = good.clone();
        duplicate.task_ids.push(good.task_ids[0]);
        assert!(duplicate.validate().is_err());

        let mut failed_tests = good.clone();
        failed_tests.tests_passed = false;
        assert!(failed_tests.validate().is_err());

        let mut conflict = good.clone();
        conflict.conflicts = vec!["file.txt".to_owned()];
        assert!(conflict.validate().is_err());

        let empty = CreateCandidateRequest {
            task_ids: vec![],
            ..good.clone()
        };
        assert!(empty.validate().is_err());

        let mut large = good;
        large.task_ids = (0..5001).map(|_| TaskId::from_uuid(uuid7())).collect();
        assert!(
            large.validate().is_ok(),
            "there is no lifetime merge-history ceiling for candidate selection"
        );
    }

    #[test]
    fn enum_round_trips_and_ids_validate_uuidv7() {
        for kind in [
            EnvironmentKind::Alpha,
            EnvironmentKind::Beta,
            EnvironmentKind::Production,
            EnvironmentKind::Custom,
        ] {
            assert_eq!(EnvironmentKind::parse(kind.as_str()), Some(kind));
            assert_eq!(EnvironmentKind::from_core(kind.to_core()), kind);
        }
        for status in [
            DeploymentStatus::Queued,
            DeploymentStatus::Building,
            DeploymentStatus::Deploying,
            DeploymentStatus::Succeeded,
            DeploymentStatus::Failed,
            DeploymentStatus::Cancelled,
            DeploymentStatus::RolledBack,
        ] {
            assert_eq!(DeploymentStatus::parse(status.as_str()), Some(status));
            assert_eq!(DeploymentStatus::from_core(status.to_core()), status);
        }
        let id = EnvironmentId::from_uuid(uuid7());
        assert_eq!(EnvironmentId::parse(&id.to_string()).expect("parse"), id);
        assert!(EnvironmentId::parse("not-a-uuid").is_err());
    }
}
