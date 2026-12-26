#![allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::map_unwrap_or,
    clippy::redundant_closure_for_method_calls,
    clippy::needless_question_mark,
    clippy::collapsible_if,
    clippy::similar_names,
    clippy::option_if_let_else,
    clippy::manual_let_else,
    clippy::doc_markdown,
    clippy::missing_panics_doc,
    clippy::ignored_unit_patterns,
    clippy::uninlined_format_args
)]
//! Durable Environment Management services (AT-S16).
//!
//! Every operation is project-scoped, audited in the same transaction as the state mutation and
//! emits append-only project events for SSE. Production deployments only accept explicit human
//! approvals referencing the latest succeeded beta snapshot; a deployment only becomes
//! `succeeded` when a provider report confirms the exact commit sha and (when present) tag.

use std::collections::{BTreeMap, BTreeSet};

use atrium_contracts::common::Metadata;
use atrium_contracts::environments::{
    CANDIDATE_CREATED_EVENT, CancelDeploymentRequest, CandidateManifestView, CandidateStatus,
    CandidateTaskView, CreateCandidateRequest, CreateEnvironmentRequest,
    CreateEnvironmentSecretBindingRequest, DEPLOYMENT_STATUS_CHANGED_EVENT, DeployPolicy,
    DeploymentSourceType, DeploymentStatus, ENVIRONMENT_CREATED_EVENT, ENVIRONMENT_DELETED_EVENT,
    ENVIRONMENT_UPDATED_EVENT, EnvironmentCandidateEventPayload, EnvironmentCandidateId,
    EnvironmentCandidateListResponse, EnvironmentCandidateView,
    EnvironmentDeploymentEventListResponse, EnvironmentDeploymentEventView,
    EnvironmentDeploymentId, EnvironmentDeploymentListResponse, EnvironmentDeploymentView,
    EnvironmentEventPayload, EnvironmentId, EnvironmentListResponse, EnvironmentSecretBindingId,
    EnvironmentSecretBindingListResponse, EnvironmentSecretBindingView, EnvironmentStatus,
    EnvironmentView, ProductionDeployRequest, ProductionTargetView, PromoteCandidateRequest,
    RollbackDeploymentRequest, TaskDeploymentSummaryView, TaskDeploymentView,
    TriggerDeploymentRequest, UpdateEnvironmentRequest,
};
use atrium_contracts::ids::{AccountId, ProjectId, TaskId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue};
use atrium_core::environments::{
    self as rules, AutoDeployDecision, BetaCandidateInput, CandidateCompositionRequest,
    CandidateCompositionTask, CandidateHistoryEntry, CandidateTaskInput,
    DeployPolicy as CorePolicy, DeploymentSourceType as CoreSourceType,
    DeploymentStatus as CoreDeploymentStatus, EnvironmentKind as CoreKind,
    EnvironmentStatus as CoreStatus, ProductionApprovalProgress, ProductionDeployInput,
    candidate_composition_request_digest, candidate_promotion_idempotency_key,
    commit_is_verified_ancestor, deployment_idempotency_key, evaluate_alpha_auto_deploy,
    evaluate_production_approval_threshold, evaluate_production_deploy,
    resolve_candidate_composition_baseline, validate_beta_candidate,
    validate_candidate_composition_report, validate_deployment_transition,
    validate_environment_config, validate_rollback,
};
use atrium_core::redaction::RedactionConfig;
use axum::http::HeaderMap;
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::access::Actor;
use crate::api::http::timestamp_from_datetime;
use crate::audit::{AuditRecord, AuditRepository};
use crate::auth::Principal;
use crate::environments::error::EnvironmentError;
use crate::environments::provider::{
    EnvironmentProviderRegistry, ProviderCandidateCompositionRequest, ProviderCandidateFacts,
    ProviderDeploymentRequest, ProviderReportedStatus, ProviderSecretBinding, ProviderStatusReport,
    canonical_provider_name, provider_handle_matches_configuration,
    provider_secret_binding_requirements, provider_secret_bindings_cover, sanitize_provider_url,
    validate_provider_config_shape,
};
use crate::queue::tx::{NewEvent, append_event_in_tx, record_audit_in_tx};
use crate::queue::{QueueActor, QueueError};

pub(crate) mod push;

const ENV_COLUMNS: &str = concat!(
    "id, project_id, name, slug, kind, sort_order, url, target_branch, target_tag, ",
    "deploy_policy, provider_config, required_approvals, protected, current_deployment_id, ",
    "status, revision, created_at, updated_at"
);

const DEPLOYMENT_COLUMNS: &str = concat!(
    "id, project_id, environment_id, candidate_id, task_id, source_type, source_ref, ",
    "commit_sha, version_tag, status, requested_by, approved_by, reason, external_run_url, ",
    "error, idempotency_key, snapshot, provider_handle, provider_status, confirmed_commit_sha, ",
    "confirmed_version_tag, rollback_of_deployment_id, started_at, finished_at, revision, ",
    "created_at, updated_at"
);

const CANDIDATE_COLUMNS: &str = concat!(
    "id, project_id, environment_id, name, status, digest, manifest, created_by, ",
    "promoted_deployment_id, revision, created_at, updated_at, frozen_at, request_digest, ",
    "composed_commit_sha, composition_tree_sha, artifact_digest, composition_provider"
);

fn safe_error_text(text: &str) -> String {
    RedactionConfig::default()
        .with_max_chars(1000)
        .redact_text(text)
}

fn ts(value: OffsetDateTime) -> Result<Timestamp, EnvironmentError> {
    timestamp_from_datetime(value).map_err(|_| EnvironmentError::CorruptRow("timestamp"))
}

fn opt_ts(value: Option<OffsetDateTime>) -> Result<Option<Timestamp>, EnvironmentError> {
    value.map(ts).transpose()
}

fn map_queue_error(error: QueueError) -> EnvironmentError {
    match error {
        QueueError::Database(error) => EnvironmentError::Database(error),
        QueueError::RevisionConflict { current } => EnvironmentError::RevisionConflict { current },
        QueueError::IdempotencyConflict(_) => EnvironmentError::IdempotencyConflict,
        QueueError::CorruptRow(context) => EnvironmentError::CorruptRow(context),
        other => EnvironmentError::Conflict(safe_error_text(&other.to_string())),
    }
}

fn parse_kind(raw: &str) -> Result<CoreKind, EnvironmentError> {
    CoreKind::parse(raw).ok_or(EnvironmentError::CorruptRow("environment_kind"))
}

fn parse_policy(raw: &str) -> Result<CorePolicy, EnvironmentError> {
    CorePolicy::parse(raw).ok_or(EnvironmentError::CorruptRow("deploy_policy"))
}

fn parse_env_status(raw: &str) -> Result<CoreStatus, EnvironmentError> {
    CoreStatus::parse(raw).ok_or(EnvironmentError::CorruptRow("environment_status"))
}

fn parse_source_type(raw: &str) -> Result<CoreSourceType, EnvironmentError> {
    CoreSourceType::parse(raw).ok_or(EnvironmentError::CorruptRow("deployment_source_type"))
}

fn parse_deployment_status(raw: &str) -> Result<CoreDeploymentStatus, EnvironmentError> {
    CoreDeploymentStatus::parse(raw).ok_or(EnvironmentError::CorruptRow("deployment_status"))
}

fn parse_candidate_status(
    raw: &str,
) -> Result<atrium_core::environments::CandidateStatus, EnvironmentError> {
    atrium_core::environments::CandidateStatus::parse(raw)
        .ok_or(EnvironmentError::CorruptRow("candidate_status"))
}

fn json_object(value: Value) -> Metadata {
    match value {
        Value::Object(map) => map,
        _ => Metadata::new(),
    }
}

/// Maximum task ids embedded in a single SSE event payload.
///
/// Large beta candidate manifests (more than 1,000 merged tasks) must stay below the global event
/// payload ceiling; desktop clients invalidate the task-deployments query prefix regardless, so
/// event attribution can be bounded without losing reconciliation.
const MAX_EVENT_TASK_IDS: usize = 200;

/// Task ids attributed to a deployment snapshot: the direct task column plus immutable candidate
/// manifest tasks. Used in server events so desktop task deployment summaries reconcile from real
/// event payloads.
fn deployment_task_ids(deployment: &DeploymentRecord) -> Vec<String> {
    let mut ids = Vec::new();
    if let Some(task_id) = deployment.task_id {
        ids.push(task_id.to_string());
    }
    if ids.len() >= MAX_EVENT_TASK_IDS {
        return ids;
    }
    if let Some(snapshot_task) = deployment
        .snapshot
        .get("task_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| Uuid::parse_str(value).is_ok())
    {
        let owned = snapshot_task.to_owned();
        if !ids.contains(&owned) {
            ids.push(owned);
        }
    }
    if let Some(tasks) = deployment
        .snapshot
        .get("manifest")
        .and_then(|manifest| manifest.get("tasks"))
        .and_then(Value::as_array)
    {
        for task in tasks {
            if ids.len() >= MAX_EVENT_TASK_IDS {
                break;
            }
            if let Some(task_id) = task
                .get("task_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| Uuid::parse_str(value).is_ok())
            {
                let owned = task_id.to_owned();
                if !ids.contains(&owned) {
                    ids.push(owned);
                }
            }
        }
    }
    ids
}

/// Persisted environment row.
#[derive(Debug, Clone)]
pub struct EnvironmentRecord {
    /// Environment id.
    pub id: Uuid,
    /// Owning project.
    pub project_id: Uuid,
    /// Display name.
    pub name: String,
    /// Slug.
    pub slug: String,
    /// Kind label.
    pub kind: CoreKind,
    /// Sort order.
    pub sort_order: i32,
    /// Public URL.
    pub url: Option<String>,
    /// Target branch.
    pub target_branch: Option<String>,
    /// Target tag.
    pub target_tag: Option<String>,
    /// Deploy policy.
    pub deploy_policy: CorePolicy,
    /// Non-secret provider config.
    pub provider_config: Value,
    /// Required approvals.
    pub required_approvals: u32,
    /// Protected flag.
    pub protected: bool,
    /// Current confirmed deployment.
    pub current_deployment_id: Option<Uuid>,
    /// Status.
    pub status: CoreStatus,
    /// Revision.
    pub revision: u64,
    /// Created timestamp.
    pub created_at: OffsetDateTime,
    /// Updated timestamp.
    pub updated_at: OffsetDateTime,
}

impl EnvironmentRecord {
    fn from_row(row: &sqlx::postgres::PgRow) -> Result<Self, EnvironmentError> {
        let kind_raw: String = row.try_get("kind")?;
        let policy_raw: String = row.try_get("deploy_policy")?;
        let status_raw: String = row.try_get("status")?;
        let provider_config: Json<Value> = row.try_get("provider_config")?;
        Ok(Self {
            id: row.try_get("id")?,
            project_id: row.try_get("project_id")?,
            name: row.try_get("name")?,
            slug: row.try_get("slug")?,
            kind: parse_kind(&kind_raw)?,
            sort_order: row.try_get("sort_order")?,
            url: row.try_get("url")?,
            target_branch: row.try_get("target_branch")?,
            target_tag: row.try_get("target_tag")?,
            deploy_policy: parse_policy(&policy_raw)?,
            provider_config: provider_config.0,
            required_approvals: u32::try_from(row.try_get::<i32, _>("required_approvals")?)
                .map_err(|_| EnvironmentError::CorruptRow("required_approvals"))?,
            protected: row.try_get("protected")?,
            current_deployment_id: row.try_get("current_deployment_id")?,
            status: parse_env_status(&status_raw)?,
            revision: u64::try_from(row.try_get::<i64, _>("revision")?)
                .map_err(|_| EnvironmentError::CorruptRow("environment_revision"))?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    }

    fn to_view(
        &self,
        last_deployment: Option<EnvironmentDeploymentView>,
        current_deployment: Option<EnvironmentDeploymentView>,
    ) -> Result<EnvironmentView, EnvironmentError> {
        let current_deployment_id = current_deployment.as_ref().map(|view| view.id);
        Ok(EnvironmentView {
            id: EnvironmentId::from_uuid(self.id),
            project_id: ProjectId::from_uuid(self.project_id),
            name: self.name.clone(),
            slug: self.slug.clone(),
            kind: atrium_contracts::environments::EnvironmentKind::from_core(self.kind),
            order: self.sort_order,
            url: self.url.clone(),
            target_branch: self.target_branch.clone(),
            target_tag: self.target_tag.clone(),
            deploy_policy: DeployPolicy::from_core(self.deploy_policy),
            provider_config: json_object(self.provider_config.clone()),
            required_approvals: self.required_approvals,
            protected: self.protected,
            current_deployment_id,
            status: EnvironmentStatus::from_core(self.status),
            revision: self.revision,
            created_at: ts(self.created_at)?,
            updated_at: ts(self.updated_at)?,
            last_deployment,
            current_deployment,
            push_observation: None,
        })
    }
}

/// Persisted deployment row.
#[derive(Debug, Clone)]
pub struct DeploymentRecord {
    /// Deployment id.
    pub id: Uuid,
    /// Project id.
    pub project_id: Uuid,
    /// Environment id.
    pub environment_id: Uuid,
    /// Candidate id.
    pub candidate_id: Option<Uuid>,
    /// Source task id.
    pub task_id: Option<Uuid>,
    /// Source type.
    pub source_type: CoreSourceType,
    /// Source ref.
    pub source_ref: Option<String>,
    /// Exact commit.
    pub commit_sha: String,
    /// Version/tag.
    pub version_tag: Option<String>,
    /// Status.
    pub status: CoreDeploymentStatus,
    /// Requester account.
    pub requested_by: Option<Uuid>,
    /// Approver account.
    pub approved_by: Option<Uuid>,
    /// Reason.
    pub reason: Option<String>,
    /// External run URL.
    pub external_run_url: Option<String>,
    /// Redacted error.
    pub error: Option<String>,
    /// Idempotency key.
    pub idempotency_key: String,
    /// Immutable snapshot.
    pub snapshot: Value,
    /// Non-secret provider handle.
    pub provider_handle: Value,
    /// Provider status label.
    pub provider_status: Option<String>,
    /// Confirmed commit.
    pub confirmed_commit_sha: Option<String>,
    /// Confirmed tag.
    pub confirmed_version_tag: Option<String>,
    /// Rollback target source deployment.
    pub rollback_of_deployment_id: Option<Uuid>,
    /// Started timestamp.
    pub started_at: Option<OffsetDateTime>,
    /// Finished timestamp.
    pub finished_at: Option<OffsetDateTime>,
    /// Revision.
    pub revision: u64,
    /// Created timestamp.
    pub created_at: OffsetDateTime,
    /// Updated timestamp.
    pub updated_at: OffsetDateTime,
}

impl DeploymentRecord {
    fn from_row(row: &sqlx::postgres::PgRow) -> Result<Self, EnvironmentError> {
        let source_raw: String = row.try_get("source_type")?;
        let status_raw: String = row.try_get("status")?;
        let snapshot: Json<Value> = row.try_get("snapshot")?;
        let provider_handle: Json<Value> = row.try_get("provider_handle")?;
        Ok(Self {
            id: row.try_get("id")?,
            project_id: row.try_get("project_id")?,
            environment_id: row.try_get("environment_id")?,
            candidate_id: row.try_get("candidate_id")?,
            task_id: row.try_get("task_id")?,
            source_type: parse_source_type(&source_raw)?,
            source_ref: row.try_get("source_ref")?,
            commit_sha: row.try_get("commit_sha")?,
            version_tag: row.try_get("version_tag")?,
            status: parse_deployment_status(&status_raw)?,
            requested_by: row.try_get("requested_by")?,
            approved_by: row.try_get("approved_by")?,
            reason: row.try_get("reason")?,
            external_run_url: row.try_get("external_run_url")?,
            error: row.try_get("error")?,
            idempotency_key: row.try_get("idempotency_key")?,
            snapshot: snapshot.0,
            provider_handle: provider_handle.0,
            provider_status: row.try_get("provider_status")?,
            confirmed_commit_sha: row.try_get("confirmed_commit_sha")?,
            confirmed_version_tag: row.try_get("confirmed_version_tag")?,
            rollback_of_deployment_id: row.try_get("rollback_of_deployment_id")?,
            started_at: row.try_get("started_at")?,
            finished_at: row.try_get("finished_at")?,
            revision: u64::try_from(row.try_get::<i64, _>("revision")?)
                .map_err(|_| EnvironmentError::CorruptRow("deployment_revision"))?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    }

    fn to_view(&self) -> Result<EnvironmentDeploymentView, EnvironmentError> {
        Ok(EnvironmentDeploymentView {
            id: EnvironmentDeploymentId::from_uuid(self.id),
            project_id: ProjectId::from_uuid(self.project_id),
            environment_id: EnvironmentId::from_uuid(self.environment_id),
            source_type: DeploymentSourceType::from_core(self.source_type),
            source_ref: self.source_ref.clone(),
            commit_sha: self.commit_sha.clone(),
            version_tag: self.version_tag.clone(),
            status: DeploymentStatus::from_core(self.status),
            requested_by: self.requested_by.map(AccountId::from_uuid),
            approved_by: self.approved_by.map(AccountId::from_uuid),
            reason: self.reason.clone(),
            external_run_url: self.external_run_url.clone(),
            error: self.error.clone(),
            idempotency_key: self.idempotency_key.clone(),
            snapshot: json_object(self.snapshot.clone()),
            candidate_id: self.candidate_id.map(EnvironmentCandidateId::from_uuid),
            task_id: self.task_id.map(TaskId::from_uuid),
            rollback_of_deployment_id: self
                .rollback_of_deployment_id
                .map(EnvironmentDeploymentId::from_uuid),
            confirmed_commit_sha: self.confirmed_commit_sha.clone(),
            confirmed_version_tag: self.confirmed_version_tag.clone(),
            provider_status: self.provider_status.clone(),
            created_at: ts(self.created_at)?,
            updated_at: ts(self.updated_at)?,
            started_at: opt_ts(self.started_at)?,
            finished_at: opt_ts(self.finished_at)?,
        })
    }
}

/// Persisted candidate row.
#[derive(Debug, Clone)]
pub struct CandidateRecord {
    /// Candidate id.
    pub id: Uuid,
    /// Project id.
    pub project_id: Uuid,
    /// Optional env scope.
    pub environment_id: Option<Uuid>,
    /// Name.
    pub name: String,
    /// Status.
    pub status: atrium_core::environments::CandidateStatus,
    /// Digest.
    pub digest: String,
    /// Manifest JSON.
    pub manifest: Value,
    /// Creator.
    pub created_by: Option<Uuid>,
    /// Promoted deployment.
    pub promoted_deployment_id: Option<Uuid>,
    /// Revision.
    pub revision: u64,
    /// Created.
    pub created_at: OffsetDateTime,
    /// Frozen.
    pub frozen_at: Option<OffsetDateTime>,
    /// Deterministic composition request digest.
    pub request_digest: Option<String>,
    /// Exact composed commit SHA column (mirrors manifest head_commit for frozen rows).
    pub composed_commit_sha: Option<String>,
    /// Exact composed tree SHA column.
    pub composition_tree_sha: Option<String>,
    /// Immutable artifact digest column.
    pub artifact_digest: Option<String>,
    /// Provider/CI that composed and tested the candidate.
    pub composition_provider: Option<String>,
}

impl CandidateRecord {
    fn from_row(row: &sqlx::postgres::PgRow) -> Result<Self, EnvironmentError> {
        let status_raw: String = row.try_get("status")?;
        let manifest: Json<Value> = row.try_get("manifest")?;
        Ok(Self {
            id: row.try_get("id")?,
            project_id: row.try_get("project_id")?,
            environment_id: row.try_get("environment_id")?,
            name: row.try_get("name")?,
            status: parse_candidate_status(&status_raw)?,
            digest: row.try_get("digest")?,
            manifest: manifest.0,
            created_by: row.try_get("created_by")?,
            promoted_deployment_id: row.try_get("promoted_deployment_id")?,
            revision: u64::try_from(row.try_get::<i64, _>("revision")?)
                .map_err(|_| EnvironmentError::CorruptRow("candidate_revision"))?,
            created_at: row.try_get("created_at")?,
            frozen_at: row.try_get("frozen_at")?,
            request_digest: row.try_get("request_digest")?,
            composed_commit_sha: row.try_get("composed_commit_sha")?,
            composition_tree_sha: row.try_get("composition_tree_sha")?,
            artifact_digest: row.try_get("artifact_digest")?,
            composition_provider: row.try_get("composition_provider")?,
        })
    }

    fn to_view(&self) -> Result<EnvironmentCandidateView, EnvironmentError> {
        let head_commit = self
            .manifest
            .get("head_commit")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let tasks = self
            .manifest
            .get("tasks")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let task_id = item.get("task_id").and_then(Value::as_str)?;
                        let merge_commit = item.get("merge_commit").and_then(Value::as_str)?;
                        let parsed = Uuid::parse_str(task_id).ok()?;
                        Some(CandidateTaskView {
                            task_id: TaskId::from_uuid(parsed),
                            merge_commit: merge_commit.to_owned(),
                            base_commit: item
                                .get("base_commit")
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                            head_commit: item
                                .get("head_commit")
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let test_summary = self
            .manifest
            .get("test_summary")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let verification = self.manifest.get("verification");
        let verified = verification
            .and_then(|value| value.get("authority"))
            .and_then(Value::as_str)
            == Some("server")
            && verification
                .and_then(|value| value.get("verified"))
                .and_then(Value::as_bool)
                == Some(true);
        let selection_contiguous = verification
            .and_then(|value| value.get("selection_contiguous"))
            .and_then(Value::as_bool)
            == Some(true);
        let tree_sha = self
            .manifest
            .get("tree_sha")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| self.composition_tree_sha.clone());
        let artifact_digest = self
            .manifest
            .get("artifact_digest")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| self.artifact_digest.clone());
        let request_digest = self.request_digest.clone();
        let base_commit = self
            .manifest
            .get("base_commit")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let verified_ancestors = self
            .manifest
            .get("verified_ancestors")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let frozen_at = match self.frozen_at {
            Some(value) => ts(value)?,
            None => ts(self.created_at)?,
        };
        Ok(EnvironmentCandidateView {
            id: EnvironmentCandidateId::from_uuid(self.id),
            project_id: ProjectId::from_uuid(self.project_id),
            environment_id: self.environment_id.map(EnvironmentId::from_uuid),
            name: self.name.clone(),
            status: CandidateStatus::parse(self.status.as_str()).unwrap_or(CandidateStatus::Frozen),
            digest: self.digest.clone(),
            manifest: CandidateManifestView {
                name: self.name.clone(),
                head_commit,
                tasks,
                test_summary,
                digest: self.digest.clone(),
                verified,
                selection_contiguous,
                tree_sha,
                artifact_digest,
                request_digest,
                base_commit,
                verified_ancestors,
            },
            created_by: self
                .created_by
                .map_or_else(|| AccountId::from_uuid(Uuid::nil()), AccountId::from_uuid),
            created_at: ts(self.created_at)?,
            frozen_at,
            promoted_deployment_id: self
                .promoted_deployment_id
                .map(EnvironmentDeploymentId::from_uuid),
        })
    }
}

async fn load_environment_row(
    pool: &PgPool,
    project_id: Uuid,
    environment_id: Uuid,
) -> Result<EnvironmentRecord, EnvironmentError> {
    let sql = format!("SELECT {ENV_COLUMNS} FROM environments WHERE project_id = $1 AND id = $2");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(environment_id)
        .fetch_optional(pool)
        .await?
        .ok_or(EnvironmentError::NotFound)?;
    EnvironmentRecord::from_row(&row)
}

async fn load_environment_row_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    environment_id: Uuid,
    lock: bool,
) -> Result<EnvironmentRecord, EnvironmentError> {
    let sql = if lock {
        format!(
            "SELECT {ENV_COLUMNS} FROM environments WHERE project_id = $1 AND id = $2 FOR UPDATE"
        )
    } else {
        format!("SELECT {ENV_COLUMNS} FROM environments WHERE project_id = $1 AND id = $2")
    };
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(environment_id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(EnvironmentError::NotFound)?;
    EnvironmentRecord::from_row(&row)
}

async fn load_deployment_row_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    environment_id: Uuid,
    deployment_id: Uuid,
    lock: bool,
) -> Result<DeploymentRecord, EnvironmentError> {
    let sql = if lock {
        format!(
            "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
             WHERE project_id = $1 AND environment_id = $2 AND id = $3 FOR UPDATE"
        )
    } else {
        format!(
            "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
             WHERE project_id = $1 AND environment_id = $2 AND id = $3"
        )
    };
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(environment_id)
        .bind(deployment_id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(EnvironmentError::NotFound)?;
    DeploymentRecord::from_row(&row)
}

async fn latest_deployment_for_environment(
    pool: &PgPool,
    environment_id: Uuid,
) -> Result<Option<EnvironmentDeploymentView>, EnvironmentError> {
    let sql = format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(environment_id)
        .fetch_optional(pool)
        .await?;
    row.as_ref()
        .map(DeploymentRecord::from_row)
        .transpose()?
        .map(|record| record.to_view())
        .transpose()
}

fn deployment_matches_configured_destination(
    provider_config: &Value,
    deployment: &DeploymentRecord,
    recorded: Option<&RecordedDispatch>,
) -> bool {
    !crate::environments::provider::push::enabled(provider_config)
        && deployment.status == CoreDeploymentStatus::Succeeded
        && dispatch_identity_error(provider_config, deployment, recorded).is_none()
        && provider_handle_matches_configuration(
            provider_config,
            deployment.source_ref.as_deref(),
            &deployment.provider_handle,
        )
}

/// Use the same immutable dispatch and destination checks as the environment view.
/// For a report, hold the plan's deployments stable through the final acceptance decision.
pub(crate) async fn acceptance_deployments(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    version: Option<Uuid>,
) -> Result<Vec<Uuid>, EnvironmentError> {
    let lock = if version.is_some() {
        "FOR SHARE OF e, d"
    } else {
        ""
    };
    let query = format!(
        "SELECT d.*, e.provider_config, dispatch.payload AS dispatch_payload,
                EXISTS(SELECT FROM confirmed_push_deployments x WHERE x.id=d.id) AS observed
         FROM environments e
         JOIN environment_deployments d ON d.id=e.current_deployment_id
              AND d.environment_id=e.id AND d.project_id=e.project_id
         LEFT JOIN LATERAL (
             SELECT payload FROM environment_deployment_events
             WHERE deployment_id=d.id AND event_type='provider_dispatched'
             ORDER BY id DESC LIMIT 1
         ) dispatch ON true
         WHERE e.project_id=$1 AND e.status='active' AND NOT e.protected
           AND e.kind IN ('alpha','custom') AND d.status='succeeded'
           AND d.confirmed_commit_sha=d.commit_sha
           AND ($2::uuid IS NULL OR EXISTS (
               SELECT FROM goal_check_state s WHERE s.version=$2 AND s.deployment_id=d.id
           ))
         ORDER BY e.id {lock}"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(project)
        .bind(version)
        .fetch_all(tx.as_mut())
        .await?;
    let mut ids = Vec::new();
    for row in rows {
        let deployment = DeploymentRecord::from_row(&row)?;
        let config: Value = row.try_get("provider_config")?;
        if row.try_get::<bool, _>("observed")? {
            ids.push(deployment.id);
            continue;
        }
        let Some(event) = row.try_get::<Option<Value>, _>("dispatch_payload")? else {
            continue;
        };
        let recorded = parse_recorded_dispatch(&event);
        if deployment_matches_configured_destination(&config, &deployment, Some(&recorded)) {
            ids.push(deployment.id);
        }
    }
    Ok(ids)
}

async fn deployment_dispatch_bound_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    deployment: &DeploymentRecord,
) -> Result<bool, EnvironmentError> {
    if crate::environments::provider::push::enabled(&environment.provider_config) {
        return push::is_current(tx.as_mut(), environment, deployment).await;
    }
    let recorded = recorded_dispatch_in_tx(tx, deployment.id).await?;
    Ok(deployment_matches_configured_destination(
        &environment.provider_config,
        deployment,
        recorded.as_ref(),
    ))
}

async fn deployment_dispatch_bound_in_pool(
    pool: &PgPool,
    environment: &EnvironmentRecord,
    deployment: &DeploymentRecord,
) -> Result<bool, EnvironmentError> {
    if crate::environments::provider::push::enabled(&environment.provider_config) {
        return push::is_current(pool, environment, deployment).await;
    }
    let recorded = recorded_dispatch_in_pool(pool, deployment.id).await?;
    Ok(deployment_matches_configured_destination(
        &environment.provider_config,
        deployment,
        recorded.as_ref(),
    ))
}

async fn current_deployment_for_environment(
    pool: &PgPool,
    environment: &EnvironmentRecord,
) -> Result<Option<EnvironmentDeploymentView>, EnvironmentError> {
    let Some(current_id) = environment.current_deployment_id else {
        return Ok(None);
    };
    let sql = format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
         WHERE project_id = $1 AND environment_id = $2 AND id = $3"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(environment.project_id)
        .bind(environment.id)
        .bind(current_id)
        .fetch_optional(pool)
        .await?;
    let Some(record) = row.as_ref().map(DeploymentRecord::from_row).transpose()? else {
        return Ok(None);
    };
    // Current deployment evidence is bound to the immutable dispatch identity and to the
    // environment's currently configured provider destination. A confirmed deployment for an
    // edited/rewritten destination is never projected as currently live.
    if !deployment_dispatch_bound_in_pool(pool, environment, &record).await? {
        return Ok(None);
    }
    if environment.kind == CoreKind::Production
        && record
            .snapshot
            .get("environment_kind")
            .and_then(Value::as_str)
            != Some("production")
    {
        return Ok(None);
    }
    Ok(Some(record.to_view()?))
}

async fn current_active_deployment_count(
    tx: &mut Transaction<'_, Postgres>,
    environment_id: Uuid,
    exclude_deployment: Option<Uuid>,
) -> Result<bool, EnvironmentError> {
    let row = sqlx::query(
        "SELECT id FROM environment_deployments \
         WHERE environment_id = $1 AND status IN ('queued', 'building', 'deploying') \
         AND ($2::uuid IS NULL OR id <> $2) LIMIT 1",
    )
    .bind(environment_id)
    .bind(exclude_deployment)
    .fetch_optional(tx.as_mut())
    .await?;
    Ok(row.is_some())
}

#[allow(clippy::too_many_arguments)]
async fn append_environment_event_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    event_type: &str,
    resource_id: Uuid,
    revision: u64,
    actor: QueueActor,
    payload: Value,
    dedupe_key: Option<String>,
    now: OffsetDateTime,
) -> Result<(), EnvironmentError> {
    let mut event = NewEvent::new(event_type, Some(project_id), actor, payload, now).with_resource(
        "environment",
        resource_id.to_string(),
        Some(revision),
    );
    if let Some(key) = dedupe_key {
        event = event.with_dedupe_key(key);
    }
    append_event_in_tx(tx, &event)
        .await
        .map_err(map_queue_error)?;
    Ok(())
}

async fn record_environment_audit_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    action: &str,
    target_type: &str,
    target_id: Uuid,
    actor: QueueActor,
    metadata: Value,
) -> Result<(), EnvironmentError> {
    record_audit_in_tx(
        tx,
        actor,
        action,
        Some(project_id),
        target_type,
        target_id,
        metadata,
    )
    .await
    .map_err(map_queue_error)
}

async fn insert_deployment_timeline_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    deployment: &DeploymentRecord,
    event_type: &str,
    from_status: Option<CoreDeploymentStatus>,
    to_status: Option<CoreDeploymentStatus>,
    actor: QueueActor,
    payload: Value,
    now: OffsetDateTime,
) -> Result<(), EnvironmentError> {
    let actor_id = actor.event_id();
    sqlx::query(
        "INSERT INTO environment_deployment_events \
            (project_id, environment_id, deployment_id, event_type, from_status, to_status, actor_id, payload, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(deployment.project_id)
    .bind(deployment.environment_id)
    .bind(deployment.id)
    .bind(event_type)
    .bind(from_status.map(CoreDeploymentStatus::as_str))
    .bind(to_status.map(CoreDeploymentStatus::as_str))
    .bind(actor_id)
    .bind(Json(payload))
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn emit_deployment_status_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    deployment: &DeploymentRecord,
    environment_kind: CoreKind,
    from_status: CoreDeploymentStatus,
    to_status: CoreDeploymentStatus,
    actor: QueueActor,
    error_code: Option<&str>,
    now: OffsetDateTime,
) -> Result<(), EnvironmentError> {
    let needs_attention = matches!(to_status, CoreDeploymentStatus::Failed);
    let payload = json!({
        "deployment_id": deployment.id,
        "environment_id": deployment.environment_id,
        "environment_kind": environment_kind.as_str(),
        "source_type": deployment.source_type.as_str(),
        "commit_sha": deployment.commit_sha,
        "version_tag": deployment.version_tag,
        "task_id": deployment.task_id,
        "task_ids": deployment_task_ids(deployment),
        "from_status": from_status.as_str(),
        "to_status": to_status.as_str(),
        "external_run_url": deployment.external_run_url,
        "error_code": error_code,
        "needs_attention": needs_attention,
    });
    let timeline_payload = json!({
        "from_status": from_status.as_str(),
        "to_status": to_status.as_str(),
        "error_code": error_code,
        "needs_attention": needs_attention,
    });
    insert_deployment_timeline_in_tx(
        tx,
        deployment,
        "status_changed",
        Some(from_status),
        Some(to_status),
        actor,
        timeline_payload,
        now,
    )
    .await?;
    let dedupe = format!(
        "env-dep:status:{}:{}:{}",
        deployment.id,
        from_status.as_str(),
        to_status.as_str()
    );
    append_environment_event_in_tx(
        tx,
        deployment.project_id,
        DEPLOYMENT_STATUS_CHANGED_EVENT,
        deployment.environment_id,
        deployment.revision,
        actor,
        payload,
        Some(dedupe),
        now,
    )
    .await?;
    record_environment_audit_in_tx(
        tx,
        deployment.project_id,
        "environment.deployment_status_changed",
        "environment_deployment",
        deployment.id,
        actor,
        json!({
            "environment_id": deployment.environment_id,
            "from_status": from_status.as_str(),
            "to_status": to_status.as_str(),
            "error_code": error_code,
            "needs_attention": needs_attention,
        }),
    )
    .await?;
    Ok(())
}

/// Lists environments for a project ordered by sort/name with latest deployment summary.
///
/// # Errors
///
/// Returns persistence/row errors.
pub async fn list_environments(
    state: &crate::AppState,
    project_id: Uuid,
) -> Result<EnvironmentListResponse, EnvironmentError> {
    let sql = format!(
        "SELECT {ENV_COLUMNS} FROM environments WHERE project_id = $1 \
         ORDER BY sort_order ASC, name ASC, id ASC"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_all(state.pool())
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let record = EnvironmentRecord::from_row(&row)?;
        let last = latest_deployment_for_environment(state.pool(), record.id).await?;
        let current = current_deployment_for_environment(state.pool(), &record).await?;
        items.push(push::attach(state.pool(), record.to_view(last, current)?).await?);
    }
    Ok(EnvironmentListResponse { items })
}

/// Returns one environment within a project.
///
/// # Errors
///
/// Returns [`EnvironmentError::NotFound`] for missing/other-project ids.
pub async fn get_environment(
    state: &crate::AppState,
    project_id: Uuid,
    environment_id: Uuid,
) -> Result<EnvironmentView, EnvironmentError> {
    let record = load_environment_row(state.pool(), project_id, environment_id).await?;
    let last = latest_deployment_for_environment(state.pool(), record.id).await?;
    let current = current_deployment_for_environment(state.pool(), &record).await?;
    push::attach(state.pool(), record.to_view(last, current)?).await
}

fn validate_required_approvals_field(value: u32) -> Result<(), EnvironmentError> {
    if (1..=rules::MAX_REQUIRED_APPROVALS).contains(&value) {
        Ok(())
    } else {
        Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/required_approvals",
            "out_of_range",
            format!("Must be between 1 and {}.", rules::MAX_REQUIRED_APPROVALS),
        )]))
    }
}

/// Creates an environment.
///
/// # Errors
///
/// Returns validation/conflict/persistence errors.
#[allow(clippy::too_many_lines)]
pub async fn create_environment(
    state: &crate::AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    request: &CreateEnvironmentRequest,
) -> Result<EnvironmentView, EnvironmentError> {
    if let Err(issues) = request.validate() {
        return Err(EnvironmentError::Validation(issues));
    }
    let now = state.auth().now();
    let kind = request.kind.to_core();
    let policy = request
        .deploy_policy
        .map(DeployPolicy::to_core)
        .unwrap_or(match kind {
            CoreKind::Production => CorePolicy::Approval,
            _ => CorePolicy::Manual,
        });
    if kind == CoreKind::Production && request.protected == Some(false) {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::ProductionRequiresProtected,
        ));
    }
    let protected = request
        .protected
        .unwrap_or(matches!(kind, CoreKind::Production))
        || matches!(kind, CoreKind::Production);
    validate_environment_config(kind, policy, protected).map_err(EnvironmentError::Rule)?;
    let required_approvals = request.required_approvals.unwrap_or(1);
    validate_required_approvals_field(required_approvals)?;
    let status = request
        .status
        .map(EnvironmentStatus::to_core)
        .unwrap_or(CoreStatus::Active);
    let provider_config = Value::Object(request.provider_config.clone());
    push::require_owner(actor, &provider_config)?;
    if let Err(error) = rules::validate_provider_config(&provider_config) {
        return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/provider_config",
            "forbidden_secret",
            error.to_string(),
        )]));
    }
    if let Err(error) = validate_provider_config_shape(&provider_config) {
        return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/provider_config",
            "invalid_value",
            error.to_string(),
        )]));
    }
    if state
        .environment_providers()
        .for_config(&provider_config)
        .is_err()
    {
        return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/provider_config",
            "invalid_value",
            "Unsupported or unavailable deployment provider.",
        )]));
    }
    let id = Uuid::now_v7();
    let mut tx = state.pool().begin().await?;
    push::validate_target(
        &mut tx,
        project_id,
        &provider_config,
        kind,
        policy,
        protected,
        request.url.as_deref(),
        request.target_branch.as_deref(),
        request.target_tag.as_deref(),
    )
    .await?;
    ensure_provider_secret_bindings_in_tx(&mut tx, project_id, &provider_config).await?;
    let insert = format!(
        "INSERT INTO environments \
            (id, project_id, name, slug, kind, sort_order, url, target_branch, target_tag, \
             deploy_policy, provider_config, required_approvals, protected, status, revision, \
             created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, 1, $15, $16, $16) \
         RETURNING {ENV_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(insert))
        .bind(id)
        .bind(project_id)
        .bind(request.name.trim())
        .bind(request.slug.trim())
        .bind(kind.as_str())
        .bind(request.order.unwrap_or(100))
        .bind(
            request
                .url
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty()),
        )
        .bind(
            request
                .target_branch
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty()),
        )
        .bind(
            request
                .target_tag
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty()),
        )
        .bind(policy.as_str())
        .bind(Json(provider_config.clone()))
        .bind(i32::try_from(required_approvals).unwrap_or(1))
        .bind(protected)
        .bind(status.as_str())
        .bind(actor.account_id)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| {
            if is_unique_violation(&error) {
                EnvironmentError::Conflict(
                    "Environment slug already exists in this project.".to_owned(),
                )
            } else {
                EnvironmentError::Database(error)
            }
        })?;
    let record = EnvironmentRecord::from_row(&row)?;
    let actor_queue = QueueActor::User(actor.account_id);
    append_environment_event_in_tx(
        &mut tx,
        project_id,
        ENVIRONMENT_CREATED_EVENT,
        id,
        record.revision,
        actor_queue,
        serde_json::to_value(EnvironmentEventPayload {
            environment_id: EnvironmentId::from_uuid(id),
            slug: record.slug.clone(),
            kind: atrium_contracts::environments::EnvironmentKind::from_core(record.kind),
            status: EnvironmentStatus::from_core(record.status),
            changed_fields: vec!["created".to_owned()],
        })
        .unwrap_or(Value::Null),
        None,
        now,
    )
    .await?;
    record_environment_audit_in_tx(
        &mut tx,
        project_id,
        "environment.created",
        "environment",
        id,
        actor_queue,
        json!({"slug": record.slug, "kind": record.kind.as_str(), "deploy_policy": record.deploy_policy.as_str()}),
    )
    .await?;
    tx.commit().await?;
    let last = latest_deployment_for_environment(state.pool(), id).await?;
    let current = current_deployment_for_environment(state.pool(), &record).await?;
    record.to_view(last, current)
}

/// Updates an environment with optimistic concurrency.
///
/// # Errors
///
/// Returns validation/rule/revision/not-found errors.
#[allow(clippy::too_many_lines)]
pub async fn update_environment(
    state: &crate::AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    environment_id: Uuid,
    request: &UpdateEnvironmentRequest,
    if_match: Option<u64>,
) -> Result<EnvironmentView, EnvironmentError> {
    if let Err(issues) = request.validate() {
        return Err(EnvironmentError::Validation(issues));
    }
    let now = state.auth().now();
    let mut tx = state.pool().begin().await?;
    let current = load_environment_row_in_tx(&mut tx, project_id, environment_id, true).await?;
    push::require_owner(actor, &current.provider_config)?;
    let expected = request.expected_revision.or(if_match);
    if expected.is_some_and(|value| value != current.revision) {
        return Err(EnvironmentError::RevisionConflict {
            current: current.revision,
        });
    }
    let kind = request.kind.map(|k| k.to_core()).unwrap_or(current.kind);
    let policy = request
        .deploy_policy
        .map(DeployPolicy::to_core)
        .unwrap_or(current.deploy_policy);
    if kind == CoreKind::Production && request.protected == Some(false) {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::ProductionRequiresProtected,
        ));
    }
    let protected =
        request.protected.unwrap_or(current.protected) || matches!(kind, CoreKind::Production);
    validate_environment_config(kind, policy, protected).map_err(EnvironmentError::Rule)?;
    // Production lane kind is immutable and cannot be entered by reclassification. A dedicated
    // production environment is required so another lane can never become production (with or
    // without deployment history) and lose its approval gate; conversely a production environment
    // can never be downgraded to a non-production lane to bypass approval/rollback protections.
    rules::validate_environment_reclassification(current.kind, kind)
        .map_err(EnvironmentError::Rule)?;
    let name = request
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(&current.name)
        .to_owned();
    let url = match &request.url {
        Some(value) => value.clone(),
        None => current.url.clone(),
    };
    let target_branch = match &request.target_branch {
        Some(value) => value.clone(),
        None => current.target_branch.clone(),
    };
    let target_tag = match &request.target_tag {
        Some(value) => value.clone(),
        None => current.target_tag.clone(),
    };
    if let Some(branch) = target_branch.as_deref()
        && rules::validate_deploy_ref(rules::DeploymentSourceType::Branch, branch).is_err()
    {
        return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/target_branch",
            "invalid_value",
            "Target branch is invalid or protected.",
        )]));
    }
    if let Some(url_value) = url.as_deref()
        && rules::validate_environment_url(url_value).is_err()
    {
        return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/url",
            "invalid_format",
            "URL must be http(s), without embedded credentials.",
        )]));
    }
    let provider_config = match &request.provider_config {
        Some(config) => Value::Object(config.clone()),
        None => current.provider_config.clone(),
    };
    push::require_owner(actor, &provider_config)?;
    if let Err(error) = rules::validate_provider_config(&provider_config) {
        return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/provider_config",
            "forbidden_secret",
            error.to_string(),
        )]));
    }
    if let Err(error) = validate_provider_config_shape(&provider_config) {
        return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/provider_config",
            "invalid_value",
            error.to_string(),
        )]));
    }
    if state
        .environment_providers()
        .for_config(&provider_config)
        .is_err()
    {
        return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/provider_config",
            "invalid_value",
            "Unsupported or unavailable deployment provider.",
        )]));
    }
    let status = request
        .status
        .map(EnvironmentStatus::to_core)
        .unwrap_or(current.status);
    let watching = crate::environments::provider::push::enabled(&provider_config);
    if crate::environments::provider::push::enabled(&current.provider_config)
        && !watching
        && request.deploy_policy.is_none()
    {
        return Err(EnvironmentError::Conflict(
            "Choose an explicit deployment policy when leaving observation mode.".into(),
        ));
    }
    // Revoked credentials must never keep the owner from disabling the observer.
    let disabling = watching
        && status == CoreStatus::Disabled
        && provider_config == current.provider_config
        && kind == current.kind
        && policy == current.deploy_policy
        && protected == current.protected
        && url == current.url
        && target_branch == current.target_branch
        && target_tag == current.target_tag;
    if !disabling {
        push::validate_target(
            &mut tx,
            project_id,
            &provider_config,
            kind,
            policy,
            protected,
            url.as_deref(),
            target_branch.as_deref(),
            target_tag.as_deref(),
        )
        .await?;
        ensure_provider_secret_bindings_in_tx(&mut tx, project_id, &provider_config).await?;
    }
    if watching
        && (current_active_deployment_count(&mut tx, environment_id, None).await?
            || sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT FROM environment_pending_alpha_deployments WHERE environment_id=$1)")
                .bind(environment_id).fetch_one(tx.as_mut()).await?) {
        return Err(EnvironmentError::Conflict("Finish existing deployment requests before enabling observation.".into()));
    }
    let required_approvals = request
        .required_approvals
        .unwrap_or(current.required_approvals);
    validate_required_approvals_field(required_approvals)?;
    let update = format!(
        "UPDATE environments SET name = $2, kind = $3, sort_order = $4, url = $5, \
            target_branch = $6, target_tag = $7, deploy_policy = $8, provider_config = $9, \
            required_approvals = $10, protected = $11, status = $12, revision = revision + 1, \
            updated_at = $13 \
         WHERE project_id = $1 AND id = $14 AND revision = $15 \
         RETURNING {ENV_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(update))
        .bind(project_id)
        .bind(&name)
        .bind(kind.as_str())
        .bind(request.order.unwrap_or(current.sort_order))
        .bind(url.as_deref())
        .bind(target_branch.as_deref())
        .bind(target_tag.as_deref())
        .bind(policy.as_str())
        .bind(Json(provider_config.clone()))
        .bind(i32::try_from(required_approvals).unwrap_or(1))
        .bind(protected)
        .bind(status.as_str())
        .bind(now)
        .bind(environment_id)
        .bind(i64::try_from(current.revision).unwrap_or(i64::MAX))
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Err(EnvironmentError::RevisionConflict {
            current: current.revision,
        });
    };
    let mut record = EnvironmentRecord::from_row(&row)?;
    let mut changed = Vec::new();
    let mut changes = serde_json::Map::new();
    let record_change = |field: &'static str,
                         before: Value,
                         after: Value,
                         changed: &mut Vec<&'static str>,
                         changes: &mut serde_json::Map<String, Value>| {
        if before != after {
            changed.push(field);
            changes.insert(field.to_owned(), json!({"from": before, "to": after}));
        }
    };
    record_change(
        "name",
        Value::String(current.name.clone()),
        Value::String(record.name.clone()),
        &mut changed,
        &mut changes,
    );
    record_change(
        "kind",
        Value::String(current.kind.as_str().to_owned()),
        Value::String(record.kind.as_str().to_owned()),
        &mut changed,
        &mut changes,
    );
    record_change(
        "order",
        json!(current.sort_order),
        json!(record.sort_order),
        &mut changed,
        &mut changes,
    );
    record_change(
        "url",
        json!(current.url),
        json!(record.url),
        &mut changed,
        &mut changes,
    );
    record_change(
        "target_branch",
        json!(current.target_branch),
        json!(record.target_branch),
        &mut changed,
        &mut changes,
    );
    record_change(
        "target_tag",
        json!(current.target_tag),
        json!(record.target_tag),
        &mut changed,
        &mut changes,
    );
    record_change(
        "deploy_policy",
        Value::String(current.deploy_policy.as_str().to_owned()),
        Value::String(record.deploy_policy.as_str().to_owned()),
        &mut changed,
        &mut changes,
    );
    record_change(
        "provider_config",
        current.provider_config.clone(),
        record.provider_config.clone(),
        &mut changed,
        &mut changes,
    );
    record_change(
        "required_approvals",
        json!(current.required_approvals),
        json!(record.required_approvals),
        &mut changed,
        &mut changes,
    );
    record_change(
        "protected",
        json!(current.protected),
        json!(record.protected),
        &mut changed,
        &mut changes,
    );
    record_change(
        "status",
        Value::String(current.status.as_str().to_owned()),
        Value::String(record.status.as_str().to_owned()),
        &mut changed,
        &mut changes,
    );
    // Bind current deployment evidence to the configured provider destination across edits. A
    // confirmed deployment dispatched to the previous destination must not remain the environment's
    // current live deployment after the destination is changed or the provider is replaced.
    let mut invalidated_current_deployment_id = None;
    if (record.provider_config != current.provider_config
        || (crate::environments::provider::push::enabled(&record.provider_config)
            && record.url != current.url))
        && let Some(current_deployment_id) = record.current_deployment_id
    {
        let deployment_sql = format!(
            "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
             WHERE project_id = $1 AND environment_id = $2 AND id = $3 FOR UPDATE"
        );
        let deployment_row = sqlx::query(sqlx::AssertSqlSafe(deployment_sql))
            .bind(project_id)
            .bind(environment_id)
            .bind(current_deployment_id)
            .fetch_optional(tx.as_mut())
            .await?;
        if let Some(deployment_row) = deployment_row {
            let deployment = DeploymentRecord::from_row(&deployment_row)?;
            if !deployment_dispatch_bound_in_tx(&mut tx, &record, &deployment).await? {
                sqlx::query("UPDATE environments SET current_deployment_id = NULL WHERE id = $1")
                    .bind(environment_id)
                    .execute(tx.as_mut())
                    .await?;
                record.current_deployment_id = None;
                invalidated_current_deployment_id = Some(current_deployment_id);
            }
        }
    }
    push::supersede_changed_destination(&mut tx, &current, now).await?;
    let actor_queue = QueueActor::User(actor.account_id);
    append_environment_event_in_tx(
        &mut tx,
        project_id,
        ENVIRONMENT_UPDATED_EVENT,
        environment_id,
        record.revision,
        actor_queue,
        serde_json::to_value(EnvironmentEventPayload {
            environment_id: EnvironmentId::from_uuid(environment_id),
            slug: record.slug.clone(),
            kind: atrium_contracts::environments::EnvironmentKind::from_core(record.kind),
            status: EnvironmentStatus::from_core(record.status),
            changed_fields: changed.iter().map(|s| (*s).to_owned()).collect(),
        })
        .unwrap_or(Value::Null),
        None,
        now,
    )
    .await?;
    record_environment_audit_in_tx(
        &mut tx,
        project_id,
        "environment.updated",
        "environment",
        environment_id,
        actor_queue,
        json!({
            "changed_fields": changed,
            "changes": Value::Object(changes),
            "invalidated_current_deployment_id": invalidated_current_deployment_id
                .map(|id| id.to_string()),
        }),
    )
    .await?;
    // Re-enabling or reconfiguring an alpha auto environment must not strand reviewed commits
    // that were retained durably while a previous deployment was active (or the environment was
    // disabled). Drain them in FIFO order inside the same transaction.
    if record.kind == CoreKind::Alpha
        && record.deploy_policy == CorePolicy::Auto
        && record.status == CoreStatus::Active
        && !record.protected
        && (current.kind != record.kind
            || current.protected != record.protected
            || current.deploy_policy != record.deploy_policy
            || current.status != record.status
            || current.target_branch != record.target_branch
            || current.provider_config != record.provider_config)
    {
        let _ = drain_pending_alpha_deployments_in_tx(
            &mut tx,
            state.pool(),
            state.environment_providers(),
            project_id,
            environment_id,
            now,
        )
        .await?;
    }
    tx.commit().await?;
    let last = latest_deployment_for_environment(state.pool(), environment_id).await?;
    let current = current_deployment_for_environment(state.pool(), &record).await?;
    push::attach(state.pool(), record.to_view(last, current)?).await
}

/// Deletes an environment when no deployment is currently active.
///
/// # Errors
///
/// Returns conflict when a deployment is active or revision mismatches.
pub async fn delete_environment(
    state: &crate::AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    environment_id: Uuid,
    expected_revision: Option<u64>,
) -> Result<(), EnvironmentError> {
    let now = state.auth().now();
    let mut tx = state.pool().begin().await?;
    let current = load_environment_row_in_tx(&mut tx, project_id, environment_id, true).await?;
    push::require_owner(actor, &current.provider_config)?;
    if expected_revision.is_some_and(|value| value != current.revision) {
        return Err(EnvironmentError::RevisionConflict {
            current: current.revision,
        });
    }
    if current_active_deployment_count(&mut tx, environment_id, None).await? {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::ConcurrentDeploymentActive,
        ));
    }
    let deployment_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE project_id = $1 AND environment_id = $2",
    )
    .bind(project_id)
    .bind(environment_id)
    .fetch_one(tx.as_mut())
    .await?;
    if deployment_count > 0 {
        return Err(EnvironmentError::Conflict(
            "Environment has deployment history and cannot be deleted; disable it instead."
                .to_owned(),
        ));
    }
    sqlx::query("UPDATE environments SET current_deployment_id = NULL WHERE id = $1")
        .bind(environment_id)
        .execute(tx.as_mut())
        .await?;
    sqlx::query("DELETE FROM environments WHERE project_id = $1 AND id = $2")
        .bind(project_id)
        .bind(environment_id)
        .execute(tx.as_mut())
        .await?;
    let actor_queue = QueueActor::User(actor.account_id);
    append_environment_event_in_tx(
        &mut tx,
        project_id,
        ENVIRONMENT_DELETED_EVENT,
        environment_id,
        current.revision + 1,
        actor_queue,
        serde_json::to_value(EnvironmentEventPayload {
            environment_id: EnvironmentId::from_uuid(environment_id),
            slug: current.slug.clone(),
            kind: atrium_contracts::environments::EnvironmentKind::from_core(current.kind),
            status: EnvironmentStatus::from_core(current.status),
            changed_fields: vec!["deleted".to_owned()],
        })
        .unwrap_or(Value::Null),
        None,
        now,
    )
    .await?;
    record_environment_audit_in_tx(
        &mut tx,
        project_id,
        "environment.deleted",
        "environment",
        environment_id,
        actor_queue,
        json!({"slug": current.slug}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

fn provider_request_for(
    environment: &EnvironmentRecord,
    project_slug: &str,
    deployment: &DeploymentRecord,
    secret_bindings: Vec<ProviderSecretBinding>,
) -> ProviderDeploymentRequest {
    let candidate_facts = if deployment.source_type == CoreSourceType::Candidate
        || deployment.snapshot.get("manifest").is_some()
        || deployment.snapshot.get("candidate_identity").is_some()
        || deployment.snapshot.get("artifact_digest").is_some()
        || environment.kind == CoreKind::Production
    {
        let manifest = deployment.snapshot.get("manifest");
        let verification = manifest.and_then(|value| value.get("verification"));
        let verified = verification
            .and_then(|value| value.get("authority"))
            .and_then(Value::as_str)
            == Some("server")
            && verification
                .and_then(|value| value.get("verified"))
                .and_then(Value::as_bool)
                == Some(true);
        let selection_contiguous = verification
            .and_then(|value| value.get("selection_contiguous"))
            .and_then(Value::as_bool)
            == Some(true);
        // Every supplied identity alias (snapshot, manifest, nested verification and immutable
        // candidate_identity) must agree; any conflict or malformed value fails closed by omitting
        // the facts so `validate_provider_request` rejects the request before dispatch/poll.
        let head_commit = snapshot_head_commit_aliases(&deployment.snapshot)
            .ok()
            .flatten();
        let tree_sha = snapshot_tree_sha_aliases(&deployment.snapshot)
            .ok()
            .flatten();
        let artifact_digest = snapshot_artifact_digest_aliases(&deployment.snapshot)
            .ok()
            .flatten();
        let source_commits =
            snapshot_source_commits_aliases(&deployment.snapshot).unwrap_or_default();
        let identity_aliases_consistent = head_commit.is_some()
            && tree_sha.is_some()
            && artifact_digest.is_some()
            && !source_commits.is_empty();
        Some(ProviderCandidateFacts {
            verified: verified && identity_aliases_consistent,
            selection_contiguous,
            head_commit,
            tree_sha,
            artifact_digest,
            source_commits,
        })
    } else {
        None
    };
    ProviderDeploymentRequest {
        deployment_id: deployment.id,
        environment_id: environment.id,
        project_id: environment.project_id,
        project_slug: project_slug.to_owned(),
        environment_slug: environment.slug.clone(),
        environment_kind: environment.kind,
        source_type: deployment.source_type,
        source_ref: deployment.source_ref.clone(),
        commit_sha: deployment.commit_sha.clone(),
        version_tag: deployment.version_tag.clone(),
        provider_config: environment.provider_config.clone(),
        candidate_facts,
        secret_bindings,
    }
}

/// Loads active owner/admin-authorized provider secret bindings for a project.
///
/// A binding only authorizes its exact `(project, provider, secret_ref, destination)` tuple and
/// stops authorizing if the account that granted it is no longer an active global owner/admin.
async fn load_provider_secret_bindings_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<Vec<ProviderSecretBinding>, EnvironmentError> {
    let rows = sqlx::query(
        "SELECT b.project_id, b.provider, b.secret_ref, b.destination, b.authorized_by \
         FROM environment_secret_bindings b \
         JOIN accounts a ON a.id = b.authorized_by \
         WHERE b.project_id = $1 AND a.status = 'active' \
           AND a.global_role IN ('owner', 'admin') \
           AND (b.provider <> 'push_evidence' OR a.global_role='owner') \
         ORDER BY b.provider, b.secret_ref, b.destination",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut bindings = Vec::with_capacity(rows.len());
    for row in rows {
        bindings.push(ProviderSecretBinding {
            project_id: row.try_get("project_id")?,
            provider: row.try_get("provider")?,
            secret_ref: row.try_get("secret_ref")?,
            destination: row.try_get("destination")?,
            authorized_by: row.try_get("authorized_by")?,
        });
    }
    Ok(bindings)
}

/// Ensures every provider secret requirement for a project config has a matching owner-authorized
/// binding; returns a validation error suitable for environment create/update responses.
async fn ensure_provider_secret_bindings_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    provider_config: &Value,
) -> Result<(), EnvironmentError> {
    let requirements = provider_secret_binding_requirements(provider_config).map_err(|error| {
        EnvironmentError::Validation(vec![ValidationIssue::body(
            "/provider_config",
            "invalid_value",
            error.to_string(),
        )])
    })?;
    if requirements.is_empty() {
        return Ok(());
    }
    let bindings = load_provider_secret_bindings_in_tx(tx, project_id).await?;
    for requirement in requirements {
        let covered = bindings.iter().any(|binding| {
            binding.project_id == project_id
                && canonical_provider_name(&binding.provider) == Some(requirement.provider.as_str())
                && binding.secret_ref == requirement.secret_ref
                && binding.destination == requirement.destination
        });
        if !covered {
            return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
                "/provider_config",
                "secret_binding_required",
                "Provider secret reference must be authorized by an owner for this project and destination.",
            )]));
        }
    }
    Ok(())
}

fn secret_binding_view_from_row(
    row: &sqlx::postgres::PgRow,
) -> Result<EnvironmentSecretBindingView, EnvironmentError> {
    Ok(EnvironmentSecretBindingView {
        id: EnvironmentSecretBindingId::from_uuid(row.try_get("id")?),
        project_id: ProjectId::from_uuid(row.try_get("project_id")?),
        provider: row.try_get("provider")?,
        secret_ref: row.try_get("secret_ref")?,
        destination: row.try_get("destination")?,
        authorized_by: AccountId::from_uuid(row.try_get("authorized_by")?),
        created_at: ts(row.try_get("created_at")?)?,
        updated_at: ts(row.try_get("updated_at")?)?,
    })
}

const SECRET_BINDING_COLUMNS: &str =
    "id, project_id, provider, secret_ref, destination, authorized_by, created_at, updated_at";

/// Lists owner-authorized provider secret bindings for a project.
///
/// # Errors
///
/// Returns persistence errors.
pub async fn list_secret_bindings(
    state: &crate::AppState,
    project_id: Uuid,
) -> Result<EnvironmentSecretBindingListResponse, EnvironmentError> {
    let sql = format!(
        "SELECT {SECRET_BINDING_COLUMNS} FROM environment_secret_bindings \
         WHERE project_id = $1 ORDER BY provider ASC, secret_ref ASC, destination ASC, id ASC"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_all(state.pool())
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        items.push(secret_binding_view_from_row(&row)?);
    }
    Ok(EnvironmentSecretBindingListResponse { items })
}

/// Creates an owner-authorized provider secret binding for a project destination.
///
/// Only active global owners/admins may authorize bindings; project managers cannot bind a secret
/// for their project themselves. No secret value is accepted or persisted.
///
/// # Errors
///
/// Returns validation, conflict or persistence errors.
pub async fn create_secret_binding(
    state: &crate::AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    request: &CreateEnvironmentSecretBindingRequest,
) -> Result<EnvironmentSecretBindingView, EnvironmentError> {
    if !crate::authz::AccessPolicy::is_global_admin(actor.global_role) {
        return Err(EnvironmentError::Forbidden);
    }
    if let Err(issues) = request.validate() {
        return Err(EnvironmentError::Validation(issues));
    }
    let provider = canonical_provider_name(&request.provider)
        .filter(|provider| {
            matches!(
                *provider,
                "gitea_actions" | "generic_webhook" | "push_evidence"
            )
        })
        .ok_or_else(|| {
            EnvironmentError::Validation(vec![ValidationIssue::body(
                "/provider",
                "invalid_value",
                "Provider must be gitea_actions, generic_webhook or push_evidence.",
            )])
        })?;
    if provider == "push_evidence" {
        push::owner_session(actor)?;
    }
    let secret_ref = request.secret_ref.trim();
    if !rules::is_allowed_secret_reference(secret_ref) || rules::looks_like_raw_secret(secret_ref) {
        return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/secret_ref",
            "forbidden_secret",
            "Use a non-secret secret reference such as secret://...",
        )]));
    }
    let destination = rules::validate_environment_url(request.destination.trim())
        .map_err(|_| {
            EnvironmentError::Validation(vec![ValidationIssue::body(
                "/destination",
                "invalid_format",
                "Destination must be an http(s) URL without credentials, query or fragment.",
            )])
        })
        .map(|()| request.destination.trim().trim_end_matches('/').to_owned())?;
    if destination.is_empty() {
        return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/destination",
            "invalid_format",
            "Destination must be an http(s) URL without credentials, query or fragment.",
        )]));
    }
    let now = state.auth().now();
    let id = Uuid::now_v7();
    let mut tx = state.pool().begin().await?;
    let insert = format!(
        "INSERT INTO environment_secret_bindings \
            (id, project_id, provider, secret_ref, destination, authorized_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $7) \
         RETURNING {SECRET_BINDING_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(insert))
        .bind(id)
        .bind(project_id)
        .bind(provider)
        .bind(secret_ref)
        .bind(&destination)
        .bind(actor.account_id)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| {
            if is_unique_violation(&error) {
                EnvironmentError::Conflict(
                    "Provider secret binding already exists for this project and destination."
                        .to_owned(),
                )
            } else {
                EnvironmentError::Database(error)
            }
        })?;
    record_environment_audit_in_tx(
        &mut tx,
        project_id,
        "environment.secret_binding_created",
        "environment_secret_binding",
        id,
        QueueActor::User(actor.account_id),
        json!({
            "provider": provider,
            "secret_ref": secret_ref,
            "destination": destination,
            "authorized_by": actor.account_id,
        }),
    )
    .await?;
    tx.commit().await?;
    secret_binding_view_from_row(&row)
}

/// Revokes an owner-authorized provider secret binding.
///
/// # Errors
///
/// Returns forbidden/not-found/persistence errors.
pub async fn delete_secret_binding(
    state: &crate::AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    binding_id: Uuid,
) -> Result<(), EnvironmentError> {
    if !crate::authz::AccessPolicy::is_global_admin(actor.global_role) {
        return Err(EnvironmentError::Forbidden);
    }
    let mut tx = state.pool().begin().await?;
    let row = sqlx::query(
        "SELECT provider, secret_ref, destination FROM environment_secret_bindings \
         WHERE project_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(project_id)
    .bind(binding_id)
    .fetch_optional(tx.as_mut())
    .await?
    .ok_or(EnvironmentError::NotFound)?;
    let provider: String = row.try_get("provider")?;
    if provider == "push_evidence" {
        push::owner_session(actor)?;
    }
    let secret_ref: String = row.try_get("secret_ref")?;
    let destination: String = row.try_get("destination")?;
    sqlx::query("DELETE FROM environment_secret_bindings WHERE project_id = $1 AND id = $2")
        .bind(project_id)
        .bind(binding_id)
        .execute(tx.as_mut())
        .await?;
    record_environment_audit_in_tx(
        &mut tx,
        project_id,
        "environment.secret_binding_deleted",
        "environment_secret_binding",
        binding_id,
        QueueActor::User(actor.account_id),
        json!({
            "provider": provider,
            "secret_ref": secret_ref,
            "destination": destination,
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn project_slug(
    state: &crate::AppState,
    project_id: Uuid,
) -> Result<String, EnvironmentError> {
    let slug: Option<String> = sqlx::query_scalar("SELECT slug FROM projects WHERE id = $1")
        .bind(project_id)
        .fetch_optional(state.pool())
        .await?;
    Ok(slug.ok_or(EnvironmentError::NotFound)?)
}

/// Binds the deployment snapshot to the environment kind that actually requested it. Production
/// eligibility later requires a beta deployment whose snapshot was created on a beta environment,
/// so reclassifying a previously deployed custom environment can never make that older deployment
/// eligible as a stable beta snapshot.
///
/// Rollback snapshots preserve the original deployment's provenance by supplying an explicit
/// `environment_kind` key (possibly `null` for legacy rows without recorded provenance); an
/// existing key is never overwritten, so rolling back can neither launder a custom/alpha snapshot
/// into beta nor upgrade an unknown-provenance deployment.
fn snapshot_with_environment_kind(mut snapshot: Value, kind: CoreKind) -> Value {
    if let Value::Object(map) = &mut snapshot {
        map.entry("environment_kind".to_owned())
            .or_insert_with(|| Value::String(kind.as_str().to_owned()));
    }
    snapshot
}

/// Inserts a deployment row inside a transaction without dispatching to the provider yet.
///
/// The caller has already validated policy/idempotency/revision rules. Returns
/// `(deployment, replayed)`; when the idempotency key already exists the existing deployment is
/// returned without creating a duplicate row or a duplicate provider trigger.
#[allow(clippy::too_many_arguments)]
async fn insert_deployment_request_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    deployment_id: Uuid,
    candidate_id: Option<Uuid>,
    task_id: Option<Uuid>,
    source_type: CoreSourceType,
    source_ref: Option<&str>,
    commit_sha: &str,
    version_tag: Option<&str>,
    requested_by: Option<Uuid>,
    approved_by: Option<Uuid>,
    reason: Option<&str>,
    idempotency_key: &str,
    snapshot: Value,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(DeploymentRecord, bool), EnvironmentError> {
    let existing_sql = format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
         WHERE environment_id = $1 AND idempotency_key = $2"
    );
    if let Some(row) = sqlx::query(sqlx::AssertSqlSafe(existing_sql))
        .bind(environment.id)
        .bind(idempotency_key)
        .fetch_optional(tx.as_mut())
        .await?
    {
        let existing = DeploymentRecord::from_row(&row)?;
        if existing.commit_sha.eq_ignore_ascii_case(commit_sha)
            && existing.source_type == source_type
            && existing.task_id == task_id
            && existing.candidate_id == candidate_id
            && existing.version_tag.as_deref() == version_tag
        {
            return Ok((existing, true));
        }
        return Err(EnvironmentError::IdempotencyConflict);
    }
    let snapshot = snapshot_with_environment_kind(snapshot, environment.kind);
    let insert = format!(
        "INSERT INTO environment_deployments \
            (id, project_id, environment_id, candidate_id, task_id, source_type, source_ref, \
             commit_sha, version_tag, status, requested_by, approved_by, reason, idempotency_key, \
             snapshot, provider_handle, provider_status, rollback_of_deployment_id, revision, \
             created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'queued', $10, $11, $12, $13, $14, '{{}}'::jsonb, \
             NULL, $15, 1, $16, $16) \
         RETURNING {DEPLOYMENT_COLUMNS}"
    );
    let rollback_of = snapshot
        .get("rollback_of_deployment_id")
        .and_then(Value::as_str)
        .and_then(|raw| Uuid::parse_str(raw).ok());
    let row = sqlx::query(sqlx::AssertSqlSafe(insert))
        .bind(deployment_id)
        .bind(environment.project_id)
        .bind(environment.id)
        .bind(candidate_id)
        .bind(task_id)
        .bind(source_type.as_str())
        .bind(source_ref)
        .bind(commit_sha)
        .bind(version_tag)
        .bind(requested_by)
        .bind(approved_by)
        .bind(reason)
        .bind(idempotency_key)
        .bind(Json(snapshot))
        .bind(rollback_of)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await?;
    let deployment = DeploymentRecord::from_row(&row)?;
    insert_deployment_timeline_in_tx(
        tx,
        &deployment,
        "deployment_requested",
        None,
        Some(CoreDeploymentStatus::Queued),
        actor,
        json!({
            "source_type": deployment.source_type.as_str(),
            "source_ref": deployment.source_ref,
            "commit_sha": deployment.commit_sha,
            "version_tag": deployment.version_tag,
            "requested_by": deployment.requested_by,
            "approved_by": deployment.approved_by,
        }),
        now,
    )
    .await?;
    let payload = json!({
        "deployment_id": deployment.id,
        "environment_id": deployment.environment_id,
        "environment_kind": environment.kind.as_str(),
        "source_type": deployment.source_type.as_str(),
        "commit_sha": deployment.commit_sha,
        "version_tag": deployment.version_tag,
        "task_id": deployment.task_id,
        "task_ids": deployment_task_ids(&deployment),
        "from_status": null,
        "to_status": "queued",
        "external_run_url": null,
        "error_code": null,
        "needs_attention": false,
    });
    append_environment_event_in_tx(
        tx,
        environment.project_id,
        DEPLOYMENT_STATUS_CHANGED_EVENT,
        environment.id,
        deployment.revision,
        actor,
        payload,
        Some(format!("env-dep:requested:{}", deployment.id)),
        now,
    )
    .await?;
    record_environment_audit_in_tx(
        tx,
        environment.project_id,
        "environment.deployment_requested",
        "environment_deployment",
        deployment.id,
        actor,
        json!({
            "environment_id": environment.id,
            "source_type": deployment.source_type.as_str(),
            "commit_sha": deployment.commit_sha,
            "version_tag": deployment.version_tag,
            "idempotency_key": deployment.idempotency_key,
        }),
    )
    .await?;
    Ok((deployment, false))
}

fn normalized_provider_name(config: &Value) -> Option<String> {
    let raw = config
        .get("provider")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())?
        .to_ascii_lowercase();
    match raw.as_str() {
        "gitea" | "gitea_actions" => Some("gitea_actions".to_owned()),
        "webhook" | "generic_webhook" => Some("generic_webhook".to_owned()),
        "fake" => Some("fake".to_owned()),
        _ => None,
    }
}

/// Returns a stable error code when a provider handle is not bound to the exact deployment
/// dispatch (wrong provider/deployment/environment/commit/tag, or an un-dispatched `{}` handle).
fn dispatch_handle_binding_error(
    provider_config: &Value,
    deployment_id: Uuid,
    environment_id: Uuid,
    commit_sha: &str,
    version_tag: Option<&str>,
    handle: &Value,
) -> Option<&'static str> {
    let object = handle.as_object()?;
    if object.get("dispatched").and_then(Value::as_bool) != Some(true) {
        return Some("dispatch_handle_mismatch");
    }
    let expected_provider = normalized_provider_name(provider_config);
    if expected_provider.is_none()
        || object.get("provider").and_then(Value::as_str) != expected_provider.as_deref()
    {
        return Some("dispatch_provider_mismatch");
    }
    let deployment_text = deployment_id.to_string();
    if object.get("deployment_id").and_then(Value::as_str) != Some(deployment_text.as_str()) {
        return Some("dispatch_handle_mismatch");
    }
    let environment_text = environment_id.to_string();
    if object.get("environment_id").and_then(Value::as_str) != Some(environment_text.as_str()) {
        return Some("dispatch_handle_mismatch");
    }
    if !object
        .get("commit_sha")
        .and_then(Value::as_str)
        .is_some_and(|sha| sha.trim().eq_ignore_ascii_case(commit_sha))
    {
        return Some("dispatch_handle_commit_mismatch");
    }
    if object.get("version_tag").and_then(Value::as_str) != version_tag {
        return Some("dispatch_handle_tag_mismatch");
    }
    if object
        .get("run_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .is_none_or(str::is_empty)
    {
        return Some("dispatch_handle_mismatch");
    }
    let expected_image = provider_config
        .get("image_repository")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|repository| format!("{repository}:{}", &commit_sha[..commit_sha.len().min(12)]));
    if let Some(expected_image) = expected_image
        && object.get("image_tag").and_then(Value::as_str) != Some(expected_image.as_str())
    {
        return Some("dispatch_handle_image_mismatch");
    }
    None
}

fn deployment_handle_binding_error(
    provider_config: &Value,
    deployment: &DeploymentRecord,
) -> Option<&'static str> {
    dispatch_handle_binding_error(
        provider_config,
        deployment.id,
        deployment.environment_id,
        &deployment.commit_sha,
        deployment.version_tag.as_deref(),
        &deployment.provider_handle,
    )
}

/// Immutable dispatch identity captured from the provider dispatch handle and stored in the
/// append-only `provider_dispatched` timeline event.
#[derive(Debug, Clone, Default)]
struct RecordedDispatch {
    version: Option<u64>,
    provider: Option<String>,
    deployment_id: Option<String>,
    environment_id: Option<String>,
    commit_sha: Option<String>,
    version_tag: Option<String>,
    image_tag: Option<String>,
    run_id: Option<String>,
    handle_snapshot: Option<Value>,
}

fn dispatch_json_text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
}

fn dispatch_json_optional_text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
}

/// Loads the immutable dispatch identity recorded in the append-only `provider_dispatched` event.
///
/// Confirmation and polling are bound to this durable dispatch record rather than trusting a
/// mutable `provider_handle` or the environment's current provider configuration.
fn parse_recorded_dispatch(payload: &Value) -> RecordedDispatch {
    if let Some(identity) = payload.get("dispatch_identity").and_then(Value::as_object) {
        return RecordedDispatch {
            version: identity.get("version").and_then(Value::as_u64),
            provider: dispatch_json_text(identity.get("provider")),
            deployment_id: dispatch_json_text(identity.get("deployment_id")),
            environment_id: dispatch_json_text(identity.get("environment_id")),
            commit_sha: dispatch_json_text(identity.get("commit_sha")),
            version_tag: dispatch_json_optional_text(identity.get("version_tag")),
            image_tag: dispatch_json_optional_text(identity.get("image_tag")),
            run_id: dispatch_json_text(identity.get("run_id")),
            handle_snapshot: identity
                .get("handle")
                .filter(|value| value.is_object())
                .cloned(),
        };
    }
    // Legacy pre-identity events only carried the run id; never trust them for success
    // confirmation, but keep the stable mismatch classification.
    RecordedDispatch {
        run_id: dispatch_json_text(payload.get("dispatch_run_id")),
        ..RecordedDispatch::default()
    }
}

async fn recorded_dispatch_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    deployment_id: Uuid,
) -> Result<Option<RecordedDispatch>, EnvironmentError> {
    let recorded: Option<Json<Value>> = sqlx::query_scalar(
        "SELECT payload FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched' \
         ORDER BY id DESC LIMIT 1",
    )
    .bind(deployment_id)
    .fetch_optional(tx.as_mut())
    .await?;
    Ok(recorded.map(|Json(payload)| parse_recorded_dispatch(&payload)))
}

async fn recorded_dispatch_in_pool(
    pool: &PgPool,
    deployment_id: Uuid,
) -> Result<Option<RecordedDispatch>, EnvironmentError> {
    let recorded: Option<Json<Value>> = sqlx::query_scalar(
        "SELECT payload FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched' \
         ORDER BY id DESC LIMIT 1",
    )
    .bind(deployment_id)
    .fetch_optional(pool)
    .await?;
    Ok(recorded.map(|Json(payload)| parse_recorded_dispatch(&payload)))
}

fn dispatch_identity_error(
    provider_config: &Value,
    deployment: &DeploymentRecord,
    recorded: Option<&RecordedDispatch>,
) -> Option<&'static str> {
    if let Some(code) = deployment_handle_binding_error(provider_config, deployment) {
        return Some(code);
    }
    let Some(recorded) = recorded else {
        return Some("dispatch_run_mismatch");
    };
    if recorded.version != Some(1) {
        return Some("dispatch_identity_missing");
    }
    let Some(recorded_run_id) = recorded.run_id.as_deref() else {
        return Some("dispatch_identity_missing");
    };
    let handle_run_id = dispatch_json_text(deployment.provider_handle.get("run_id"));
    if handle_run_id.as_deref() != Some(recorded_run_id) {
        return Some("dispatch_run_mismatch");
    }
    let deployment_id = deployment.id.to_string();
    let environment_id = deployment.environment_id.to_string();
    if recorded.deployment_id.as_deref() != Some(deployment_id.as_str())
        || recorded.environment_id.as_deref() != Some(environment_id.as_str())
    {
        return Some("dispatch_run_mismatch");
    }
    let handle_provider = deployment
        .provider_handle
        .get("provider")
        .and_then(Value::as_str);
    if recorded.provider.as_deref() != handle_provider
        || recorded
            .commit_sha
            .as_deref()
            .is_none_or(|sha| !sha.eq_ignore_ascii_case(&deployment.commit_sha))
    {
        return Some("dispatch_handle_mismatch");
    }
    if recorded.version_tag.as_deref() != deployment.version_tag.as_deref() {
        return Some("dispatch_handle_tag_mismatch");
    }
    let handle_image = dispatch_json_optional_text(deployment.provider_handle.get("image_tag"));
    if recorded.image_tag != handle_image {
        return Some("dispatch_handle_image_mismatch");
    }
    // Bind the mutable handle (including destination URLs/base URL/repository/workflow/status
    // and cancel destinations) to the exact immutable handle snapshot captured at dispatch time.
    // A legacy identity without the snapshot fails closed rather than trusting a mutable handle.
    let Some(recorded_handle) = recorded.handle_snapshot.as_ref() else {
        return Some("dispatch_identity_missing");
    };
    if recorded_handle != &deployment.provider_handle {
        return Some("dispatch_handle_mismatch");
    }
    None
}

#[allow(clippy::too_many_arguments)]
async fn persist_dispatch_building_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    deployment: &DeploymentRecord,
    environment_kind: CoreKind,
    external_run_url: Option<&str>,
    handle: Value,
    provider_status: &str,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<DeploymentRecord, EnvironmentError> {
    let dispatch_run_id = dispatch_json_text(handle.get("run_id"));
    let dispatch_identity = json!({
        "version": 1,
        "provider": handle.get("provider").cloned().unwrap_or(Value::Null),
        "deployment_id": handle.get("deployment_id").cloned().unwrap_or(Value::Null),
        "environment_id": handle.get("environment_id").cloned().unwrap_or(Value::Null),
        "commit_sha": handle.get("commit_sha").cloned().unwrap_or(Value::Null),
        "version_tag": handle.get("version_tag").cloned().unwrap_or(Value::Null),
        "image_tag": handle.get("image_tag").cloned().unwrap_or(Value::Null),
        "run_id": handle.get("run_id").cloned().unwrap_or(Value::Null),
        "handle": handle.clone(),
    });
    let update = format!(
        "UPDATE environment_deployments SET status = 'building', external_run_url = $2, \
            provider_handle = $3, provider_status = $4, started_at = $5, revision = revision + 1, \
            updated_at = $5 WHERE id = $1 RETURNING {DEPLOYMENT_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(update))
        .bind(deployment.id)
        .bind(external_run_url)
        .bind(Json(handle))
        .bind(provider_status)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await?;
    let next = DeploymentRecord::from_row(&row)?;
    validate_deployment_transition(deployment.status, next.status)
        .map_err(EnvironmentError::Rule)?;
    insert_deployment_timeline_in_tx(
        tx,
        &next,
        "provider_dispatched",
        Some(CoreDeploymentStatus::Queued),
        Some(CoreDeploymentStatus::Building),
        actor,
        json!({
            "external_run_url": next.external_run_url,
            "provider_status": next.provider_status,
            "dispatch_run_id": dispatch_run_id,
            "dispatch_identity": dispatch_identity,
        }),
        now,
    )
    .await?;
    emit_deployment_status_in_tx(
        tx,
        &next,
        environment_kind,
        CoreDeploymentStatus::Queued,
        CoreDeploymentStatus::Building,
        actor,
        None,
        now,
    )
    .await?;
    Ok(next)
}

enum DispatchClaim {
    Acquired,
    Duplicate,
}

/// Durably records an external provider dispatch intent before the provider request is made.
///
/// The claim is inserted through an autonomous pool connection so it survives a rollback or commit
/// failure of the caller's transaction. A replay with the same `(environment, idempotency_key)`
/// observes the durable claim and fails closed instead of triggering the provider twice.
async fn claim_provider_dispatch_in_pool(
    pool: &PgPool,
    environment: &EnvironmentRecord,
    deployment: &DeploymentRecord,
    now: OffsetDateTime,
) -> Result<DispatchClaim, EnvironmentError> {
    let commit = deployment.commit_sha.trim().to_ascii_lowercase();
    let provider = normalized_provider_name(&environment.provider_config);
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO environment_dispatch_claims \
            (environment_id, idempotency_key, deployment_id, source_type, commit_sha, \
             version_tag, provider, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT (environment_id, idempotency_key) DO NOTHING \
         RETURNING deployment_id",
    )
    .bind(environment.id)
    .bind(&deployment.idempotency_key)
    .bind(deployment.id)
    .bind(deployment.source_type.as_str())
    .bind(&commit)
    .bind(deployment.version_tag.as_deref())
    .bind(provider.as_deref())
    .bind(now)
    .fetch_optional(pool)
    .await?;
    if inserted.is_some() {
        return Ok(DispatchClaim::Acquired);
    }
    let existing: Option<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT commit_sha, source_type, version_tag FROM environment_dispatch_claims \
         WHERE environment_id = $1 AND idempotency_key = $2",
    )
    .bind(environment.id)
    .bind(&deployment.idempotency_key)
    .fetch_optional(pool)
    .await?;
    let Some((existing_commit, existing_source, existing_version)) = existing else {
        return Err(EnvironmentError::Conflict(
            "Provider dispatch claim state changed concurrently; retry the deployment request."
                .to_owned(),
        ));
    };
    if !existing_commit.eq_ignore_ascii_case(&commit)
        || existing_source != deployment.source_type.as_str()
        || existing_version.as_deref() != deployment.version_tag.as_deref()
    {
        return Err(EnvironmentError::IdempotencyConflict);
    }
    Ok(DispatchClaim::Duplicate)
}

#[allow(clippy::too_many_arguments)]
async fn mark_dispatch_failed_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    deployment: &DeploymentRecord,
    stored_error: &str,
    provider_status: &str,
    event_error_code: &str,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<DeploymentRecord, EnvironmentError> {
    let from = deployment.status;
    let update = format!(
        "UPDATE environment_deployments SET status = 'failed', error = $2, \
            provider_status = $3, finished_at = $4, revision = revision + 1, updated_at = $4 \
         WHERE id = $1 RETURNING {DEPLOYMENT_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(update))
        .bind(deployment.id)
        .bind(stored_error)
        .bind(provider_status)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await?;
    let next = DeploymentRecord::from_row(&row)?;
    validate_deployment_transition(from, next.status).map_err(EnvironmentError::Rule)?;
    emit_deployment_status_in_tx(
        tx,
        &next,
        environment.kind,
        from,
        CoreDeploymentStatus::Failed,
        actor,
        Some(event_error_code),
        now,
    )
    .await?;
    Ok(next)
}

/// Dispatches an already persisted `queued` deployment to the configured provider and applies
/// provider dispatch success (`building`) or failure (`failed`) inside the transaction.
///
/// A durable dispatch claim is committed autonomously before the provider request so a transaction
/// failure after the external side effect can never trigger the provider twice on replay. If the
/// provider was triggered but persisting its dispatch result fails, the transaction is rolled back
/// to a savepoint and the durable deployment is recorded as failed
/// (`provider_dispatch_persistence_failed`) instead of losing the external side effect.
#[allow(clippy::too_many_arguments)]
async fn dispatch_queued_deployment_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    pool: &PgPool,
    provider_registry: &EnvironmentProviderRegistry,
    environment: &EnvironmentRecord,
    project_slug: &str,
    deployment: &DeploymentRecord,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<DeploymentRecord, EnvironmentError> {
    let mut deployment = deployment.clone();
    let provider = provider_registry
        .for_config(&environment.provider_config)
        .map_err(|error| EnvironmentError::Provider(error.to_string()))?;
    let secret_bindings = load_provider_secret_bindings_in_tx(tx, environment.project_id).await?;
    if !provider_secret_bindings_cover(
        environment.project_id,
        &environment.provider_config,
        &secret_bindings,
    ) {
        return mark_dispatch_failed_in_tx(
            tx,
            environment,
            &deployment,
            "provider_secret_binding_denied",
            "secret_binding_denied",
            "provider_secret_binding_denied",
            actor,
            now,
        )
        .await;
    }
    let provider_request =
        provider_request_for(environment, project_slug, &deployment, secret_bindings);
    match claim_provider_dispatch_in_pool(pool, environment, &deployment, now).await? {
        DispatchClaim::Acquired => {}
        DispatchClaim::Duplicate => {
            return mark_dispatch_failed_in_tx(
                tx,
                environment,
                &deployment,
                "provider_dispatch_outcome_unknown",
                "dispatch_outcome_unknown",
                "provider_dispatch_outcome_unknown",
                actor,
                now,
            )
            .await;
        }
    }
    let dispatch_result = match provider.trigger(&provider_request).await {
        Ok(dispatch) => {
            match dispatch_handle_binding_error(
                &environment.provider_config,
                deployment.id,
                deployment.environment_id,
                &deployment.commit_sha,
                deployment.version_tag.as_deref(),
                &dispatch.handle,
            ) {
                Some(code) => Err(format!("provider dispatch rejected: {code}")),
                None => Ok(dispatch),
            }
        }
        Err(error) => Err(error.to_string()),
    };
    match dispatch_result {
        Ok(dispatch) => {
            let external_run_url = dispatch
                .external_run_url
                .as_deref()
                .and_then(sanitize_provider_url);
            sqlx::query("SAVEPOINT atrium_dispatch_persist")
                .execute(tx.as_mut())
                .await?;
            let persisted = persist_dispatch_building_in_tx(
                tx,
                &deployment,
                environment.kind,
                external_run_url.as_deref(),
                dispatch.handle,
                &dispatch.provider_status,
                actor,
                now,
            )
            .await;
            match persisted {
                Ok(next) => {
                    sqlx::query("RELEASE SAVEPOINT atrium_dispatch_persist")
                        .execute(tx.as_mut())
                        .await?;
                    deployment = next;
                }
                Err(error) => {
                    tracing::warn!(
                        deployment_id = %deployment.id,
                        error = %error,
                        "provider dispatch result persistence failed; recording failed deployment"
                    );
                    sqlx::query("ROLLBACK TO SAVEPOINT atrium_dispatch_persist")
                        .execute(tx.as_mut())
                        .await?;
                    sqlx::query("RELEASE SAVEPOINT atrium_dispatch_persist")
                        .execute(tx.as_mut())
                        .await?;
                    deployment = mark_dispatch_failed_in_tx(
                        tx,
                        environment,
                        &deployment,
                        "provider_dispatch_persistence_failed",
                        "dispatch_persistence_failed",
                        "provider_dispatch_persistence_failed",
                        actor,
                        now,
                    )
                    .await?;
                }
            }
        }
        Err(error_message) => {
            let message = safe_error_text(&error_message);
            deployment = mark_dispatch_failed_in_tx(
                tx,
                environment,
                &deployment,
                &message,
                "dispatch_failed",
                "provider_dispatch_failed",
                actor,
                now,
            )
            .await?;
        }
    }
    Ok(deployment)
}

/// Inserts a deployment row and dispatches to the configured provider inside a transaction.
///
/// The caller has already validated policy/idempotency/revision rules. Returns `(deployment, replayed)`;
/// when the idempotency key already exists the existing deployment is returned without dispatching
/// a duplicate provider trigger.
#[allow(clippy::too_many_arguments)]
async fn insert_and_dispatch_deployment_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    pool: &PgPool,
    provider_registry: &EnvironmentProviderRegistry,
    environment: &EnvironmentRecord,
    project_slug: &str,
    deployment_id: Uuid,
    candidate_id: Option<Uuid>,
    task_id: Option<Uuid>,
    source_type: CoreSourceType,
    source_ref: Option<&str>,
    commit_sha: &str,
    version_tag: Option<&str>,
    requested_by: Option<Uuid>,
    approved_by: Option<Uuid>,
    reason: Option<&str>,
    idempotency_key: &str,
    snapshot: Value,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(DeploymentRecord, bool), EnvironmentError> {
    let (deployment, replayed) = insert_deployment_request_in_tx(
        tx,
        environment,
        deployment_id,
        candidate_id,
        task_id,
        source_type,
        source_ref,
        commit_sha,
        version_tag,
        requested_by,
        approved_by,
        reason,
        idempotency_key,
        snapshot,
        actor,
        now,
    )
    .await?;
    if replayed {
        return Ok((deployment, true));
    }
    let deployment = dispatch_queued_deployment_in_tx(
        tx,
        pool,
        provider_registry,
        environment,
        project_slug,
        &deployment,
        actor,
        now,
    )
    .await?;
    Ok((deployment, false))
}

fn normalize_reason(reason: Option<&str>) -> Option<String> {
    reason
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.chars().take(1000).collect())
}

fn header_idempotency_key(headers: &HeaderMap) -> Option<String> {
    headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 200)
        .map(str::to_owned)
}

/// Triggers a non-production deployment (alpha/beta/custom).
///
/// Production environments are rejected here; they require explicit approval through
/// [`deploy_production`].
///
/// # Errors
///
/// Returns validation, policy, concurrency, idempotency or provider errors.
#[allow(clippy::too_many_lines)]
pub async fn trigger_deployment(
    state: &crate::AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    environment_id: Uuid,
    request: &TriggerDeploymentRequest,
    headers: &HeaderMap,
) -> Result<(EnvironmentDeploymentView, bool), EnvironmentError> {
    if let Err(issues) = request.validate() {
        return Err(EnvironmentError::Validation(issues));
    }
    let now = state.auth().now();
    let mut tx = state.pool().begin().await?;
    let environment = load_environment_row_in_tx(&mut tx, project_id, environment_id, true).await?;
    push::require_dispatch(&environment)?;
    if expected_revision_mismatch(request.expected_revision, environment.revision) {
        return Err(EnvironmentError::RevisionConflict {
            current: environment.revision,
        });
    }
    if environment.kind == CoreKind::Production {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::ProductionApprovalRequired,
        ));
    }
    if environment.status != CoreStatus::Active {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::EnvironmentDisabled,
        ));
    }
    let source_type = request.source_type.to_core();
    let commit_sha = request.commit_sha.trim().to_ascii_lowercase();
    let mut candidate_id = None;
    let task_id = request.task_id.map(TaskId::as_uuid);
    let mut source_ref = request
        .source_ref
        .as_deref()
        .map(str::trim)
        .map(str::to_owned);
    let mut snapshot_extra = BTreeMap::new();
    if environment.kind == CoreKind::Beta {
        let Some(candidate_uuid) = request.candidate_id.map(EnvironmentCandidateId::as_uuid) else {
            return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
                "/candidate_id",
                "required",
                "Beta deployments require a frozen candidate manifest.",
            )]));
        };
        let candidate = load_candidate_in_tx(&mut tx, project_id, candidate_uuid).await?;
        if !candidate.status.is_immutable() {
            return Err(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateImmutable,
            ));
        }
        if let Some(scoped) = candidate.environment_id
            && scoped != environment.id
        {
            return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
                "/candidate_id",
                "invalid_value",
                "Candidate manifest belongs to a different beta environment.",
            )]));
        }
        if source_type != CoreSourceType::Candidate {
            return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
                "/source_type",
                "invalid_value",
                "Beta deployments must use a candidate manifest source.",
            )]));
        }
        let identity = verify_frozen_candidate_in_tx(&mut tx, project_id, &candidate).await?;
        if identity.head_commit != commit_sha {
            return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
                "/commit_sha",
                "invalid_value",
                "Beta deployment commit must match the frozen composed candidate commit sha.",
            )]));
        }
        candidate_id = Some(candidate_uuid);
        source_ref = Some(format!("candidate:{candidate_uuid}"));
        snapshot_extra.insert(
            "candidate_digest".to_owned(),
            Value::String(candidate.digest.clone()),
        );
        snapshot_extra.insert(
            "candidate_identity".to_owned(),
            json!({
                "composed_commit_sha": &identity.head_commit,
                "tree_sha": &identity.tree_sha,
                "artifact_digest": &identity.artifact_digest,
                "request_digest": &identity.request_digest,
                "source_commits": &identity.source_commits,
                "base_commit": &identity.base_commit,
                "verified_ancestors": &identity.verified_ancestors,
            }),
        );
        snapshot_extra.insert(
            "artifact_digest".to_owned(),
            Value::String(identity.artifact_digest),
        );
        snapshot_extra.insert(
            "composition_tree_sha".to_owned(),
            Value::String(identity.tree_sha),
        );
        snapshot_extra.insert("manifest".to_owned(), candidate.manifest.clone());
    }
    if let Some(task_uuid) = task_id {
        let task_row = sqlx::query(
            "SELECT status FROM tasks WHERE id = $1 AND project_id = $2 AND deleted_at IS NULL",
        )
        .bind(task_uuid)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(task_row) = task_row else {
            return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
                "/task_id",
                "not_found",
                "Task does not exist in this project.",
            )]));
        };
        let status: String = task_row.try_get("status")?;
        if status != "done" {
            return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
                "/task_id",
                "invalid_value",
                "Only done tasks with a merged commit can be deployed.",
            )]));
        }
        let persisted_merge =
            persisted_task_merge_commit_in_tx(&mut tx, project_id, task_uuid).await?;
        if persisted_merge.as_deref() != Some(commit_sha.as_str()) {
            return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
                "/commit_sha",
                "invalid_value",
                "Task attribution requires the deployment commit to match the task's persisted merge commit.",
            )]));
        }
        snapshot_extra.insert("task_status".to_owned(), Value::String(status));
        snapshot_extra.insert("task_id".to_owned(), Value::String(task_uuid.to_string()));
        snapshot_extra.insert(
            "task_merge_commit".to_owned(),
            Value::String(commit_sha.clone()),
        );
    }
    if let Some(reference) = source_ref.as_deref() {
        if matches!(source_type, CoreSourceType::Branch | CoreSourceType::Tag)
            && rules::validate_deploy_ref(source_type, reference).is_err()
        {
            return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
                "/source_ref",
                "invalid_value",
                "Source ref is invalid or targets a protected branch.",
            )]));
        }
    }
    let version_tag = request
        .version_tag
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let idempotency_key = header_idempotency_key(headers).unwrap_or_else(|| {
        deployment_idempotency_key(
            &environment.id.to_string(),
            source_type,
            &commit_sha,
            version_tag.as_deref(),
        )
    });
    // Idempotent replay must not be blocked by the deployment created by the first request.
    let existing_sql = format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
         WHERE environment_id = $1 AND idempotency_key = $2"
    );
    if let Some(existing_row) = sqlx::query(sqlx::AssertSqlSafe(existing_sql))
        .bind(environment.id)
        .bind(&idempotency_key)
        .fetch_optional(tx.as_mut())
        .await?
    {
        let existing = DeploymentRecord::from_row(&existing_row)?;
        if existing.commit_sha.eq_ignore_ascii_case(&commit_sha)
            && existing.source_type == source_type
            && existing.task_id == task_id
            && existing.candidate_id == candidate_id
            && existing.version_tag.as_deref() == version_tag.as_deref()
        {
            tx.commit().await?;
            return Ok((existing.to_view()?, true));
        }
        return Err(EnvironmentError::IdempotencyConflict);
    }
    if current_active_deployment_count(&mut tx, environment.id, None).await? {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::ConcurrentDeploymentActive,
        ));
    }
    let reason = normalize_reason(request.reason.as_deref());
    let mut snapshot = serde_json::Map::new();
    snapshot.insert(
        "environment_id".to_owned(),
        Value::String(environment.id.to_string()),
    );
    snapshot.insert("commit_sha".to_owned(), Value::String(commit_sha.clone()));
    snapshot.insert(
        "source_type".to_owned(),
        Value::String(source_type.as_str().to_owned()),
    );
    snapshot.insert(
        "source_ref".to_owned(),
        source_ref.clone().map_or(Value::Null, Value::String),
    );
    snapshot.insert(
        "version_tag".to_owned(),
        version_tag.clone().map_or(Value::Null, Value::String),
    );
    snapshot.insert(
        "environment_revision".to_owned(),
        json!(environment.revision),
    );
    for (key, value) in snapshot_extra {
        snapshot.insert(key, value);
    }
    let project_slug = project_slug(state, project_id).await?;
    let deployment_id = Uuid::now_v7();
    let (deployment, replayed) = insert_and_dispatch_deployment_in_tx(
        &mut tx,
        state.pool(),
        state.environment_providers(),
        &environment,
        &project_slug,
        deployment_id,
        candidate_id,
        task_id,
        source_type,
        source_ref.as_deref(),
        &commit_sha,
        version_tag.as_deref(),
        Some(actor.account_id),
        None,
        reason.as_deref(),
        &idempotency_key,
        Value::Object(snapshot),
        QueueActor::User(actor.account_id),
        now,
    )
    .await?;
    tx.commit().await?;
    Ok((deployment.to_view()?, replayed))
}

fn expected_revision_mismatch(expected: Option<u64>, current: u64) -> bool {
    expected.is_some_and(|value| value != current)
}

/// Promotes a frozen candidate manifest to its beta environment.
///
/// # Errors
///
/// Returns not-found when candidate/environment is missing or not a beta environment.
#[allow(clippy::too_many_lines)]
pub async fn promote_candidate(
    state: &crate::AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    environment_id: Uuid,
    candidate_id: Uuid,
    request: &PromoteCandidateRequest,
    headers: &HeaderMap,
) -> Result<(EnvironmentDeploymentView, bool), EnvironmentError> {
    if let Err(issues) = request.validate() {
        return Err(EnvironmentError::Validation(issues));
    }
    let now = state.auth().now();
    let mut tx = state.pool().begin().await?;
    let environment = load_environment_row_in_tx(&mut tx, project_id, environment_id, true).await?;
    if environment.kind != CoreKind::Beta {
        return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
            "/environment_id",
            "invalid_value",
            "Candidates can only be promoted to beta environments.",
        )]));
    }
    let candidate = load_candidate_in_tx(&mut tx, project_id, candidate_id).await?;
    if let Some(scoped) = candidate.environment_id
        && scoped != environment_id
    {
        return Err(EnvironmentError::NotFound);
    }
    let version_tag = request
        .version_tag
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let explicit_idempotency_key = header_idempotency_key(headers);
    let base_idempotency_key = explicit_idempotency_key.clone().unwrap_or_else(|| {
        // Hash the implicit promotion identity to a fixed-length key so every accepted tag
        // (up to the 256-char ref bound) fits the persisted key bounds, including the
        // `:fresh:<uuid>` retry suffix.
        candidate_promotion_idempotency_key(
            &environment.id.to_string(),
            &candidate_id.to_string(),
            version_tag.as_deref(),
        )
    });
    let mut idempotency_key = base_idempotency_key.clone();
    // Idempotent promotion replay must be resolved before the frozen destination revision,
    // environment/candidate lifecycle and active-deployment guards: a retry while the deployment
    // is active (or after success bumped the environment revision and marked the candidate
    // promoted) returns the durable deployment without dispatching the provider again. Explicit
    // keys replay only the exact candidate/tag deployment that owns the key; conflicting reuse is
    // rejected. Implicit keys also cover fresh retry attempts (`<base>:fresh:<uuid>`), so a
    // failed/cancelled promotion never traps the same candidate behind the terminal attempt.
    if let Some(existing) = beta_promotion_replay_in_tx(
        &mut tx,
        environment.id,
        &base_idempotency_key,
        explicit_idempotency_key.is_some(),
    )
    .await?
    {
        if !beta_promotion_replay_matches(&existing, candidate_id, version_tag.as_deref()) {
            return Err(EnvironmentError::IdempotencyConflict);
        }
        let retryable_terminal = explicit_idempotency_key.is_none()
            && matches!(
                existing.status,
                CoreDeploymentStatus::Failed
                    | CoreDeploymentStatus::Cancelled
                    | CoreDeploymentStatus::RolledBack
            );
        if retryable_terminal {
            idempotency_key = format!("{base_idempotency_key}:fresh:{}", Uuid::now_v7());
        } else {
            tx.commit().await?;
            return Ok((existing.to_view()?, true));
        }
    }
    if expected_revision_mismatch(request.expected_revision, environment.revision) {
        return Err(EnvironmentError::RevisionConflict {
            current: environment.revision,
        });
    }
    if environment.status != CoreStatus::Active {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::EnvironmentDisabled,
        ));
    }
    if candidate.status == atrium_core::environments::CandidateStatus::Superseded {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateImmutable,
        ));
    }
    if !candidate.status.is_immutable() {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateImmutable,
        ));
    }
    if current_active_deployment_count(&mut tx, environment.id, None).await? {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::ConcurrentDeploymentActive,
        ));
    }
    let identity = verify_frozen_candidate_in_tx(&mut tx, project_id, &candidate).await?;
    let head_commit = identity.head_commit.clone();
    let snapshot = json!({
        "environment_id": environment.id.to_string(),
        "candidate_id": candidate_id.to_string(),
        "candidate_digest": candidate.digest,
        "commit_sha": &head_commit,
        "source_type": "candidate",
        "version_tag": version_tag,
        "environment_revision": environment.revision,
        "manifest": candidate.manifest,
        "candidate_identity": {
            "composed_commit_sha": &head_commit,
            "tree_sha": &identity.tree_sha,
            "artifact_digest": &identity.artifact_digest,
            "request_digest": &identity.request_digest,
            "source_commits": &identity.source_commits,
            "base_commit": &identity.base_commit,
            "verified_ancestors": &identity.verified_ancestors,
        },
        "artifact_digest": &identity.artifact_digest,
        "composition_tree_sha": &identity.tree_sha,
    });
    let project_slug = project_slug(state, project_id).await?;
    let (deployment, replayed) = insert_and_dispatch_deployment_in_tx(
        &mut tx,
        state.pool(),
        state.environment_providers(),
        &environment,
        &project_slug,
        Uuid::now_v7(),
        Some(candidate_id),
        None,
        CoreSourceType::Candidate,
        Some(&format!("candidate:{candidate_id}")),
        &head_commit,
        version_tag.as_deref(),
        Some(actor.account_id),
        None,
        normalize_reason(request.reason.as_deref()).as_deref(),
        &idempotency_key,
        snapshot,
        QueueActor::User(actor.account_id),
        now,
    )
    .await?;
    if !replayed {
        sqlx::query(
            "UPDATE environment_candidates SET status = 'promoted', promoted_deployment_id = $2, \
                revision = revision + 1, updated_at = $3 WHERE id = $1",
        )
        .bind(candidate_id)
        .bind(deployment.id)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    }
    tx.commit().await?;
    Ok((deployment.to_view()?, replayed))
}

async fn load_candidate_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    candidate_id: Uuid,
) -> Result<CandidateRecord, EnvironmentError> {
    let sql = format!(
        "SELECT {CANDIDATE_COLUMNS} FROM environment_candidates WHERE project_id = $1 AND id = $2"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(candidate_id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(EnvironmentError::NotFound)?;
    CandidateRecord::from_row(&row)
}

#[derive(Debug, Clone)]
struct MergedTaskHistoryEntry {
    task_id: Uuid,
    run_id: Uuid,
    run_status: String,
    merge_commit: String,
    verify_exit_code: Option<i32>,
    merged_at: OffsetDateTime,
    base_commit: Option<String>,
    head_commit: Option<String>,
}

fn normalized_commit_value(raw: Option<String>) -> Option<String> {
    raw.map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}

fn candidate_history_entries(
    history: &BTreeMap<Uuid, MergedTaskHistoryEntry>,
    ordered_ids: &[Uuid],
) -> Vec<CandidateHistoryEntry> {
    ordered_ids
        .iter()
        .filter_map(|task_id| history.get(task_id))
        .map(|entry| CandidateHistoryEntry {
            task_id: entry.task_id.to_string(),
            merge_commit: entry.merge_commit.clone(),
            base_commit: entry.base_commit.clone(),
            head_commit: entry.head_commit.clone(),
        })
        .collect()
}

async fn load_merged_task_history_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<(BTreeMap<Uuid, MergedTaskHistoryEntry>, Vec<Uuid>), EnvironmentError> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (r.task_id) r.task_id, r.id AS run_id, r.status AS run_status, \
            r.merge_commit, r.base_commit, r.head_commit, r.verify_exit_code, \
            COALESCE(r.finished_at, r.updated_at, r.created_at) AS merged_at \
         FROM runs r JOIN tasks t ON t.id = r.task_id \
         WHERE t.project_id = $1 AND t.deleted_at IS NULL AND t.status = 'done' \
           AND r.merge_commit IS NOT NULL \
         ORDER BY r.task_id, r.created_at DESC, r.id DESC",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut entries = BTreeMap::new();
    for row in rows {
        let task_id: Uuid = row.try_get("task_id")?;
        let merge_commit: String = row.try_get("merge_commit")?;
        let merge_commit = merge_commit.trim().to_ascii_lowercase();
        if !rules::is_full_commit_sha(&merge_commit) {
            continue;
        }
        entries.insert(
            task_id,
            MergedTaskHistoryEntry {
                task_id,
                run_id: row.try_get("run_id")?,
                run_status: row.try_get("run_status")?,
                merge_commit,
                verify_exit_code: row.try_get("verify_exit_code")?,
                merged_at: row.try_get("merged_at")?,
                base_commit: normalized_commit_value(row.try_get("base_commit")?),
                head_commit: normalized_commit_value(row.try_get("head_commit")?),
            },
        );
    }
    let mut ordered: Vec<&MergedTaskHistoryEntry> = entries.values().collect();
    ordered.sort_by(|left, right| {
        left.merged_at
            .cmp(&right.merged_at)
            .then_with(|| left.run_id.cmp(&right.run_id))
    });
    let ordered_ids = ordered.iter().map(|entry| entry.task_id).collect();
    Ok((entries, ordered_ids))
}

async fn latest_review_decision_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
    run_id: Uuid,
) -> Result<Option<(Uuid, String)>, EnvironmentError> {
    let row = sqlx::query(
        "SELECT id, verdict FROM review_decisions \
         WHERE task_id = $1 AND run_id = $2 \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(task_id)
    .bind(run_id)
    .fetch_optional(tx.as_mut())
    .await?;
    match row {
        Some(row) => Ok(Some((row.try_get("id")?, row.try_get("verdict")?))),
        None => Ok(None),
    }
}

/// Latest persisted merge commit for a done task, read from the task's run evidence. Manual task
/// attribution must match this persisted commit instead of trusting a client-provided task id.
async fn persisted_task_merge_commit_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
) -> Result<Option<String>, EnvironmentError> {
    let row = sqlx::query(
        "SELECT r.merge_commit FROM runs r JOIN tasks t ON t.id = r.task_id \
         WHERE t.project_id = $1 AND t.id = $2 AND t.deleted_at IS NULL AND t.status = 'done' \
           AND r.merge_commit IS NOT NULL \
         ORDER BY r.created_at DESC, r.id DESC LIMIT 1",
    )
    .bind(project_id)
    .bind(task_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let raw: String = row.try_get("merge_commit")?;
    let commit = raw.trim().to_ascii_lowercase();
    Ok(rules::is_full_commit_sha(&commit).then_some(commit))
}

/// True for a done task or one awaiting acceptance on this exact build, whose persisted merge run
/// succeeded with passing verification, whose latest review decision for that run is `approve`,
/// and whose recorded merge commit equals `commit`.
///
/// Alpha automatic deployments (immediate and deferred) fail closed unless this evidence exists.
pub(crate) async fn verified_reviewed_merge_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Option<Uuid>,
    run_id: Option<Uuid>,
    commit: &str,
) -> Result<bool, EnvironmentError> {
    let (Some(task_id), Some(run_id)) = (task_id, run_id) else {
        return Ok(false);
    };
    let row = sqlx::query(
        "SELECT r.status AS run_status, r.merge_commit, r.verify_exit_code, \
                t.status AS task_status, EXISTS(SELECT FROM goal_acceptance_plans a WHERE a.task_id=t.id \
                    AND a.accepted_at IS NULL AND a.build_commit=r.merge_commit AND a.requested_at IS NOT NULL) AS awaiting \
         FROM runs r JOIN tasks t ON t.id = r.task_id \
         WHERE r.id = $1 AND r.task_id = $2 AND t.project_id = $3 AND t.deleted_at IS NULL",
    )
    .bind(run_id)
    .bind(task_id)
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Ok(false);
    };
    let run_status: String = row.try_get("run_status")?;
    let task_status: String = row.try_get("task_status")?;
    let merge_commit: Option<String> = row.try_get("merge_commit")?;
    let verify_exit_code: Option<i32> = row.try_get("verify_exit_code")?;
    if run_status != "succeeded"
        || !(task_status == "done"
            || (task_status == "blocked" && row.try_get::<bool, _>("awaiting")?))
        || verify_exit_code != Some(0)
        || !merge_commit
            .as_deref()
            .is_some_and(|value| value.trim().eq_ignore_ascii_case(commit))
    {
        return Ok(false);
    }
    let review = latest_review_decision_in_tx(tx, task_id, run_id).await?;
    Ok(review.is_some_and(|(_, verdict)| verdict == "approve"))
}

async fn verify_task_candidate_evidence_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    history: &BTreeMap<Uuid, MergedTaskHistoryEntry>,
    task_id: Uuid,
) -> Result<(bool, bool, Value), EnvironmentError> {
    let Some(entry) = history.get(&task_id) else {
        return Ok((false, false, Value::Null));
    };
    let verified = entry.run_status == "succeeded" && entry.verify_exit_code == Some(0);
    let review = latest_review_decision_in_tx(tx, task_id, entry.run_id).await?;
    let review_approved = review
        .as_ref()
        .is_some_and(|(_, verdict)| verdict == "approve");
    let evidence = json!({
        "task_id": task_id.to_string(),
        "merge_commit": entry.merge_commit,
        "run_id": entry.run_id,
        "verify_exit_code": entry.verify_exit_code,
        "review_decision_id": review.as_ref().map(|(id, _)| *id),
    });
    Ok((verified, review_approved, evidence))
}

fn commit_set_from_json(value: Option<&Value>) -> Result<Vec<String>, EnvironmentError> {
    let items = value
        .and_then(Value::as_array)
        .ok_or(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateAncestryUnverified,
        ))?;
    let mut commits = BTreeSet::new();
    for item in items {
        let commit = item
            .as_str()
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| rules::is_full_commit_sha(value))
            .ok_or(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateAncestryUnverified,
            ))?;
        if !commits.insert(commit) {
            return Err(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateAncestryUnverified,
            ));
        }
    }
    Ok(commits.into_iter().collect())
}

/// Ensures the nested `verification` evidence and the outer manifest identity agree on the exact
/// composed commit/tree/artifact/request identity. Any outer-vs-nested disagreement fails closed.
fn verify_manifest_verification_consistency(manifest: &Value) -> Result<(), EnvironmentError> {
    let verification = manifest.get("verification").ok_or(EnvironmentError::Rule(
        rules::EnvironmentRuleError::CandidateCompositionInvalid,
    ))?;
    let matches = |verification_key: &str, manifest_key: &str| {
        let expected = manifest
            .get(manifest_key)
            .and_then(Value::as_str)
            .map(str::trim);
        let reported = verification
            .get(verification_key)
            .and_then(Value::as_str)
            .map(str::trim);
        match (expected, reported) {
            (Some(expected), Some(reported)) if !expected.is_empty() => {
                expected.eq_ignore_ascii_case(reported)
            }
            _ => false,
        }
    };
    if !matches("composed_commit_sha", "head_commit")
        || !matches("tree_sha", "tree_sha")
        || !matches("artifact_digest", "artifact_digest")
        || !matches("request_digest", "request_digest")
    {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ));
    }
    Ok(())
}

fn verification_source_commits(manifest: &Value) -> Result<BTreeSet<String>, EnvironmentError> {
    let items = manifest
        .get("verification")
        .and_then(|value| value.get("source_commits"))
        .and_then(Value::as_array)
        .ok_or(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionMismatch,
        ))?;
    let mut commits = BTreeSet::new();
    for item in items {
        let commit = item
            .as_str()
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| rules::is_full_commit_sha(value))
            .ok_or(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateCompositionMismatch,
            ))?;
        if !commits.insert(commit) {
            return Err(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateCompositionMismatch,
            ));
        }
    }
    if commits.is_empty() {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionMismatch,
        ));
    }
    Ok(commits)
}

fn verified_ancestors_from_manifest(
    manifest: &Value,
) -> Result<(String, Vec<String>), EnvironmentError> {
    let base_commit = manifest
        .get("base_commit")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| rules::is_full_commit_sha(value))
        .ok_or(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateBaselineUnverified,
        ))?;
    let top_level = commit_set_from_json(manifest.get("verified_ancestors"))?;
    let verification = manifest.get("verification");
    let verification_base = verification
        .and_then(|value| value.get("base_commit"))
        .and_then(Value::as_str)
        .map(|value| value.trim().to_ascii_lowercase());
    let verification_ancestors =
        commit_set_from_json(verification.and_then(|value| value.get("verified_ancestors")))?;
    if verification_base.as_deref() != Some(base_commit.as_str())
        || verification_ancestors != top_level
        || top_level.binary_search(&base_commit).is_err()
    {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateAncestryUnverified,
        ));
    }
    Ok((base_commit, top_level))
}

fn candidate_identity_from_snapshot(
    deployment: &DeploymentRecord,
) -> Result<VerifiedCandidateIdentity, EnvironmentError> {
    let manifest = deployment
        .snapshot
        .get("manifest")
        .ok_or(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ))?;
    verify_manifest_verification_consistency(manifest)?;
    // Every supplied identity alias in the snapshot must agree before projection/approval.
    let identity_invalid =
        || EnvironmentError::Rule(rules::EnvironmentRuleError::CandidateCompositionInvalid);
    snapshot_artifact_digest_aliases(&deployment.snapshot).map_err(|_| identity_invalid())?;
    snapshot_tree_sha_aliases(&deployment.snapshot).map_err(|_| identity_invalid())?;
    snapshot_head_commit_aliases(&deployment.snapshot).map_err(|_| identity_invalid())?;
    snapshot_source_commits_aliases(&deployment.snapshot).map_err(|_| identity_invalid())?;
    let identity = deployment
        .snapshot
        .get("candidate_identity")
        .ok_or(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ))?;
    let read = |value: &Value, key: &str| -> Result<String, EnvironmentError> {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .ok_or(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateCompositionInvalid,
            ))
    };
    let manifest_digest = read(manifest, "digest")?;
    if !rules::is_full_sha256_hex(&manifest_digest) {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ));
    }
    for top_key in [
        "artifact_digest",
        "composition_tree_sha",
        "candidate_digest",
    ] {
        match deployment.snapshot.get(top_key) {
            None | Some(Value::Null) => {}
            Some(Value::String(value)) => {
                let expected = match top_key {
                    "artifact_digest" => Some(read(manifest, "artifact_digest")?),
                    "composition_tree_sha" => {
                        Some(read(manifest, "tree_sha")?.to_ascii_lowercase())
                    }
                    _ => Some(manifest_digest.clone()),
                };
                if !expected
                    .as_deref()
                    .is_some_and(|expected| value.trim().eq_ignore_ascii_case(expected))
                {
                    return Err(EnvironmentError::Rule(
                        rules::EnvironmentRuleError::CandidateCompositionInvalid,
                    ));
                }
            }
            Some(_) => {
                return Err(EnvironmentError::Rule(
                    rules::EnvironmentRuleError::CandidateCompositionInvalid,
                ));
            }
        }
    }
    let head_commit = read(manifest, "head_commit")?.to_ascii_lowercase();
    let tree_sha = read(manifest, "tree_sha")?.to_ascii_lowercase();
    let artifact_digest = read(manifest, "artifact_digest")?;
    let request_digest = read(manifest, "request_digest")?;
    if !rules::is_full_commit_sha(&head_commit)
        || !rules::is_full_commit_sha(&tree_sha)
        || !rules::is_immutable_artifact_digest(&artifact_digest)
        || !rules::is_full_sha256_hex(&request_digest)
        || !deployment.commit_sha.eq_ignore_ascii_case(&head_commit)
    {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ));
    }
    let snapshot_matches = |key: &str, expected: &str| {
        identity
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|value| value.eq_ignore_ascii_case(expected))
    };
    let (base_commit, verified_ancestors) = verified_ancestors_from_manifest(manifest)?;
    if !snapshot_matches("composed_commit_sha", &head_commit)
        || !snapshot_matches("tree_sha", &tree_sha)
        || !snapshot_matches("artifact_digest", &artifact_digest)
        || !snapshot_matches("request_digest", &request_digest)
        || !snapshot_matches("base_commit", &base_commit)
    {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ));
    }
    let snapshot_ancestors = commit_set_from_json(identity.get("verified_ancestors"))?;
    if snapshot_ancestors != verified_ancestors {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateAncestryUnverified,
        ));
    }
    let manifest_sources = verification_source_commits(manifest)?;
    let snapshot_sources = commit_set_from_json(identity.get("source_commits"))?;
    let snapshot_sources_set: BTreeSet<String> = snapshot_sources.iter().cloned().collect();
    if snapshot_sources_set != manifest_sources {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionMismatch,
        ));
    }
    let source_commits = snapshot_sources;
    if source_commits
        .iter()
        .any(|commit| verified_ancestors.binary_search(commit).is_err())
    {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateAncestryUnverified,
        ));
    }
    Ok(VerifiedCandidateIdentity {
        head_commit,
        tree_sha,
        artifact_digest,
        request_digest,
        source_commits,
        base_commit,
        verified_ancestors,
    })
}

async fn verify_beta_deployment_candidate_identity_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    beta: &DeploymentRecord,
) -> Result<VerifiedCandidateIdentity, EnvironmentError> {
    let identity = candidate_identity_from_snapshot(beta)?;
    let candidate_id = beta.candidate_id.ok_or(EnvironmentError::Rule(
        rules::EnvironmentRuleError::CandidateCompositionInvalid,
    ))?;
    let candidate = load_candidate_in_tx(tx, project_id, candidate_id).await?;
    let snapshot_digest = beta
        .snapshot
        .get("manifest")
        .and_then(|manifest| manifest.get("digest"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let candidate_manifest_digest = candidate
        .manifest
        .get("digest")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let (candidate_base, candidate_ancestors) =
        verified_ancestors_from_manifest(&candidate.manifest)?;
    verify_manifest_verification_consistency(&candidate.manifest)?;
    let candidate_sources = verification_source_commits(&candidate.manifest)?;
    let identity_sources: BTreeSet<String> = identity.source_commits.iter().cloned().collect();
    if candidate.digest != snapshot_digest
        || candidate.digest != candidate_manifest_digest
        || candidate.composed_commit_sha.as_deref() != Some(identity.head_commit.as_str())
        || candidate.composition_tree_sha.as_deref() != Some(identity.tree_sha.as_str())
        || candidate.artifact_digest.as_deref() != Some(identity.artifact_digest.as_str())
        || candidate.request_digest.as_deref() != Some(identity.request_digest.as_str())
        || candidate_base != identity.base_commit
        || candidate_ancestors != identity.verified_ancestors
        || identity_sources != candidate_sources
    {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ));
    }
    Ok(identity)
}

/// Re-validates a frozen candidate against server-authoritative verification/review evidence and
/// contiguous merge history before any beta deployment is dispatched. Returns the verified head
/// commit. Candidates without server verification metadata are rejected.
async fn verify_frozen_candidate_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    candidate: &CandidateRecord,
) -> Result<VerifiedCandidateIdentity, EnvironmentError> {
    let verification = candidate.manifest.get("verification");
    let authority_server = verification
        .and_then(|value| value.get("authority"))
        .and_then(Value::as_str)
        == Some("server");
    let verified_flag = verification
        .and_then(|value| value.get("verified"))
        .and_then(Value::as_bool)
        == Some(true);
    let contiguous_flag = verification
        .and_then(|value| value.get("selection_contiguous"))
        .and_then(Value::as_bool)
        == Some(true);
    let composition_verified = verification
        .and_then(|value| value.get("composition_verified"))
        .and_then(Value::as_bool)
        == Some(true);
    if !contiguous_flag {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateSelectionGap,
        ));
    }
    if !authority_server || !verified_flag {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateTaskUnverified,
        ));
    }
    if !composition_verified {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ));
    }
    let manifest_str = |key: &str| -> Result<String, EnvironmentError> {
        candidate
            .manifest
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .filter(|value| !value.is_empty())
            .ok_or(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateCompositionInvalid,
            ))
    };
    let manifest_digest = manifest_str("digest")?;
    if !rules::is_full_sha256_hex(&manifest_digest)
        || !candidate.digest.eq_ignore_ascii_case(&manifest_digest)
    {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ));
    }
    let head_commit = manifest_str("head_commit")?;
    let tree_sha = manifest_str("tree_sha")?;
    let artifact_digest = candidate
        .manifest
        .get("artifact_digest")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| rules::is_immutable_artifact_digest(value))
        .map(str::to_owned)
        .ok_or(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ))?;
    let request_digest = candidate
        .manifest
        .get("request_digest")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| rules::is_full_sha256_hex(value))
        .map(str::to_owned)
        .ok_or(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ))?;
    if !rules::is_full_commit_sha(&head_commit)
        || !rules::is_full_commit_sha(&tree_sha)
        || candidate
            .composition_provider
            .as_deref()
            .is_none_or(|provider| provider.trim().is_empty())
    {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ));
    }
    // The persisted candidate columns must mirror the immutable manifest identity; tampering
    // either side fails closed before any beta/production dispatch.
    if candidate.composed_commit_sha.as_deref() != Some(head_commit.as_str())
        || candidate.composition_tree_sha.as_deref() != Some(tree_sha.as_str())
        || candidate.artifact_digest.as_deref() != Some(artifact_digest.as_str())
        || candidate.request_digest.as_deref() != Some(request_digest.as_str())
    {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ));
    }
    let verification_matches = |key: &str, expected: &str| {
        verification
            .and_then(|value| value.get(key))
            .and_then(Value::as_str)
            .is_some_and(|value| value.eq_ignore_ascii_case(expected))
    };
    if !verification_matches("composed_commit_sha", &head_commit)
        || !verification_matches("tree_sha", &tree_sha)
        || !verification_matches("artifact_digest", &artifact_digest)
        || !verification_matches("request_digest", &request_digest)
    {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionInvalid,
        ));
    }
    let (base_commit, verified_ancestors) = verified_ancestors_from_manifest(&candidate.manifest)?;
    let tasks = candidate
        .manifest
        .get("tasks")
        .and_then(Value::as_array)
        .ok_or(EnvironmentError::CorruptRow("candidate_tasks"))?;
    if tasks.is_empty() {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateEmpty,
        ));
    }
    let (history, ordered_ids) = load_merged_task_history_in_tx(tx, project_id).await?;
    let history_entries = candidate_history_entries(&history, &ordered_ids);
    let mut selected_ids = Vec::with_capacity(tasks.len());
    let mut expected_commits = BTreeMap::new();
    for item in tasks {
        let task_id = item
            .get("task_id")
            .and_then(Value::as_str)
            .and_then(|raw| Uuid::parse_str(raw).ok())
            .ok_or(EnvironmentError::CorruptRow("candidate_task_id"))?;
        let merge_commit = item
            .get("merge_commit")
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase)
            .filter(|value| rules::is_full_commit_sha(value))
            .ok_or(EnvironmentError::CorruptRow("candidate_merge_commit"))?;
        let base_commit = item
            .get("base_commit")
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase)
            .filter(|value| rules::is_full_commit_sha(value))
            .ok_or(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateCompositionMissingEvidence,
            ))?;
        let head_commit_entry = item
            .get("head_commit")
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase)
            .filter(|value| rules::is_full_commit_sha(value))
            .ok_or(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateCompositionMissingEvidence,
            ))?;
        selected_ids.push(task_id.to_string());
        if expected_commits
            .insert(task_id, (merge_commit, base_commit, head_commit_entry))
            .is_some()
        {
            return Err(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateDuplicateTask,
            ));
        }
    }
    let expected_baseline = resolve_candidate_composition_baseline(&selected_ids, &history_entries)
        .map_err(EnvironmentError::Rule)?;
    if expected_baseline != base_commit {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateBaselineUnverified,
        ));
    }
    let mut selected_heads = BTreeMap::new();
    for (task_id, (expected_merge, expected_base, expected_head)) in &expected_commits {
        let Some(entry) = history.get(task_id) else {
            return Err(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateTaskUnverified,
            ));
        };
        if entry.merge_commit != *expected_merge
            || entry.base_commit.as_deref() != Some(expected_base.as_str())
            || entry.head_commit.as_deref() != Some(expected_head.as_str())
        {
            return Err(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateTaskUnverified,
            ));
        }
        if selected_heads
            .insert(expected_head.clone(), task_id.to_string())
            .is_some()
        {
            return Err(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateCompositionMissingEvidence,
            ));
        }
        if entry.run_status != "succeeded" || entry.verify_exit_code != Some(0) {
            return Err(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateTaskUnverified,
            ));
        }
        let review = latest_review_decision_in_tx(tx, *task_id, entry.run_id).await?;
        if review
            .as_ref()
            .is_none_or(|(_, verdict)| verdict != "approve")
        {
            return Err(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateReviewNotApproved,
            ));
        }
    }
    let reported_sources = verification_source_commits(&candidate.manifest)?;
    let expected_sources: BTreeSet<String> = selected_heads.keys().cloned().collect();
    if reported_sources != expected_sources {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateCompositionMismatch,
        ));
    }
    if verified_ancestors.binary_search(&base_commit).is_err()
        || expected_sources
            .iter()
            .any(|head| verified_ancestors.binary_search(head).is_err())
    {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateAncestryUnverified,
        ));
    }
    Ok(VerifiedCandidateIdentity {
        head_commit,
        tree_sha,
        artifact_digest,
        request_digest,
        source_commits: selected_heads.into_keys().collect(),
        base_commit,
        verified_ancestors,
    })
}

/// Lists beta candidates for a project.
///
/// # Errors
///
/// Returns persistence errors.
pub async fn list_candidates(
    state: &crate::AppState,
    project_id: Uuid,
) -> Result<EnvironmentCandidateListResponse, EnvironmentError> {
    let sql = format!(
        "SELECT {CANDIDATE_COLUMNS} FROM environment_candidates WHERE project_id = $1 \
         ORDER BY created_at DESC, id DESC"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_all(state.pool())
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        items.push(CandidateRecord::from_row(&row)?.to_view()?);
    }
    Ok(EnvironmentCandidateListResponse { items })
}

struct CandidatePreparation {
    environment: EnvironmentRecord,
    composition: CandidateCompositionRequest,
    request_digest: String,
    task_inputs: Vec<CandidateTaskInput>,
    evidence_by_task: BTreeMap<String, Value>,
    composition_by_task: BTreeMap<String, CandidateCompositionTask>,
}

async fn load_candidate_by_request_digest_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    environment_id: Uuid,
    request_digest: &str,
) -> Result<Option<CandidateRecord>, EnvironmentError> {
    let sql = format!(
        "SELECT {CANDIDATE_COLUMNS} FROM environment_candidates \
         WHERE project_id = $1 AND environment_id = $2 AND request_digest = $3"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(environment_id)
        .bind(request_digest)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref().map(CandidateRecord::from_row).transpose()
}

#[allow(clippy::too_many_lines)]
async fn prepare_candidate_composition_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    request: &CreateCandidateRequest,
) -> Result<CandidatePreparation, EnvironmentError> {
    let environment = if let Some(env_id) = request.environment_id.map(EnvironmentId::as_uuid) {
        let env = load_environment_row_in_tx(tx, project_id, env_id, false).await?;
        if env.kind != CoreKind::Beta {
            return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
                "/environment_id",
                "invalid_value",
                "Candidate environment must be a beta environment.",
            )]));
        }
        env
    } else {
        let env_id: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM environments WHERE project_id = $1 AND kind = 'beta' \
             ORDER BY sort_order ASC, id ASC LIMIT 1",
        )
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(env_id) = env_id else {
            return Err(EnvironmentError::Validation(vec![ValidationIssue::body(
                "/environment_id",
                "required",
                "Candidate composition requires a beta environment with a provider.",
            )]));
        };
        load_environment_row_in_tx(tx, project_id, env_id, false).await?
    };
    if environment.status != CoreStatus::Active {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::EnvironmentDisabled,
        ));
    }
    let (history, ordered_history) = load_merged_task_history_in_tx(tx, project_id).await?;
    let mut candidate_tasks = Vec::with_capacity(request.task_ids.len());
    let mut evidence_by_task = BTreeMap::new();
    let mut issues = Vec::new();
    for (index, task_id) in request.task_ids.iter().enumerate() {
        let task_uuid = task_id.as_uuid();
        let row = sqlx::query(
            "SELECT status FROM tasks \
             WHERE id = $1 AND project_id = $2 AND deleted_at IS NULL",
        )
        .bind(task_uuid)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(row) = row else {
            issues.push(ValidationIssue::body(
                format!("/task_ids/{index}"),
                "not_found",
                "Task does not exist in this project.",
            ));
            continue;
        };
        let status: String = row.try_get("status")?;
        let merge_commit = history
            .get(&task_uuid)
            .map(|entry| entry.merge_commit.clone());
        if status != "done" {
            issues.push(ValidationIssue::body(
                format!("/task_ids/{index}"),
                "invalid_value",
                "Only done tasks can be included in a beta candidate.",
            ));
        }
        if merge_commit.is_none() {
            issues.push(ValidationIssue::body(
                format!("/task_ids/{index}"),
                "missing_merge_commit",
                "Task must have an exact merged commit sha before promotion.",
            ));
        }
        let (verified, review_approved, evidence) =
            verify_task_candidate_evidence_in_tx(tx, &history, task_uuid).await?;
        let candidate_task = CandidateTaskInput {
            task_id: task_uuid.to_string(),
            status_is_done: status == "done",
            merge_commit,
            verified,
            review_approved,
            has_conflict: false,
        };
        candidate_tasks.push(candidate_task);
        evidence_by_task.insert(task_uuid.to_string(), evidence);
    }
    if !issues.is_empty() {
        return Err(EnvironmentError::Validation(issues));
    }
    if candidate_tasks.iter().any(|task| !task.verified) {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateTaskUnverified,
        ));
    }
    if candidate_tasks.iter().any(|task| !task.review_approved) {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateReviewNotApproved,
        ));
    }
    let selected_ids: Vec<String> = request.task_ids.iter().map(ToString::to_string).collect();
    let history_entries = candidate_history_entries(&history, &ordered_history);
    // The composition baseline is proven from persisted merge evidence: the project baseline
    // shared by task branches or a selected predecessor's commit. Arbitrary/unlinked bases fail
    // closed before any provider dispatch.
    let base_commit = resolve_candidate_composition_baseline(&selected_ids, &history_entries)
        .map_err(EnvironmentError::Rule)?;
    // Build the composition plan in persisted merge-history order. Each selected task contributes
    // its exact branch base/head change; the composed candidate is based on the proven project
    // baseline so unselected predecessors are never inherited through a merge commit.
    let selected_set: BTreeSet<String> = selected_ids.iter().cloned().collect();
    let mut composition_tasks = Vec::with_capacity(selected_ids.len());
    let mut composition_by_task = BTreeMap::new();
    for task_id_str in &ordered_history {
        let Some(entry) = history.get(task_id_str) else {
            continue;
        };
        if !selected_set.contains(&entry.task_id.to_string()) {
            continue;
        }
        let base = entry
            .base_commit
            .as_deref()
            .filter(|value| rules::is_full_commit_sha(value))
            .ok_or(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateCompositionMissingEvidence,
            ))?
            .to_owned();
        let head = entry
            .head_commit
            .as_deref()
            .filter(|value| rules::is_full_commit_sha(value))
            .ok_or(EnvironmentError::Rule(
                rules::EnvironmentRuleError::CandidateCompositionMissingEvidence,
            ))?
            .to_owned();
        let task = CandidateCompositionTask {
            task_id: entry.task_id.to_string(),
            base_commit: base,
            head_commit: head,
            merge_commit: entry.merge_commit.clone(),
        };
        composition_by_task.insert(task.task_id.clone(), task.clone());
        composition_tasks.push(task);
    }
    if composition_tasks.len() != selected_set.len() {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::CandidateSelectionGap,
        ));
    }
    let composition = CandidateCompositionRequest {
        project_id: project_id.to_string(),
        environment_id: environment.id.to_string(),
        name: request.name.trim().to_owned(),
        base_commit,
        tasks: composition_tasks,
    };
    let request_digest = candidate_composition_request_digest(&composition);
    Ok(CandidatePreparation {
        environment,
        composition,
        request_digest,
        task_inputs: candidate_tasks,
        evidence_by_task,
        composition_by_task,
    })
}

/// Composes and tests the actual selected beta candidate tree through the configured
/// provider/CI before freezing an immutable candidate manifest.
///
/// The server validates selected tasks/dependencies/evidence, asks the provider adapter to build
/// and test the exact selected source commits on the composition base, rejects conflicts/failed
/// tests/missing or mismatched identity, and persists the immutable composed commit/tree/artifact
/// identity used by beta promotion, production approval and task deployment projections.
///
/// # Errors
///
/// Returns validation when selected tasks are not done/have no merge commit, rule conflicts when
/// composition reports conflicts/tests fail/identity mismatches, provider failures, or
/// persistence errors.
#[allow(clippy::too_many_lines)]
pub async fn create_candidate(
    state: &crate::AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    request: &CreateCandidateRequest,
) -> Result<(EnvironmentCandidateView, bool), EnvironmentError> {
    if let Err(issues) = request.validate() {
        return Err(EnvironmentError::Validation(issues));
    }
    let now = state.auth().now();
    let mut tx = state.pool().begin().await?;
    let preparation = prepare_candidate_composition_in_tx(&mut tx, project_id, request).await?;
    if let Some(existing) = load_candidate_by_request_digest_in_tx(
        &mut tx,
        project_id,
        preparation.environment.id,
        &preparation.request_digest,
    )
    .await?
    {
        tx.commit().await?;
        return Ok((existing.to_view()?, true));
    }
    let secret_bindings = load_provider_secret_bindings_in_tx(&mut tx, project_id).await?;
    let environment = preparation.environment.clone();
    tx.commit().await?;

    if !provider_secret_bindings_cover(project_id, &environment.provider_config, &secret_bindings) {
        return Err(EnvironmentError::Conflict(
            "secret_binding_denied".to_owned(),
        ));
    }
    let provider = state
        .environment_providers()
        .for_config(&environment.provider_config)
        .map_err(|error| EnvironmentError::Provider(error.to_string()))?;
    let provider_name = provider.name().to_owned();
    let project_slug = project_slug(state, project_id).await?;
    let provider_request = ProviderCandidateCompositionRequest::new(
        project_id,
        project_slug,
        environment.id,
        environment.slug.clone(),
        preparation.composition.clone(),
        environment.provider_config.clone(),
        secret_bindings,
    );
    let report = provider
        .compose_candidate(&provider_request)
        .await
        .map_err(|error| match error {
            crate::environments::provider::ProviderError::InvalidConfig(
                "secret_binding_denied" | "secret_unavailable",
            ) => EnvironmentError::Conflict("secret_binding_denied".to_owned()),
            other => EnvironmentError::Provider(other.to_string()),
        })?;
    let validated = validate_candidate_composition_report(&preparation.composition, &report)
        .map_err(EnvironmentError::Rule)?;

    // Re-open a transaction and re-verify persisted evidence/identity before freezing so a
    // concurrent review rejection or evidence change cannot freeze stale composition output.
    let mut tx = state.pool().begin().await?;
    let fresh = prepare_candidate_composition_in_tx(&mut tx, project_id, request).await?;
    if fresh.environment.id != environment.id
        || fresh.request_digest != preparation.request_digest
        || fresh.composition.base_commit != validated.base_commit
    {
        return Err(EnvironmentError::Conflict(
            "Candidate composition request changed concurrently; retry.".to_owned(),
        ));
    }
    if let Some(existing) = load_candidate_by_request_digest_in_tx(
        &mut tx,
        project_id,
        fresh.environment.id,
        &fresh.request_digest,
    )
    .await?
    {
        tx.commit().await?;
        return Ok((existing.to_view()?, true));
    }
    // Provider/CI summaries are untrusted free-form text: redact credentials/secrets and bound
    // length before they enter the immutable manifest, API response, events or snapshots.
    let safe_test_summary = safe_error_text(&validated.test_summary);
    let input = BetaCandidateInput {
        name: request.name.clone(),
        tasks: fresh.task_inputs.clone(),
        tests_passed: true,
        test_summary: safe_test_summary,
        conflicts: Vec::new(),
    };
    let manifest = validate_beta_candidate(&input).map_err(EnvironmentError::Rule)?;
    let candidate_id = Uuid::now_v7();
    let verification_tasks: Vec<Value> = manifest
        .tasks
        .iter()
        .filter_map(|entry| fresh.evidence_by_task.get(&entry.task_id).cloned())
        .collect();
    let manifest_tasks: Vec<Value> = manifest
        .tasks
        .iter()
        .map(|entry| {
            let composition_task = fresh.composition_by_task.get(&entry.task_id);
            json!({
                "task_id": entry.task_id,
                "merge_commit": entry.merge_commit,
                "base_commit": composition_task.map(|task| task.base_commit.clone()),
                "head_commit": composition_task.map(|task| task.head_commit.clone()),
            })
        })
        .collect();
    let manifest_json = json!({
        "name": manifest.name,
        "head_commit": validated.composed_commit_sha,
        "tree_sha": validated.tree_sha,
        "artifact_digest": validated.artifact_digest,
        "request_digest": fresh.request_digest,
        "base_commit": validated.base_commit,
        "verified_ancestors": validated.verified_ancestors,
        "tasks": manifest_tasks,
        "test_summary": manifest.test_summary,
        "digest": manifest.digest,
        "verification": {
            "authority": "server",
            "verified": true,
            "selection_contiguous": true,
            "composition_verified": true,
            "provider": provider_name,
            "composed_commit_sha": validated.composed_commit_sha,
            "tree_sha": validated.tree_sha,
            "artifact_digest": validated.artifact_digest,
            "request_digest": fresh.request_digest,
            "base_commit": validated.base_commit,
            "verified_ancestors": validated.verified_ancestors,
            "source_commits": validated.source_commits,
            "tasks": verification_tasks,
        },
    });
    let insert = format!(
        "INSERT INTO environment_candidates \
            (id, project_id, environment_id, name, status, digest, manifest, created_by, revision, \
             created_at, updated_at, frozen_at, request_digest, composed_commit_sha, \
             composition_tree_sha, artifact_digest, composition_provider) \
         VALUES ($1, $2, $3, $4, 'frozen', $5, $6, $7, 1, $8, $8, $8, $9, $10, $11, $12, $13) \
         RETURNING {CANDIDATE_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(insert))
        .bind(candidate_id)
        .bind(project_id)
        .bind(fresh.environment.id)
        .bind(manifest.name.trim())
        .bind(&manifest.digest)
        .bind(Json(manifest_json))
        .bind(actor.account_id)
        .bind(now)
        .bind(&fresh.request_digest)
        .bind(&validated.composed_commit_sha)
        .bind(&validated.tree_sha)
        .bind(&validated.artifact_digest)
        .bind(&provider_name)
        .fetch_one(tx.as_mut())
        .await?;
    let candidate = CandidateRecord::from_row(&row)?;
    for entry in &manifest.tasks {
        let task_uuid = Uuid::parse_str(&entry.task_id)
            .map_err(|_| EnvironmentError::CorruptRow("candidate_task_id"))?;
        sqlx::query(
            "INSERT INTO environment_candidate_tasks (candidate_id, task_id, merge_commit) \
             VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        )
        .bind(candidate_id)
        .bind(task_uuid)
        .bind(&entry.merge_commit)
        .execute(tx.as_mut())
        .await?;
    }
    let actor_queue = QueueActor::User(actor.account_id);
    append_environment_event_in_tx(
        &mut tx,
        project_id,
        CANDIDATE_CREATED_EVENT,
        candidate_id,
        candidate.revision,
        actor_queue,
        serde_json::to_value(EnvironmentCandidateEventPayload {
            candidate_id: EnvironmentCandidateId::from_uuid(candidate_id),
            environment_id: Some(EnvironmentId::from_uuid(fresh.environment.id)),
            status: CandidateStatus::Frozen,
            digest: candidate.digest.clone(),
            task_ids: manifest
                .tasks
                .iter()
                .take(MAX_EVENT_TASK_IDS)
                .filter_map(|entry| Uuid::parse_str(&entry.task_id).ok())
                .map(TaskId::from_uuid)
                .collect(),
        })
        .unwrap_or(Value::Null),
        Some(format!("env-candidate:{candidate_id}")),
        now,
    )
    .await?;
    record_environment_audit_in_tx(
        &mut tx,
        project_id,
        "environment.candidate_created",
        "environment_candidate",
        candidate_id,
        actor_queue,
        json!({
            "digest": candidate.digest,
            "environment_id": fresh.environment.id,
            "task_count": manifest.tasks.len(),
            "request_digest": fresh.request_digest,
            "composed_commit_sha": validated.composed_commit_sha,
            "tree_sha": validated.tree_sha,
            "artifact_digest": validated.artifact_digest,
            "provider": provider_name,
        }),
    )
    .await?;
    tx.commit().await?;
    let view = candidate.to_view()?;
    Ok((view, false))
}

/// Lists deployments for an environment newest first.
///
/// # Errors
///
/// Returns persistence errors.
pub async fn list_deployments(
    state: &crate::AppState,
    project_id: Uuid,
    environment_id: Uuid,
) -> Result<EnvironmentDeploymentListResponse, EnvironmentError> {
    let _ = load_environment_row(state.pool(), project_id, environment_id).await?;
    let sql = format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
         WHERE project_id = $1 AND environment_id = $2 ORDER BY created_at DESC, id DESC"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(environment_id)
        .fetch_all(state.pool())
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        items.push(DeploymentRecord::from_row(&row)?.to_view()?);
    }
    Ok(EnvironmentDeploymentListResponse { items })
}

/// Lists deployment timeline events for an environment (oldest first).
///
/// # Errors
///
/// Returns persistence errors.
pub async fn list_deployment_events(
    state: &crate::AppState,
    project_id: Uuid,
    environment_id: Uuid,
) -> Result<EnvironmentDeploymentEventListResponse, EnvironmentError> {
    let _ = load_environment_row(state.pool(), project_id, environment_id).await?;
    // Return the most recent bounded window of events, still in ascending (oldest-first) order.
    // Selecting ascending `LIMIT 500` would pin the window to the oldest entries and hide recent
    // activity once an environment has more than 500 timeline events.
    let rows = sqlx::query(
        "SELECT id, deployment_id, environment_id, event_type, from_status, to_status, actor_id, \
            payload, created_at FROM ( \
                SELECT id, deployment_id, environment_id, event_type, from_status, to_status, \
                    actor_id, payload, created_at \
                FROM environment_deployment_events \
                WHERE project_id = $1 AND environment_id = $2 \
                ORDER BY id DESC LIMIT 500 \
            ) recent ORDER BY id ASC",
    )
    .bind(project_id)
    .bind(environment_id)
    .fetch_all(state.pool())
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let from_raw: Option<String> = row.try_get("from_status")?;
        let to_raw: Option<String> = row.try_get("to_status")?;
        let payload: Json<Value> = row.try_get("payload")?;
        items.push(EnvironmentDeploymentEventView {
            id: u64::try_from(row.try_get::<i64, _>("id")?)
                .map_err(|_| EnvironmentError::CorruptRow("event_id"))?,
            deployment_id: EnvironmentDeploymentId::from_uuid(row.try_get("deployment_id")?),
            environment_id: EnvironmentId::from_uuid(row.try_get("environment_id")?),
            event_type: row.try_get("event_type")?,
            from_status: from_raw
                .as_deref()
                .map(|raw| {
                    DeploymentStatus::parse(raw).ok_or(EnvironmentError::CorruptRow("from_status"))
                })
                .transpose()?,
            to_status: to_raw
                .as_deref()
                .map(|raw| {
                    DeploymentStatus::parse(raw).ok_or(EnvironmentError::CorruptRow("to_status"))
                })
                .transpose()?,
            actor_id: row.try_get("actor_id")?,
            payload: json_object(payload.0),
            created_at: ts(row.try_get("created_at")?)?,
        });
    }
    Ok(EnvironmentDeploymentEventListResponse { items })
}

/// Computes the durable human-approval threshold that applies to an approval-scoped deployment,
/// or `None` for ordinary/rollback deployments.
///
/// The threshold is never weakened by a tampered snapshot: it takes the maximum of the frozen
/// snapshot threshold, the append-only `approval_recorded` timeline evidence, and (while the
/// deployment has no `provider_dispatched` event, i.e. was never actually dispatched) the live
/// environment threshold. Durable approval rows also make a deployment approval-scoped even if
/// the snapshot keys were stripped.
async fn deployment_approval_requirement_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    deployment: &DeploymentRecord,
) -> Result<Option<u64>, EnvironmentError> {
    let is_rollback = deployment.rollback_of_deployment_id.is_some()
        || deployment
            .snapshot
            .get("rollback_of_deployment_id")
            .is_some();
    if is_rollback {
        return Ok(None);
    }
    let has_approval_rows: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM environment_production_approvals WHERE deployment_id = $1)",
    )
    .bind(deployment.id)
    .fetch_one(tx.as_mut())
    .await?;
    // Production provenance is authoritative even if every snapshot approval key was stripped
    // and no approval row exists yet: a non-rollback deployment on/from a production environment
    // can never bypass the human approval gate.
    let production_provenance = environment.kind == CoreKind::Production
        || deployment
            .snapshot
            .get("environment_kind")
            .and_then(Value::as_str)
            == Some("production");
    let approval_scoped = deployment.snapshot.get("beta_deployment_id").is_some()
        || deployment.snapshot.get("required_approvals").is_some()
        || deployment.snapshot.get("approval_pending").is_some()
        || has_approval_rows
        || production_provenance;
    if !approval_scoped {
        return Ok(None);
    }
    let snapshot_required = deployment
        .snapshot
        .get("required_approvals")
        .and_then(Value::as_u64);
    let mut required = snapshot_required.unwrap_or(0);
    let recorded_required: Option<i64> = sqlx::query_scalar(
        "SELECT max(CASE WHEN payload->>'approvals_required' ~ '^[0-9]{1,4}$' \
            THEN (payload->>'approvals_required')::bigint END) \
         FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'approval_recorded'",
    )
    .bind(deployment.id)
    .fetch_one(tx.as_mut())
    .await?;
    let recorded_required = recorded_required.and_then(|value| u64::try_from(value).ok());
    if let Some(recorded_required) = recorded_required {
        required = required.max(recorded_required);
    }
    let has_dispatch: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched')",
    )
    .bind(deployment.id)
    .fetch_one(tx.as_mut())
    .await?;
    // Use the live environment threshold until dispatch, and also when a production-provenance
    // snapshot lost all frozen/recorded threshold evidence (fail closed instead of defaulting to
    // one approval without evidence).
    if !has_dispatch
        || (production_provenance && snapshot_required.is_none() && recorded_required.is_none())
    {
        required = required.max(u64::from(environment.required_approvals));
    }
    Ok(Some(required.max(1)))
}

/// Returns true while a deployment is still pre-dispatch awaiting required approvals.
///
/// Every provider dispatch atomically moves a deployment from `queued` to `building` (or
/// `failed`) in the same transaction, so any persisted `queued` deployment is pre-dispatch and
/// must never be refreshed/polled or cancelled through the provider. In addition, durable
/// `environment_production_approvals` rows are counted against the frozen approval threshold so a
/// tampered snapshot flag/threshold or reclassified environment cannot reopen the provider path.
async fn deployment_awaiting_approval_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    deployment: &DeploymentRecord,
) -> Result<bool, EnvironmentError> {
    if deployment.status == CoreDeploymentStatus::Queued {
        return Ok(true);
    }
    if deployment
        .snapshot
        .get("approval_pending")
        .and_then(Value::as_bool)
        == Some(true)
    {
        return Ok(true);
    }
    if let Some(required) =
        deployment_approval_requirement_in_tx(tx, environment, deployment).await?
    {
        let approvals = u64::from(production_approval_count_in_tx(tx, deployment.id).await?);
        if approvals < required {
            return Ok(true);
        }
    }
    Ok(false)
}

enum ProviderObservationOutcome {
    Applied {
        deployment: DeploymentRecord,
        confirmed: bool,
    },
    TransientFailure {
        deployment: DeploymentRecord,
    },
}

/// Records a transient status-observation failure without changing the deployment's lifecycle
/// state. Consecutive identical outages are deduplicated in the timeline so background polling
/// cannot flood the audit/timeline while still making the outage visible.
#[allow(clippy::too_many_arguments)]
async fn record_transient_observation_failure_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    deployment: &DeploymentRecord,
    error_code: &str,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(), EnvironmentError> {
    let last = sqlx::query(
        "SELECT event_type, payload FROM environment_deployment_events \
         WHERE deployment_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(deployment.id)
    .fetch_optional(tx.as_mut())
    .await?;
    if let Some(row) = last {
        let event_type: String = row.try_get("event_type")?;
        let payload: Json<Value> = row.try_get("payload")?;
        if event_type == "status_observation_failed"
            && payload.0.get("error_code").and_then(Value::as_str) == Some(error_code)
        {
            return Ok(());
        }
    }
    insert_deployment_timeline_in_tx(
        tx,
        deployment,
        "status_observation_failed",
        Some(deployment.status),
        None,
        actor,
        json!({
            "error_code": error_code,
            "transient": true,
            "provider_status": deployment.provider_status,
        }),
        now,
    )
    .await?;
    record_environment_audit_in_tx(
        tx,
        environment.project_id,
        "environment.deployment_status_observation_failed",
        "environment_deployment",
        deployment.id,
        actor,
        json!({
            "environment_id": environment.id,
            "status": deployment.status.as_str(),
            "error_code": error_code,
            "transient": true,
        }),
    )
    .await?;
    Ok(())
}

/// Polls the configured provider and applies a verified report, or leaves the deployment active
/// when the status endpoint is only temporarily unreachable.
///
/// Transient observation failures (transport/network/timeout/rate-limit/5xx) are never converted
/// into a confirmed `failed` terminal deployment; they are recorded in the timeline/audit and the
/// deployment remains active so a later poll can still confirm the real provider outcome.
#[allow(clippy::too_many_lines)]
async fn observe_provider_status_in_tx(
    state: &crate::AppState,
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    deployment: &mut DeploymentRecord,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<ProviderObservationOutcome, EnvironmentError> {
    let slug = project_slug(state, environment.project_id).await?;
    let secret_bindings = load_provider_secret_bindings_in_tx(tx, environment.project_id).await?;
    let secret_binding_denied = !provider_secret_bindings_cover(
        environment.project_id,
        &environment.provider_config,
        &secret_bindings,
    );
    let provider_request = provider_request_for(environment, &slug, deployment, secret_bindings);
    let recorded = recorded_dispatch_in_tx(tx, deployment.id).await?;
    let binding_error =
        dispatch_identity_error(&environment.provider_config, deployment, recorded.as_ref())
            .or_else(|| secret_binding_denied.then_some("secret_binding_denied"));
    let report = if let Some(code) = binding_error {
        ProviderStatusReport {
            status: ProviderReportedStatus::Failed,
            commit_sha: None,
            version_tag: None,
            image_tag: None,
            artifact_digest: None,
            external_run_url: None,
            run_id: None,
            error: Some(code.to_owned()),
        }
    } else {
        let provider = state
            .environment_providers()
            .for_config(&environment.provider_config)
            .map_err(|error| EnvironmentError::Provider(error.to_string()))?;
        match provider
            .poll(&provider_request, &deployment.provider_handle)
            .await
        {
            Ok(report) => report,
            Err(error) if error.is_transient_observation_failure() => {
                let code = error.transient_observation_code();
                tracing::warn!(
                    environment_id = %environment.id,
                    deployment_id = %deployment.id,
                    error_code = %code,
                    "transient provider status observation failure; deployment stays active"
                );
                record_transient_observation_failure_in_tx(
                    tx,
                    environment,
                    deployment,
                    &code,
                    actor,
                    now,
                )
                .await?;
                return Ok(ProviderObservationOutcome::TransientFailure {
                    deployment: deployment.clone(),
                });
            }
            Err(error) => ProviderStatusReport {
                status: ProviderReportedStatus::Failed,
                commit_sha: None,
                version_tag: None,
                image_tag: None,
                artifact_digest: None,
                external_run_url: None,
                run_id: None,
                error: Some(error.to_string()),
            },
        }
    };
    let (mut current, transition_plan) = plan_provider_transitions(deployment, &report);
    let confirmed = apply_provider_report_in_tx(
        tx,
        environment,
        &mut current,
        &report,
        transition_plan,
        actor,
        now,
    )
    .await?;
    *deployment = current.clone();
    Ok(ProviderObservationOutcome::Applied {
        deployment: current,
        confirmed,
    })
}

/// Polls provider/CI status and applies verified transitions.
///
/// A deployment only becomes `succeeded` when the provider report confirms the exact commit sha
/// and (when present) version tag; mismatches mark the deployment failed. A temporary
/// status-observation outage leaves the active deployment untouched and records a visible
/// transient timeline/audit entry instead of failing the deployment.
///
/// # Errors
///
/// Returns not-found/provider errors.
pub async fn refresh_deployment(
    state: &crate::AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    environment_id: Uuid,
    deployment_id: Uuid,
) -> Result<EnvironmentDeploymentView, EnvironmentError> {
    let now = state.auth().now();
    let mut tx = state.pool().begin().await?;
    let environment = load_environment_row_in_tx(&mut tx, project_id, environment_id, true).await?;
    let mut deployment =
        load_deployment_row_in_tx(&mut tx, project_id, environment_id, deployment_id, true).await?;
    if !deployment.status.is_active() && deployment.status != CoreDeploymentStatus::Queued {
        tx.commit().await?;
        return deployment.to_view();
    }
    // A multi-approval production deployment stays queued without any provider dispatch until the
    // distinct-approver threshold is reached. Refreshing it must never poll a provider, advance the
    // deployment, or bypass the approval gate. Durable approval rows are checked as well as the
    // snapshot flag so a stale/tampered snapshot cannot reopen the path.
    if deployment_awaiting_approval_in_tx(&mut tx, &environment, &deployment).await? {
        tx.rollback().await?;
        return Err(EnvironmentError::Conflict(
            "Deployment is awaiting required production approvals.".to_owned(),
        ));
    }
    let outcome = observe_provider_status_in_tx(
        state,
        &mut tx,
        &environment,
        &mut deployment,
        QueueActor::User(actor.account_id),
        now,
    )
    .await?;
    let current = match outcome {
        ProviderObservationOutcome::Applied { deployment, .. } => deployment,
        ProviderObservationOutcome::TransientFailure { deployment } => {
            tx.commit().await?;
            return deployment.to_view();
        }
    };
    if !current.status.is_active() {
        let _ = drain_pending_alpha_deployments_in_tx(
            &mut tx,
            state.pool(),
            state.environment_providers(),
            project_id,
            environment_id,
            now,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(current.to_view()?)
}

/// Summary of one automatic environment reconciliation sweep.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct EnvironmentReconciliationReport {
    /// Active dispatched deployments whose provider status was polled.
    pub polled_deployments: usize,
    /// Deployments whose status/revision changed during the sweep.
    pub updated_deployments: usize,
    /// Deployments confirmed `succeeded` by an exact provider/CI result.
    pub confirmed_deployments: usize,
    /// Deployments that reached a terminal status (`succeeded`, `failed`, `cancelled`).
    pub terminal_deployments: usize,
    /// Deployments left active because the status observation failed transiently.
    pub transient_failures: usize,
    /// Automatic alpha environments drained of pending commits.
    pub alpha_environments_drained: usize,
    /// Deferred alpha deployments dispatched by the sweep.
    pub alpha_deployments_dispatched: usize,
    /// Per-environment failures isolated so other environments could still progress.
    pub failed_environments: usize,
}

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
struct ReconcileDeploymentOutcome {
    polled: bool,
    updated: bool,
    confirmed: bool,
    terminal: bool,
    transient: bool,
    alpha_dispatched: usize,
}

async fn reconcile_one_active_deployment(
    state: &crate::AppState,
    project_id: Uuid,
    environment_id: Uuid,
    deployment_id: Uuid,
    now: OffsetDateTime,
) -> Result<ReconcileDeploymentOutcome, EnvironmentError> {
    let mut outcome = ReconcileDeploymentOutcome::default();
    let mut tx = state.pool().begin().await?;
    let environment =
        match load_environment_row_in_tx(&mut tx, project_id, environment_id, true).await {
            Ok(environment) => environment,
            Err(EnvironmentError::NotFound) => {
                tx.rollback().await?;
                return Ok(outcome);
            }
            Err(error) => return Err(error),
        };
    let mut deployment =
        match load_deployment_row_in_tx(&mut tx, project_id, environment_id, deployment_id, true)
            .await
        {
            Ok(deployment) => deployment,
            Err(EnvironmentError::NotFound) => {
                tx.rollback().await?;
                return Ok(outcome);
            }
            Err(error) => return Err(error),
        };
    if !deployment.status.is_active() || deployment.status == CoreDeploymentStatus::Queued {
        tx.rollback().await?;
        return Ok(outcome);
    }
    if deployment_awaiting_approval_in_tx(&mut tx, &environment, &deployment).await? {
        tx.rollback().await?;
        return Ok(outcome);
    }
    let before_status = deployment.status;
    let before_revision = deployment.revision;
    outcome.polled = true;
    match observe_provider_status_in_tx(
        state,
        &mut tx,
        &environment,
        &mut deployment,
        QueueActor::System,
        now,
    )
    .await?
    {
        ProviderObservationOutcome::TransientFailure { .. } => {
            outcome.transient = true;
            tx.commit().await?;
        }
        ProviderObservationOutcome::Applied {
            deployment: updated,
            confirmed,
        } => {
            outcome.updated =
                updated.status != before_status || updated.revision != before_revision;
            outcome.confirmed = confirmed;
            outcome.terminal = !updated.status.is_active();
            if outcome.terminal {
                let created = drain_pending_alpha_deployments_in_tx(
                    &mut tx,
                    state.pool(),
                    state.environment_providers(),
                    project_id,
                    environment_id,
                    now,
                )
                .await?;
                outcome.alpha_dispatched = created.len();
            }
            tx.commit().await?;
        }
    }
    Ok(outcome)
}

async fn drain_pending_alpha_environment(
    state: &crate::AppState,
    project_id: Uuid,
    environment_id: Uuid,
    now: OffsetDateTime,
) -> Result<Vec<Uuid>, EnvironmentError> {
    let mut tx = state.pool().begin().await?;
    let created = drain_pending_alpha_deployments_in_tx(
        &mut tx,
        state.pool(),
        state.environment_providers(),
        project_id,
        environment_id,
        now,
    )
    .await?;
    tx.commit().await?;
    Ok(created)
}

/// Runs one automatic server-side reconciliation sweep.
///
/// Polls every active dispatched deployment (`building`/`deploying`) using the configured
/// provider adapter, applies only provider/CI-confirmed outcomes, leaves deployments active on
/// transient status-observation failures, and automatically drains deferred alpha deployments FIFO
/// once the environment is idle. Each environment/deployment is isolated in its own transaction so
/// one failure cannot block the rest of the sweep.
///
/// # Errors
///
/// Returns persistence errors from loading the reconciliation candidates; per-environment failures
/// are counted in [`EnvironmentReconciliationReport::failed_environments`] and logged (redacted).
pub async fn reconcile_environment_deployments_once(
    state: &crate::AppState,
) -> Result<EnvironmentReconciliationReport, EnvironmentError> {
    let now = state.auth().now();
    let rows = sqlx::query(
        "SELECT project_id, environment_id, id FROM environment_deployments \
         WHERE status IN ('building', 'deploying') \
         ORDER BY created_at ASC, id ASC",
    )
    .fetch_all(state.pool())
    .await?;
    let mut report = EnvironmentReconciliationReport::default();
    for row in rows {
        let project_id: Uuid = row.try_get("project_id")?;
        let environment_id: Uuid = row.try_get("environment_id")?;
        let deployment_id: Uuid = row.try_get("id")?;
        match reconcile_one_active_deployment(state, project_id, environment_id, deployment_id, now)
            .await
        {
            Ok(outcome) => {
                report.polled_deployments += usize::from(outcome.polled);
                report.updated_deployments += usize::from(outcome.updated);
                report.confirmed_deployments += usize::from(outcome.confirmed);
                report.terminal_deployments += usize::from(outcome.terminal);
                report.transient_failures += usize::from(outcome.transient);
                report.alpha_deployments_dispatched += outcome.alpha_dispatched;
            }
            Err(error) => {
                report.failed_environments += 1;
                tracing::warn!(
                    project_id = %project_id,
                    environment_id = %environment_id,
                    deployment_id = %deployment_id,
                    error = %safe_error_text(&error.to_string()),
                    "environment deployment reconciliation failed; continuing sweep"
                );
            }
        }
    }
    // Also drain deferred alpha commits for idle automatic alpha environments (for example after a
    // restart where the previous active deployment already ended, or when pending rows survived
    // independently of a terminal refresh).
    let pending_rows = sqlx::query(
        "SELECT DISTINCT e.project_id, e.id \
         FROM environments e \
         JOIN environment_pending_alpha_deployments p \
           ON p.project_id = e.project_id AND p.environment_id = e.id \
         WHERE e.kind = 'alpha' AND e.deploy_policy = 'auto' AND e.status = 'active' AND NOT e.protected \
           AND NOT (e.provider_config ? 'observe_push') \
         ORDER BY e.project_id, e.id",
    )
    .fetch_all(state.pool())
    .await?;
    for row in pending_rows {
        let project_id: Uuid = row.try_get("project_id")?;
        let environment_id: Uuid = row.try_get("id")?;
        match drain_pending_alpha_environment(state, project_id, environment_id, now).await {
            Ok(created) => {
                if !created.is_empty() {
                    report.alpha_environments_drained += 1;
                    report.alpha_deployments_dispatched += created.len();
                }
            }
            Err(error) => {
                report.failed_environments += 1;
                tracing::warn!(
                    project_id = %project_id,
                    environment_id = %environment_id,
                    error = %safe_error_text(&error.to_string()),
                    "deferred alpha reconciliation failed; continuing sweep"
                );
            }
        }
    }
    push::reconcile(state, &mut report).await?;
    Ok(report)
}

fn plan_provider_transitions(
    deployment: &DeploymentRecord,
    report: &ProviderStatusReport,
) -> (DeploymentRecord, Vec<CoreDeploymentStatus>) {
    let current = deployment.clone();
    let desired = match report.status {
        ProviderReportedStatus::Pending => current.status,
        ProviderReportedStatus::Building => match current.status {
            CoreDeploymentStatus::Queued | CoreDeploymentStatus::Building => {
                CoreDeploymentStatus::Building
            }
            other => other,
        },
        ProviderReportedStatus::Deploying => CoreDeploymentStatus::Deploying,
        ProviderReportedStatus::Succeeded => CoreDeploymentStatus::Succeeded,
        ProviderReportedStatus::Failed => CoreDeploymentStatus::Failed,
        ProviderReportedStatus::Cancelled => CoreDeploymentStatus::Cancelled,
    };
    if desired == current.status {
        return (current, Vec::new());
    }
    // Walk valid intermediate transitions (queued -> building -> deploying -> succeeded).
    let path: Vec<CoreDeploymentStatus> = match (current.status, desired) {
        (CoreDeploymentStatus::Queued, CoreDeploymentStatus::Deploying) => {
            vec![
                CoreDeploymentStatus::Building,
                CoreDeploymentStatus::Deploying,
            ]
        }
        (CoreDeploymentStatus::Queued, CoreDeploymentStatus::Succeeded) => vec![
            CoreDeploymentStatus::Building,
            CoreDeploymentStatus::Deploying,
            CoreDeploymentStatus::Succeeded,
        ],
        (CoreDeploymentStatus::Building, CoreDeploymentStatus::Succeeded) => vec![
            CoreDeploymentStatus::Deploying,
            CoreDeploymentStatus::Succeeded,
        ],
        (_, other) => vec![other],
    };
    (current, path)
}

fn snapshot_path<'a>(snapshot: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(snapshot, |value, key| value.get(*key))
}

/// Reads a deployment identity field across every supplied alias path and requires agreement.
/// Missing aliases are allowed; malformed values or conflicting aliases fail closed.
fn snapshot_identity_aliases(
    snapshot: &Value,
    paths: &[&[&str]],
    case_insensitive: bool,
    validator: fn(&str) -> bool,
) -> Result<Option<String>, &'static str> {
    let mut found: Option<String> = None;
    for path in paths {
        let Some(value) = snapshot_path(snapshot, path) else {
            continue;
        };
        if value.is_null() {
            continue;
        }
        let Some(raw) = value
            .as_str()
            .map(str::trim)
            .filter(|value| !value.is_empty() && validator(value))
        else {
            return Err("conflicting_candidate_identity_aliases");
        };
        if let Some(existing) = &found {
            let same = if case_insensitive {
                existing.eq_ignore_ascii_case(raw)
            } else {
                existing == raw
            };
            if !same {
                return Err("conflicting_candidate_identity_aliases");
            }
        } else {
            found = Some(raw.to_owned());
        }
    }
    Ok(found)
}

fn snapshot_artifact_digest_aliases(snapshot: &Value) -> Result<Option<String>, &'static str> {
    snapshot_identity_aliases(
        snapshot,
        &[
            &["artifact_digest"][..],
            &["manifest", "artifact_digest"][..],
            &["candidate_identity", "artifact_digest"][..],
            &["manifest", "verification", "artifact_digest"][..],
        ],
        true,
        rules::is_immutable_artifact_digest,
    )
}

fn snapshot_tree_sha_aliases(snapshot: &Value) -> Result<Option<String>, &'static str> {
    snapshot_identity_aliases(
        snapshot,
        &[
            &["composition_tree_sha"][..],
            &["manifest", "tree_sha"][..],
            &["candidate_identity", "tree_sha"][..],
            &["manifest", "verification", "tree_sha"][..],
        ],
        true,
        rules::is_full_commit_sha,
    )
}

fn snapshot_head_commit_aliases(snapshot: &Value) -> Result<Option<String>, &'static str> {
    snapshot_identity_aliases(
        snapshot,
        &[
            &["commit_sha"][..],
            &["manifest", "head_commit"][..],
            &["candidate_identity", "composed_commit_sha"][..],
            &["candidate_identity", "head_commit"][..],
            &["manifest", "verification", "composed_commit_sha"][..],
        ],
        true,
        rules::is_full_commit_sha,
    )
}

fn snapshot_source_commits_aliases(snapshot: &Value) -> Result<Vec<String>, &'static str> {
    let mut found: Option<BTreeSet<String>> = None;
    for path in [
        &["manifest", "verification", "source_commits"][..],
        &["candidate_identity", "source_commits"][..],
    ] {
        let Some(value) = snapshot_path(snapshot, path) else {
            continue;
        };
        if value.is_null() {
            continue;
        }
        let Some(items) = value.as_array() else {
            return Err("conflicting_candidate_identity_aliases");
        };
        let mut set = BTreeSet::new();
        for item in items {
            let Some(commit) = item
                .as_str()
                .map(str::trim)
                .filter(|value| rules::is_full_commit_sha(value))
            else {
                return Err("conflicting_candidate_identity_aliases");
            };
            if !set.insert(commit.to_ascii_lowercase()) {
                return Err("conflicting_candidate_identity_aliases");
            }
        }
        if let Some(existing) = &found {
            if existing != &set {
                return Err("conflicting_candidate_identity_aliases");
            }
        } else {
            found = Some(set);
        }
    }
    Ok(found
        .map(|set| set.into_iter().collect())
        .unwrap_or_default())
}

/// Returns the immutable candidate artifact digest a deployment must confirm, when the
/// deployment carries candidate provenance (beta candidate, production approval from a beta
/// snapshot or rollback of either). A candidate-scoped snapshot missing a valid digest, or
/// carrying conflicting digest aliases, fails closed instead of allowing an unconfirmed provider
/// success.
fn deployment_required_candidate_artifact_digest(
    deployment: &DeploymentRecord,
) -> Option<Result<String, &'static str>> {
    let snapshot = &deployment.snapshot;
    let candidate_scoped = deployment.source_type == CoreSourceType::Candidate
        || snapshot.get("manifest").is_some()
        || snapshot.get("candidate_identity").is_some()
        || snapshot.get("artifact_digest").is_some();
    if !candidate_scoped {
        return None;
    }
    let digest = match snapshot_artifact_digest_aliases(snapshot) {
        Ok(digest) => digest,
        Err(code) => return Some(Err(code)),
    };
    Some(match digest {
        Some(value) => Ok(value),
        None => Err("missing_candidate_artifact_digest"),
    })
}

fn confirm_provider_success(
    provider_config: &Value,
    deployment: &DeploymentRecord,
    recorded: Option<&RecordedDispatch>,
    report: &ProviderStatusReport,
) -> Result<(String, Option<String>), &'static str> {
    // A success report carrying an error message is contradictory evidence and must never be
    // accepted as a confirmed deployment.
    if report
        .error
        .as_deref()
        .is_some_and(|error| !error.trim().is_empty())
    {
        return Err("contradictory_provider_evidence");
    }
    if let Some(code) = dispatch_identity_error(provider_config, deployment, recorded) {
        return Err(code);
    }
    let recorded = recorded.ok_or("missing_dispatch_run_confirmation")?;
    let recorded_run_id = recorded
        .run_id
        .as_deref()
        .ok_or("missing_dispatch_run_confirmation")?;
    let reported_run_id = report
        .run_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or("missing_run_confirmation")?;
    if reported_run_id != recorded_run_id {
        return Err("run_confirmation_mismatch");
    }
    let Some(commit) = report.commit_sha.as_deref() else {
        return Err("missing_commit_confirmation");
    };
    let commit = commit.trim().to_ascii_lowercase();
    if !rules::is_full_commit_sha(&commit) || !commit.eq_ignore_ascii_case(&deployment.commit_sha) {
        return Err("commit_confirmation_mismatch");
    }
    if let Some(expected_tag) = deployment.version_tag.as_deref() {
        let Some(reported_tag) = report.version_tag.as_deref() else {
            return Err("missing_tag_confirmation");
        };
        if reported_tag != expected_tag {
            return Err("tag_confirmation_mismatch");
        }
    }
    if let Some(expected_image) = recorded.image_tag.as_deref() {
        let Some(reported_image) = report.image_tag.as_deref() else {
            return Err("missing_image_tag_confirmation");
        };
        if reported_image != expected_image {
            return Err("image_tag_mismatch");
        }
    }
    if let Some(expected_digest) = deployment_required_candidate_artifact_digest(deployment) {
        let expected_digest = expected_digest?;
        let Some(reported_digest) = report
            .artifact_digest
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            return Err("missing_artifact_digest_confirmation");
        };
        if !rules::is_immutable_artifact_digest(reported_digest)
            || reported_digest != expected_digest
        {
            return Err("artifact_digest_mismatch");
        }
    }
    Ok((commit, report.version_tag.clone()))
}

async fn production_approval_confirmation_error_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    deployment: &DeploymentRecord,
) -> Result<Option<&'static str>, EnvironmentError> {
    let Some(required) = deployment_approval_requirement_in_tx(tx, environment, deployment).await?
    else {
        return Ok(None);
    };
    let approvals = u64::from(production_approval_count_in_tx(tx, deployment.id).await?);
    if approvals < required {
        return Ok(Some("production_approvals_missing"));
    }
    Ok(None)
}

#[allow(clippy::too_many_arguments)]
async fn apply_provider_report_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    deployment: &mut DeploymentRecord,
    report: &ProviderStatusReport,
    plan: Vec<CoreDeploymentStatus>,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<bool, EnvironmentError> {
    let mut sanitized_report = report.clone();
    sanitized_report.external_run_url = report
        .external_run_url
        .as_deref()
        .and_then(sanitize_provider_url);
    let report = &sanitized_report;
    let mut confirmed = false;
    // Provider/CI success claims are independently validated before any succeeded transition.
    let mut pending_failure: Option<&'static str> = None;
    let mut validated_success: Option<(String, Option<String>)> = None;
    if report.status == ProviderReportedStatus::Succeeded {
        let recorded = recorded_dispatch_in_tx(tx, deployment.id).await?;
        if let Some(error_code) =
            production_approval_confirmation_error_in_tx(tx, environment, deployment).await?
        {
            pending_failure = Some(error_code);
        } else {
            match confirm_provider_success(
                &environment.provider_config,
                deployment,
                recorded.as_ref(),
                report,
            ) {
                Ok(values) => validated_success = Some(values),
                Err(error_code) => pending_failure = Some(error_code),
            }
        }
    }
    if let Some(error_code) = pending_failure {
        let from = deployment.status;
        validate_deployment_transition(from, CoreDeploymentStatus::Failed)
            .map_err(EnvironmentError::Rule)?;
        let update = format!(
            "UPDATE environment_deployments SET status = 'failed', error = $2, provider_status = $3, \
                external_run_url = COALESCE($4, external_run_url), finished_at = $5, \
                revision = revision + 1, updated_at = $5 WHERE id = $1 RETURNING {DEPLOYMENT_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(update))
            .bind(deployment.id)
            .bind(error_code)
            .bind(format!("failed:{error_code}"))
            .bind(report.external_run_url.as_deref())
            .bind(now)
            .fetch_one(tx.as_mut())
            .await?;
        *deployment = DeploymentRecord::from_row(&row)?;
        insert_deployment_timeline_in_tx(
            tx,
            deployment,
            "provider_confirmation_rejected",
            Some(from),
            Some(CoreDeploymentStatus::Failed),
            actor,
            json!({"error_code": error_code, "reported_commit_sha": report.commit_sha, "reported_version_tag": report.version_tag}),
            now,
        )
        .await?;
        emit_deployment_status_in_tx(
            tx,
            deployment,
            environment.kind,
            from,
            CoreDeploymentStatus::Failed,
            actor,
            Some(error_code),
            now,
        )
        .await?;
        return Ok(false);
    }
    for next in plan {
        let from = deployment.status;
        validate_deployment_transition(from, next).map_err(EnvironmentError::Rule)?;
        let error_text = report.error.as_deref().map(safe_error_text);
        let confirmed_commit = if next == CoreDeploymentStatus::Succeeded {
            validated_success.as_ref().map(|(commit, _)| commit.clone())
        } else {
            None
        };
        let confirmed_tag = if next == CoreDeploymentStatus::Succeeded {
            validated_success.as_ref().and_then(|(_, tag)| tag.clone())
        } else {
            None
        };
        let finished = matches!(
            next,
            CoreDeploymentStatus::Succeeded
                | CoreDeploymentStatus::Failed
                | CoreDeploymentStatus::Cancelled
        );
        let provider_status = match next {
            CoreDeploymentStatus::Building => "building",
            CoreDeploymentStatus::Deploying => "deploying",
            CoreDeploymentStatus::Succeeded => "confirmed_success",
            CoreDeploymentStatus::Failed => "failed",
            CoreDeploymentStatus::Cancelled => "cancelled",
            _ => "queued",
        };
        let update = format!(
            "UPDATE environment_deployments SET status = $2, error = COALESCE($3, error), \
                provider_status = $4, external_run_url = COALESCE($5, external_run_url), \
                confirmed_commit_sha = COALESCE($6, confirmed_commit_sha), \
                confirmed_version_tag = COALESCE($7, confirmed_version_tag), \
                finished_at = CASE WHEN $8 THEN $9 ELSE finished_at END, \
                started_at = COALESCE(started_at, $9), \
                revision = revision + 1, updated_at = $9 \
             WHERE id = $1 RETURNING {DEPLOYMENT_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(update))
            .bind(deployment.id)
            .bind(next.as_str())
            .bind(error_text.as_deref())
            .bind(provider_status)
            .bind(report.external_run_url.as_deref())
            .bind(confirmed_commit.as_deref())
            .bind(confirmed_tag.as_deref())
            .bind(finished)
            .bind(now)
            .fetch_one(tx.as_mut())
            .await?;
        *deployment = DeploymentRecord::from_row(&row)?;
        emit_deployment_status_in_tx(
            tx,
            deployment,
            environment.kind,
            from,
            next,
            actor,
            error_text.as_deref(),
            now,
        )
        .await?;
        if next == CoreDeploymentStatus::Succeeded {
            // A rollback only supersedes the previously live deployment after the provider/CI
            // confirmed the exact restored commit. Failed/cancelled rollbacks leave the current
            // deployment and pointer untouched.
            let superseded_id = deployment
                .snapshot
                .get("superseded_deployment_id")
                .and_then(Value::as_str)
                .and_then(|raw| Uuid::parse_str(raw).ok())
                .filter(|id| *id != deployment.id);
            if let Some(superseded_id) = superseded_id
                && environment.current_deployment_id == Some(superseded_id)
            {
                let sql = format!(
                    "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
                     WHERE project_id = $1 AND environment_id = $2 AND id = $3 FOR UPDATE"
                );
                let existing = sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(environment.project_id)
                    .bind(environment.id)
                    .bind(superseded_id)
                    .fetch_optional(tx.as_mut())
                    .await?;
                if let Some(row) = existing {
                    let superseded = DeploymentRecord::from_row(&row)?;
                    if superseded.status == CoreDeploymentStatus::Succeeded {
                        let update = format!(
                            "UPDATE environment_deployments SET status = 'rolled_back', \
                                finished_at = COALESCE(finished_at, $2), revision = revision + 1, \
                                updated_at = $2 WHERE id = $1 RETURNING {DEPLOYMENT_COLUMNS}"
                        );
                        let row = sqlx::query(sqlx::AssertSqlSafe(update))
                            .bind(superseded.id)
                            .bind(now)
                            .fetch_one(tx.as_mut())
                            .await?;
                        let superseded = DeploymentRecord::from_row(&row)?;
                        insert_deployment_timeline_in_tx(
                            tx,
                            &superseded,
                            "rolled_back",
                            Some(CoreDeploymentStatus::Succeeded),
                            Some(CoreDeploymentStatus::RolledBack),
                            actor,
                            json!({"rolled_back_by_deployment_id": deployment.id}),
                            now,
                        )
                        .await?;
                        emit_deployment_status_in_tx(
                            tx,
                            &superseded,
                            environment.kind,
                            CoreDeploymentStatus::Succeeded,
                            CoreDeploymentStatus::RolledBack,
                            actor,
                            None,
                            now,
                        )
                        .await?;
                    }
                }
            }
            sqlx::query(
                "UPDATE environments SET current_deployment_id = $2, revision = revision + 1, \
                    updated_at = $3 WHERE id = $1",
            )
            .bind(environment.id)
            .bind(deployment.id)
            .bind(now)
            .execute(tx.as_mut())
            .await?;
            confirmed = true;
        }
    }
    Ok(confirmed)
}

/// Cancels an active deployment (provider cancel is best-effort; state transitions audit).
///
/// # Errors
///
/// Returns conflict for terminal deployments.
#[allow(clippy::too_many_lines)]
pub async fn cancel_deployment(
    state: &crate::AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    environment_id: Uuid,
    deployment_id: Uuid,
    request: &CancelDeploymentRequest,
) -> Result<EnvironmentDeploymentView, EnvironmentError> {
    if let Err(issues) = request.validate() {
        return Err(EnvironmentError::Validation(issues));
    }
    let now = state.auth().now();
    let mut tx = state.pool().begin().await?;
    let environment = load_environment_row_in_tx(&mut tx, project_id, environment_id, true).await?;
    let mut deployment =
        load_deployment_row_in_tx(&mut tx, project_id, environment_id, deployment_id, true).await?;
    let from = deployment.status;
    if !from.is_active() && from != CoreDeploymentStatus::Queued {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::InvalidTransition {
                from,
                to: CoreDeploymentStatus::Cancelled,
            },
        ));
    }
    let approval_pending =
        deployment_awaiting_approval_in_tx(&mut tx, &environment, &deployment).await?;
    if !approval_pending {
        let slug = project_slug(state, project_id).await?;
        let secret_bindings = load_provider_secret_bindings_in_tx(&mut tx, project_id).await?;
        if !provider_secret_bindings_cover(
            environment.project_id,
            &environment.provider_config,
            &secret_bindings,
        ) {
            return Err(EnvironmentError::Conflict(
                "Provider secret binding is missing or does not authorize this project and destination."
                    .to_owned(),
            ));
        }
        let provider_request =
            provider_request_for(&environment, &slug, &deployment, secret_bindings);
        let recorded = recorded_dispatch_in_tx(&mut tx, deployment.id).await?;
        if let Some(code) =
            dispatch_identity_error(&environment.provider_config, &deployment, recorded.as_ref())
        {
            return Err(EnvironmentError::Conflict(format!(
                "Provider dispatch handle is invalid: {code}"
            )));
        }
        let provider = state
            .environment_providers()
            .for_config(&environment.provider_config)
            .map_err(|error| EnvironmentError::Provider(error.to_string()))?;
        let report = provider
            .cancel(&provider_request, &deployment.provider_handle)
            .await
            .map_err(|error| EnvironmentError::Provider(error.to_string()))?;
        // Cancellation is only terminal once the provider/CI confirms it. Pending, contradictory
        // or negative provider responses fail closed and leave the deployment active (and
        // retained pending alpha commits undispatched) so the user can retry or continue polling
        // for the real provider state.
        if report.status != ProviderReportedStatus::Cancelled {
            return Err(EnvironmentError::Conflict(
                "Provider cancellation was not confirmed; the deployment remains active."
                    .to_owned(),
            ));
        }
        let handle_run_id = deployment
            .provider_handle
            .get("run_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if report.run_id.as_deref() != handle_run_id {
            return Err(EnvironmentError::Conflict(
                "Provider cancellation confirmation does not match the dispatched run identity."
                    .to_owned(),
            ));
        }
        if !report
            .commit_sha
            .as_deref()
            .is_some_and(|commit| commit.trim().eq_ignore_ascii_case(&deployment.commit_sha))
        {
            return Err(EnvironmentError::Conflict(
                "Provider cancellation confirmation does not match the deployment commit."
                    .to_owned(),
            ));
        }
        if report.version_tag.as_deref() != deployment.version_tag.as_deref() {
            return Err(EnvironmentError::Conflict(
                "Provider cancellation confirmation does not match the deployment version tag."
                    .to_owned(),
            ));
        }
        let handle_image_tag = deployment
            .provider_handle
            .get("image_tag")
            .and_then(Value::as_str);
        if report.image_tag.as_deref() != handle_image_tag {
            return Err(EnvironmentError::Conflict(
                "Provider cancellation confirmation does not match the dispatched image tag."
                    .to_owned(),
            ));
        }
    }
    validate_deployment_transition(from, CoreDeploymentStatus::Cancelled)
        .map_err(EnvironmentError::Rule)?;
    let message = normalize_reason(request.reason.as_deref())
        .unwrap_or_else(|| "Cancelled by user.".to_owned());
    let update = format!(
        "UPDATE environment_deployments SET status = 'cancelled', error = $2, \
            provider_status = 'cancelled', finished_at = $3, revision = revision + 1, \
            updated_at = $3 WHERE id = $1 RETURNING {DEPLOYMENT_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(update))
        .bind(deployment.id)
        .bind(safe_error_text(&message))
        .bind(now)
        .fetch_one(tx.as_mut())
        .await?;
    deployment = DeploymentRecord::from_row(&row)?;
    emit_deployment_status_in_tx(
        &mut tx,
        &deployment,
        environment.kind,
        from,
        CoreDeploymentStatus::Cancelled,
        QueueActor::User(actor.account_id),
        Some("cancelled"),
        now,
    )
    .await?;
    let _ = drain_pending_alpha_deployments_in_tx(
        &mut tx,
        state.pool(),
        state.environment_providers(),
        project_id,
        environment_id,
        now,
    )
    .await?;
    tx.commit().await?;
    Ok(deployment.to_view()?)
}

/// Creates a rollback deployment targeting a previous succeeded deployment and marks the
/// superseded current deployment `rolled_back`.
///
/// # Errors
///
/// Returns rule/validation errors when target is invalid or another deployment is active.
#[allow(clippy::too_many_lines)]
pub async fn rollback_deployment(
    state: &crate::AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    environment_id: Uuid,
    request: &RollbackDeploymentRequest,
    headers: &HeaderMap,
) -> Result<(EnvironmentDeploymentView, bool), EnvironmentError> {
    if let Err(issues) = request.validate() {
        return Err(EnvironmentError::Validation(issues));
    }
    let now = state.auth().now();
    let target_id = request.target_deployment_id.as_uuid();
    let mut tx = state.pool().begin().await?;
    let environment = load_environment_row_in_tx(&mut tx, project_id, environment_id, true).await?;
    push::require_dispatch(&environment)?;
    // Re-authorize inside the lock-holding transaction: a concurrent environment update may have
    // reclassified this environment to production after the HTTP layer's pre-check read the old
    // kind. Production rollbacks require approve rights and a human session; non-production
    // rollbacks require deploy rights. PAT scope/read-only/allowlist checks run against the same
    // locked environment state.
    let capability = if environment.kind == CoreKind::Production {
        crate::authz::Capability::EnvironmentApprove
    } else {
        crate::authz::Capability::EnvironmentDeploy
    };
    let required_scopes: &[&str] = if capability == crate::authz::Capability::EnvironmentApprove {
        &["environment:approve"]
    } else {
        &["environment:deploy"]
    };
    crate::api::access::authorize_project_conn(
        tx.as_mut(),
        actor,
        project_id,
        capability,
        required_scopes,
    )
    .await
    .map_err(EnvironmentError::Authorization)?;
    if capability == crate::authz::Capability::EnvironmentApprove
        && actor.principal.kind != atrium_contracts::auth::PrincipalKind::Session
    {
        return Err(EnvironmentError::Authorization(
            crate::api::http::forbidden_error(),
        ));
    }
    let target = load_deployment_row_in_tx(&mut tx, project_id, environment_id, target_id, false)
        .await
        .map_err(|_| EnvironmentError::Rule(rules::EnvironmentRuleError::RollbackTargetMismatch))?;
    if environment.kind == CoreKind::Production
        && target
            .snapshot
            .get("environment_kind")
            .and_then(Value::as_str)
            != Some("production")
    {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::RollbackTargetMismatch,
        ));
    }
    let current_id = environment.current_deployment_id;
    let explicit_idempotency_key = header_idempotency_key(headers);
    let base_idempotency_key = rollback_replay_base_key(
        &mut tx,
        environment.id,
        current_id,
        target.id,
        explicit_idempotency_key.as_deref(),
    )
    .await?;
    let mut idempotency_key = base_idempotency_key.clone();
    // Idempotent replay must be checked before the frozen destination revision, environment
    // status, destination binding and concurrency validation, and before mutating the current
    // deployment pointer/status. A successful rollback bumps both the environment revision and
    // `current_deployment_id`, so retrying the exact original confirmation (with its pre-success
    // `expected_revision`) must still return the durable rollback deployment instead of failing
    // with a revision conflict or creating a second rollback.
    let existing = if explicit_idempotency_key.is_some() {
        let existing_sql = format!(
            "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
             WHERE environment_id = $1 AND idempotency_key = $2 \
             ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE"
        );
        sqlx::query(sqlx::AssertSqlSafe(existing_sql))
            .bind(environment.id)
            .bind(&idempotency_key)
            .fetch_optional(tx.as_mut())
            .await?
            .map(|row| DeploymentRecord::from_row(&row))
            .transpose()?
    } else {
        // Implicit keys also cover fresh retry attempts (`<base>:fresh:<uuid>`) and the post
        // success pointer lineage: once a rollback targeting this deployment succeeded, the
        // environment's current deployment is that rollback and its snapshot records the
        // superseded live deployment, which rebuilds the original base replay key.
        let fresh_prefix = format!("{base_idempotency_key}:fresh:");
        let lineage_sql = format!(
            "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments d \
             WHERE d.environment_id = $1 \
               AND (d.idempotency_key = $2 OR starts_with(d.idempotency_key, $3)) \
             ORDER BY (SELECT min(e.id) FROM environment_deployment_events e \
                       WHERE e.deployment_id = d.id) DESC NULLS LAST, d.id DESC \
             LIMIT 1 FOR UPDATE"
        );
        sqlx::query(sqlx::AssertSqlSafe(lineage_sql))
            .bind(environment.id)
            .bind(&base_idempotency_key)
            .bind(&fresh_prefix)
            .fetch_optional(tx.as_mut())
            .await?
            .map(|row| DeploymentRecord::from_row(&row))
            .transpose()?
    };
    if let Some(existing) = existing {
        let same_rollback_target = existing
            .snapshot
            .get("rollback_of_deployment_id")
            .and_then(Value::as_str)
            .and_then(|raw| Uuid::parse_str(raw).ok())
            == Some(target.id);
        if existing.commit_sha.eq_ignore_ascii_case(&target.commit_sha)
            && existing.source_type == target.source_type
            && same_rollback_target
        {
            let retryable_terminal = explicit_idempotency_key.is_none()
                && matches!(
                    existing.status,
                    CoreDeploymentStatus::Failed
                        | CoreDeploymentStatus::Cancelled
                        | CoreDeploymentStatus::RolledBack
                );
            if retryable_terminal {
                // A failed/cancelled rollback did not supersede the live deployment, so the same
                // rollback target must be retryable with a fresh idempotency key instead of
                // replaying the failed attempt forever.
                idempotency_key = format!("{base_idempotency_key}:fresh:{}", Uuid::now_v7());
            } else {
                tx.commit().await?;
                return Ok((existing.to_view()?, true));
            }
        } else {
            return Err(EnvironmentError::IdempotencyConflict);
        }
    }
    // Replay was resolved above, so a new request (including a fresh retry) must still satisfy
    // the frozen destination revision and require an active environment whose currently
    // configured destination matches the rollback target.
    if expected_revision_mismatch(request.expected_revision, environment.revision) {
        return Err(EnvironmentError::RevisionConflict {
            current: environment.revision,
        });
    }
    if environment.status != CoreStatus::Active {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::EnvironmentDisabled,
        ));
    }
    // A rollback may only restore a deployment that was confirmed against the environment's
    // currently configured provider destination. After the provider configuration is changed to
    // another destination, an old succeeded deployment is no longer a valid rollback target:
    // dispatching it would silently route the restored commit/tag to a destination that never
    // underwent that rollout. Reject before creating any deployment or calling the provider.
    if !deployment_dispatch_bound_in_tx(&mut tx, &environment, &target).await? {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::RollbackTargetMismatch,
        ));
    }
    if current_active_deployment_count(&mut tx, environment.id, None).await? {
        return Err(EnvironmentError::Rule(
            rules::EnvironmentRuleError::ConcurrentDeploymentActive,
        ));
    }
    validate_rollback(
        &environment.id.to_string(),
        current_id.map(|id| id.to_string()).as_deref(),
        &target.id.to_string(),
        &target.environment_id.to_string(),
        target.status,
        false,
    )
    .map_err(EnvironmentError::Rule)?;
    // The currently live deployment and `current_deployment_id` stay untouched while the
    // rollback is queued/building/deploying. They are only superseded after the provider/CI
    // confirms the exact restored commit, so a failed or cancelled rollback never takes the live
    // environment down or marks the previous deployment `rolled_back`.
    if let Some(current_id) = current_id {
        let current =
            load_deployment_row_in_tx(&mut tx, project_id, environment_id, current_id, true)
                .await?;
        rules::rollback_marks_current(Some(current.status)).map_err(EnvironmentError::Rule)?;
    }
    let version_tag = target.version_tag.clone();
    // Rollback restores an earlier deployment, so its provenance belongs to the original target
    // snapshot, not to the environment's current kind. In particular a deployment created while
    // the environment was custom/alpha must not become production-eligible beta merely because
    // the environment was later reclassified to beta and rolled back.
    let provenance_kind = target
        .snapshot
        .get("environment_kind")
        .cloned()
        .unwrap_or(Value::Null);
    let mut snapshot = json!({
        "environment_id": environment.id.to_string(),
        "commit_sha": target.commit_sha,
        "source_type": target.source_type.as_str(),
        "source_ref": target.source_ref,
        "version_tag": version_tag,
        "rollback_of_deployment_id": target.id.to_string(),
        "superseded_deployment_id": current_id.map(|id| id.to_string()),
        "environment_revision": environment.revision,
        "environment_kind": provenance_kind,
    });
    for key in [
        "manifest",
        "candidate_digest",
        "candidate_identity",
        "artifact_digest",
        "composition_tree_sha",
        "beta_deployment_id",
        "beta_environment_id",
        "beta_commit_sha",
        "beta_version_tag",
        "beta_confirmed_commit_sha",
        "beta_status",
    ] {
        if let Some(value) = target.snapshot.get(key) {
            snapshot[key] = value.clone();
        }
    }
    let slug = project_slug(state, project_id).await?;
    let (deployment, replayed) = insert_and_dispatch_deployment_in_tx(
        &mut tx,
        state.pool(),
        state.environment_providers(),
        &environment,
        &slug,
        Uuid::now_v7(),
        target.candidate_id,
        target.task_id,
        target.source_type,
        target.source_ref.as_deref(),
        &target.commit_sha,
        version_tag.as_deref(),
        Some(actor.account_id),
        None,
        normalize_reason(request.reason.as_deref()).as_deref(),
        &idempotency_key,
        snapshot,
        QueueActor::User(actor.account_id),
        now,
    )
    .await?;
    tx.commit().await?;
    Ok((deployment.to_view()?, replayed))
}

/// Rebuilds the implicit rollback replay key from the frozen confirmation lineage.
///
/// The implicit key binds the live deployment that was current when the rollback was requested
/// (`superseded_deployment_id`) to the target deployment. After a successful rollback the
/// environment's current pointer moves to the rollback deployment itself; walking one step back
/// through `superseded_deployment_id` recovers the original replay identity so a retried
/// confirmation (including one carrying the pre-success `expected_revision`) replays instead of
/// creating a second rollback. Explicit keys are returned unchanged.
async fn rollback_replay_base_key(
    tx: &mut Transaction<'_, Postgres>,
    environment_id: Uuid,
    current_id: Option<Uuid>,
    target_id: Uuid,
    explicit_key: Option<&str>,
) -> Result<String, EnvironmentError> {
    if let Some(key) = explicit_key {
        return Ok(key.to_owned());
    }
    let mut lineage_current = current_id;
    if let Some(current_id) = current_id {
        let current_row: Option<(Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT snapshot->>'rollback_of_deployment_id', \
                    snapshot->>'superseded_deployment_id' \
             FROM environment_deployments WHERE environment_id = $1 AND id = $2",
        )
        .bind(environment_id)
        .bind(current_id)
        .fetch_optional(tx.as_mut())
        .await?;
        if let Some((rollback_of, superseded)) = current_row
            && rollback_of
                .as_deref()
                .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
                == Some(target_id)
        {
            lineage_current = superseded.and_then(|raw| Uuid::parse_str(raw.trim()).ok());
        }
    }
    Ok(format!(
        "rollback:{}:{}:{}",
        environment_id,
        lineage_current.map_or_else(|| "none".to_owned(), |id| id.to_string()),
        target_id
    ))
}

async fn beta_promotion_replay_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment_id: Uuid,
    base_key: &str,
    explicit: bool,
) -> Result<Option<DeploymentRecord>, EnvironmentError> {
    if explicit {
        let sql = format!(
            "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
             WHERE environment_id = $1 AND idempotency_key = $2 \
             ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(environment_id)
            .bind(base_key)
            .fetch_optional(tx.as_mut())
            .await?;
        return Ok(match row {
            Some(row) => Some(DeploymentRecord::from_row(&row)?),
            None => None,
        });
    }
    let fresh_prefix = format!("{base_key}:fresh:");
    let sql = format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments d \
         WHERE d.environment_id = $1 \
           AND (d.idempotency_key = $2 OR starts_with(d.idempotency_key, $3)) \
         ORDER BY (SELECT min(e.id) FROM environment_deployment_events e \
                   WHERE e.deployment_id = d.id) DESC NULLS LAST, d.id DESC \
         LIMIT 1 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(environment_id)
        .bind(base_key)
        .bind(&fresh_prefix)
        .fetch_optional(tx.as_mut())
        .await?;
    Ok(match row {
        Some(row) => Some(DeploymentRecord::from_row(&row)?),
        None => None,
    })
}

/// Verifies a persisted beta promotion is the exact replay of the requested candidate/tag
/// promotion. Conflicting candidate or version-tag reuse of an explicit idempotency key fails
/// closed instead of returning an unrelated deployment.
fn beta_promotion_replay_matches(
    existing: &DeploymentRecord,
    candidate_id: Uuid,
    version_tag: Option<&str>,
) -> bool {
    let expected_ref = format!("candidate:{candidate_id}");
    existing.source_type == CoreSourceType::Candidate
        && existing.candidate_id == Some(candidate_id)
        && existing.source_ref.as_deref() == Some(expected_ref.as_str())
        && existing.version_tag.as_deref() == version_tag
        && existing
            .snapshot
            .get("environment_kind")
            .and_then(Value::as_str)
            == Some("beta")
}

async fn production_deployment_replay_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment_id: Uuid,
    beta_deployment_id: Uuid,
    base_key: &str,
    explicit: bool,
) -> Result<Option<DeploymentRecord>, EnvironmentError> {
    // Explicit keys replay only the exact deployment that owns the key. Implicit deterministic
    // production keys also cover fresh retry attempts (`<base>:fresh:<uuid>`) and deployments
    // created for the same immutable beta snapshot under another request's explicit key (for
    // example the second approver of a multi-approval request retrying without a key), so a
    // repeated request after success returns that deployment instead of creating another one.
    // Creation order is taken from the append-only `deployment_requested` timeline event identity
    // (the test clock may freeze `created_at`).
    if explicit {
        let sql = format!(
            "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
             WHERE environment_id = $1 AND idempotency_key = $2 \
             ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(environment_id)
            .bind(base_key)
            .fetch_optional(tx.as_mut())
            .await?;
        return Ok(match row {
            Some(row) => Some(DeploymentRecord::from_row(&row)?),
            None => None,
        });
    }
    let fresh_prefix = format!("{base_key}:fresh:");
    let beta_id_text = beta_deployment_id.to_string();
    // Rollbacks copy the target snapshot's `beta_deployment_id` and production provenance, but a
    // rollback is a distinct action and must never be replayed as a production approval (nor hide
    // a later approval retry behind its successful status). Only production approval deployments
    // (non-rollback snapshots carrying the immutable approval record) join the beta-snapshot
    // replay identity below.
    let sql = format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments d \
         WHERE d.environment_id = $1 \
           AND (d.idempotency_key = $2 OR starts_with(d.idempotency_key, $3) \
                OR (d.snapshot->>'beta_deployment_id' = $4 \
                    AND d.snapshot->>'environment_kind' = 'production' \
                    AND d.rollback_of_deployment_id IS NULL \
                    AND d.snapshot->>'rollback_of_deployment_id' IS NULL \
                    AND d.snapshot->'approval' IS NOT NULL)) \
         ORDER BY (SELECT min(e.id) FROM environment_deployment_events e \
                   WHERE e.deployment_id = d.id) DESC NULLS LAST, d.id DESC \
         LIMIT 1 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(environment_id)
        .bind(base_key)
        .bind(&fresh_prefix)
        .bind(&beta_id_text)
        .fetch_optional(tx.as_mut())
        .await?;
    Ok(match row {
        Some(row) => Some(DeploymentRecord::from_row(&row)?),
        None => None,
    })
}

async fn production_approval_replay_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    environment_id: Uuid,
    approver_id: Uuid,
    idempotency_key: &str,
) -> Result<Option<Uuid>, EnvironmentError> {
    let deployment_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT deployment_id FROM environment_production_approvals \
         WHERE project_id = $1 AND environment_id = $2 AND approver_id = $3 \
           AND idempotency_key = $4 \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project_id)
    .bind(environment_id)
    .bind(approver_id)
    .bind(idempotency_key)
    .fetch_optional(tx.as_mut())
    .await?;
    Ok(deployment_id)
}

async fn production_approval_count_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    deployment_id: Uuid,
) -> Result<u32, EnvironmentError> {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT approver_id) FROM environment_production_approvals \
         WHERE deployment_id = $1",
    )
    .bind(deployment_id)
    .fetch_one(tx.as_mut())
    .await?;
    Ok(u32::try_from(count).unwrap_or(u32::MAX))
}

async fn production_approver_recorded_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    deployment_id: Uuid,
    approver_id: Uuid,
) -> Result<bool, EnvironmentError> {
    let recorded: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM environment_production_approvals \
         WHERE deployment_id = $1 AND approver_id = $2)",
    )
    .bind(deployment_id)
    .bind(approver_id)
    .fetch_one(tx.as_mut())
    .await?;
    Ok(recorded)
}

#[allow(clippy::too_many_arguments)]
async fn record_production_approval_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    environment_id: Uuid,
    deployment_id: Uuid,
    approver_id: Uuid,
    reason: &str,
    idempotency_key: Option<&str>,
    now: OffsetDateTime,
) -> Result<(), EnvironmentError> {
    sqlx::query(
        "INSERT INTO environment_production_approvals \
            (id, project_id, environment_id, deployment_id, approver_id, reason, \
             idempotency_key, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::now_v7())
    .bind(project_id)
    .bind(environment_id)
    .bind(deployment_id)
    .bind(approver_id)
    .bind(reason)
    .bind(idempotency_key)
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    Ok(())
}

async fn update_production_approval_snapshot_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    deployment: &mut DeploymentRecord,
    approval_pending: bool,
    approval_count: u32,
    required_approvals: u32,
    approved_by: Uuid,
    now: OffsetDateTime,
) -> Result<(), EnvironmentError> {
    if let Value::Object(map) = &mut deployment.snapshot {
        map.insert("approval_pending".to_owned(), Value::Bool(approval_pending));
        map.insert("approval_count".to_owned(), json!(approval_count));
        map.insert("required_approvals".to_owned(), json!(required_approvals));
    }
    let sql = format!(
        "UPDATE environment_deployments SET snapshot = $2, approved_by = $3, \
            revision = revision + 1, updated_at = $4 WHERE id = $1 RETURNING {DEPLOYMENT_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(deployment.id)
        .bind(Json(deployment.snapshot.clone()))
        .bind(approved_by)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await?;
    *deployment = DeploymentRecord::from_row(&row)?;
    Ok(())
}

/// Verifies a persisted production deployment is the exact replay of the requested beta snapshot
/// (same immutable beta deployment id, exact commit, version tag and production provenance).
fn production_replay_matches(
    existing: &DeploymentRecord,
    beta: &DeploymentRecord,
    version_tag: Option<&str>,
) -> bool {
    let same_beta = existing
        .snapshot
        .get("beta_deployment_id")
        .and_then(Value::as_str)
        .and_then(|raw| Uuid::parse_str(raw).ok())
        == Some(beta.id);
    // A rollback copies the target snapshot's beta identity/provenance. It is a different action,
    // so reusing a production approval key for a rollback deployment must conflict instead of
    // replaying the rollback as if it were the approved production deployment. Approval
    // deployments always persist the immutable `approval` snapshot record.
    let is_rollback = existing.rollback_of_deployment_id.is_some()
        || existing
            .snapshot
            .get("rollback_of_deployment_id")
            .is_some_and(|value| !value.is_null());
    let has_approval_record = existing
        .snapshot
        .get("approval")
        .is_some_and(Value::is_object);
    existing.source_type == CoreSourceType::Tag
        && existing.commit_sha.eq_ignore_ascii_case(&beta.commit_sha)
        && existing.version_tag.as_deref() == version_tag
        && existing
            .snapshot
            .get("environment_kind")
            .and_then(Value::as_str)
            == Some("production")
        && same_beta
        && !is_rollback
        && has_approval_record
}

fn snapshot_nullable_str_matches(snapshot: &Value, key: &str, expected: Option<&str>) -> bool {
    match snapshot.get(key) {
        Some(Value::Null) => expected.is_none(),
        Some(Value::String(value)) => expected == Some(value.as_str()),
        _ => false,
    }
}

/// Verifies a pending multi-approval production request still points at the exact frozen beta
/// target captured by the first approval (deployment id, environment, commit and version tag).
fn frozen_production_target_matches(pending: &DeploymentRecord, beta: &DeploymentRecord) -> bool {
    let snapshot = &pending.snapshot;
    let beta_id = beta.id.to_string();
    let beta_environment_id = beta.environment_id.to_string();
    let source_ref = format!("beta:{}", beta.id);
    pending.source_type == CoreSourceType::Tag
        && pending.commit_sha.eq_ignore_ascii_case(&beta.commit_sha)
        && snapshot.get("beta_deployment_id").and_then(Value::as_str) == Some(beta_id.as_str())
        && snapshot.get("beta_environment_id").and_then(Value::as_str)
            == Some(beta_environment_id.as_str())
        && snapshot
            .get("commit_sha")
            .and_then(Value::as_str)
            .is_some_and(|value| value.eq_ignore_ascii_case(&beta.commit_sha))
        && snapshot
            .get("beta_commit_sha")
            .and_then(Value::as_str)
            .is_some_and(|value| value.eq_ignore_ascii_case(&beta.commit_sha))
        && snapshot.get("source_ref").and_then(Value::as_str) == Some(source_ref.as_str())
        && snapshot_nullable_str_matches(snapshot, "version_tag", pending.version_tag.as_deref())
        && snapshot_nullable_str_matches(snapshot, "beta_version_tag", beta.version_tag.as_deref())
        && snapshot_nullable_str_matches(
            snapshot,
            "beta_confirmed_commit_sha",
            beta.confirmed_commit_sha.as_deref(),
        )
}

/// Explicit production deployment approval targeting the latest stable beta snapshot.
///
/// Production deployments require human-session manager/owner approvals. When the environment's
/// `required_approvals` threshold is greater than one, the first approval creates a durable
/// `queued` deployment awaiting additional distinct human approvers; the provider is dispatched
/// only when the threshold is reached. Repeating an approval by the same account is rejected.
///
/// # Errors
///
/// Returns rule/conflict errors when the target is not the latest succeeded beta snapshot,
/// the production environment is misconfigured, the approver is not an authorized human or has
/// already approved the pending deployment.
#[allow(clippy::too_many_lines)]
pub async fn deploy_production(
    state: &crate::AppState,
    actor: &Actor<'_>,
    principal: &Principal,
    project_id: Uuid,
    environment_id: Uuid,
    request: &ProductionDeployRequest,
    headers: &HeaderMap,
) -> Result<(EnvironmentDeploymentView, bool), EnvironmentError> {
    if let Err(issues) = request.validate() {
        return Err(EnvironmentError::Validation(issues));
    }
    let now = state.auth().now();
    let beta_deployment_id = request.beta_deployment_id.as_uuid();
    let mut tx = state.pool().begin().await?;
    let environment = load_environment_row_in_tx(&mut tx, project_id, environment_id, true).await?;
    let beta_sql = format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments WHERE project_id = $1 AND id = $2"
    );
    let beta_row = sqlx::query(sqlx::AssertSqlSafe(beta_sql))
        .bind(project_id)
        .bind(beta_deployment_id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(EnvironmentError::NotFound)?;
    let beta = DeploymentRecord::from_row(&beta_row)?;
    let beta_identity =
        verify_beta_deployment_candidate_identity_in_tx(&mut tx, project_id, &beta).await?;
    let beta_env =
        load_environment_row_in_tx(&mut tx, project_id, beta.environment_id, false).await?;
    let beta_destination_bound = deployment_dispatch_bound_in_tx(&mut tx, &beta_env, &beta).await?;
    // Latest stable beta snapshot across the project: a succeeded deployment that was requested
    // while the environment was actually beta (not a reclassified custom environment), is still
    // that beta environment's confirmed current snapshot and targets its currently configured
    // provider destination.
    let latest_beta_sql = "SELECT d.id FROM environment_deployments d JOIN environments e ON e.id = d.environment_id \
         WHERE d.project_id = $1 AND e.kind = 'beta' AND d.status = 'succeeded' \
           AND d.snapshot->>'environment_kind' = 'beta' \
           AND e.current_deployment_id = d.id \
         ORDER BY COALESCE((SELECT max(ev.id) FROM environment_deployment_events ev \
                            WHERE ev.deployment_id = d.id AND ev.event_type = 'status_changed' \
                              AND ev.to_status = 'succeeded'), 0) DESC, \
                  COALESCE(d.finished_at, d.updated_at, d.created_at) DESC, d.id DESC LIMIT 1";
    let latest_beta_id: Option<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(latest_beta_sql))
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let is_latest = latest_beta_id == Some(beta.id)
        && beta_env.kind == CoreKind::Beta
        && beta_destination_bound;
    // Production approval is human-session-only: PATs, worker/agent tokens and any automated
    // actor can never satisfy the approval guard even when holding `environment:approve`.
    let approver_is_human = matches!(
        principal.kind,
        atrium_contracts::auth::PrincipalKind::Session
    );
    let approver_role_is_manager = if crate::authz::AccessPolicy::is_global_admin(actor.global_role)
    {
        true
    } else {
        let role: Option<String> = sqlx::query_scalar(
            "SELECT role FROM project_memberships WHERE project_id = $1 AND account_id = $2",
        )
        .bind(project_id)
        .bind(actor.account_id)
        .fetch_optional(tx.as_mut())
        .await?;
        role.as_deref() == Some("manager")
    };
    let approver_authorized = approver_is_human && approver_role_is_manager;
    let required_approvals = environment.required_approvals;
    let reason_text = request.reason.trim().to_owned();
    let approval_input = ProductionDeployInput {
        kind: environment.kind,
        policy: environment.deploy_policy,
        protected: environment.protected,
        status: environment.status,
        approver_is_human,
        approver_authorized,
        reason: &request.reason,
        target_beta_status: beta.status,
        target_is_latest_stable_beta: is_latest,
        target_commit_sha: &beta.commit_sha,
        active_deployment: false,
    };
    let version_tag = beta
        .version_tag
        .clone()
        .or_else(|| Some(format!("production-{}", &beta.commit_sha[..12])));
    let explicit_idempotency_key = header_idempotency_key(headers);
    // The default production replay identity is bound to the exact immutable beta snapshot
    // (`beta_deployment_id`), not just its commit/tag pair: two distinct beta deployments may
    // legitimately share a commit and version tag and must never collide or replay each other.
    let base_idempotency_key = explicit_idempotency_key.clone().unwrap_or_else(|| {
        deployment_idempotency_key(
            &environment.id.to_string(),
            CoreSourceType::Tag,
            &beta.commit_sha,
            Some(&format!(
                "beta:{}:{}",
                beta.id,
                version_tag.as_deref().unwrap_or("")
            )),
        )
    });
    let mut idempotency_key = base_idempotency_key.clone();

    // Idempotent replay is checked before the pending/finalization guards so a client retry while
    // the approved deployment is active (or after the beta snapshot is superseded) returns the
    // durable deployment instead of failing on `ConcurrentDeploymentActive`/stale-target guards.
    // It is only honoured for an authorized human approver.
    if approver_authorized {
        if let Some(existing) = production_deployment_replay_in_tx(
            &mut tx,
            environment.id,
            beta.id,
            &base_idempotency_key,
            explicit_idempotency_key.is_some(),
        )
        .await?
        {
            if !production_replay_matches(&existing, &beta, version_tag.as_deref()) {
                return Err(EnvironmentError::IdempotencyConflict);
            }
            let pending_approval_request = existing.status == CoreDeploymentStatus::Queued
                && existing
                    .snapshot
                    .get("approval_pending")
                    .and_then(Value::as_bool)
                    == Some(true);
            if pending_approval_request {
                match explicit_idempotency_key.as_deref() {
                    Some(_)
                        if existing.requested_by == Some(actor.account_id)
                            || existing.approved_by == Some(actor.account_id) =>
                    {
                        tx.commit().await?;
                        return Ok((existing.to_view()?, true));
                    }
                    Some(_) => return Err(EnvironmentError::IdempotencyConflict),
                    // Without an explicit key the request may be another distinct approver joining
                    // the pending request, or a duplicate approval attempt that must be rejected.
                    None => {}
                }
            } else {
                let retryable_terminal = explicit_idempotency_key.is_none()
                    && matches!(
                        existing.status,
                        CoreDeploymentStatus::Cancelled
                            | CoreDeploymentStatus::Failed
                            | CoreDeploymentStatus::RolledBack
                    );
                if retryable_terminal {
                    // A cancelled/failed/rolled-back approval request must not block a fresh
                    // approval for the same stable beta snapshot. Explicit Idempotency-Key callers
                    // keep strict replay semantics.
                    idempotency_key = format!("{base_idempotency_key}:fresh:{}", Uuid::now_v7());
                } else {
                    tx.commit().await?;
                    return Ok((existing.to_view()?, true));
                }
            }
        }
        // A second distinct approver's explicit retry key lives on their durable approval row
        // (the deployment row keeps the first request's key). Replaying it must return the same
        // deployment even after the threshold was reached and the provider was dispatched.
        if let Some(approval_key) = explicit_idempotency_key.as_deref()
            && let Some(replay_deployment_id) = production_approval_replay_in_tx(
                &mut tx,
                project_id,
                environment.id,
                actor.account_id,
                approval_key,
            )
            .await?
        {
            let existing = load_deployment_row_in_tx(
                &mut tx,
                project_id,
                environment.id,
                replay_deployment_id,
                true,
            )
            .await?;
            if !production_replay_matches(&existing, &beta, version_tag.as_deref()) {
                return Err(EnvironmentError::IdempotencyConflict);
            }
            tx.commit().await?;
            return Ok((existing.to_view()?, true));
        }
    }

    // Replay was resolved above, so a non-replay request must still satisfy the destination
    // revision frozen by the confirmation dialog. A successful deployment bumps the environment
    // revision, so checking this before replay would turn a genuine retry carrying the original
    // frozen revision into a false revision conflict.
    if expected_revision_mismatch(request.expected_revision, environment.revision) {
        return Err(EnvironmentError::RevisionConflict {
            current: environment.revision,
        });
    }

    // Continue an existing queued multi-approval request for the exact same beta snapshot.
    let pending_sql = format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
         WHERE project_id = $1 AND environment_id = $2 AND status = 'queued' \
           AND source_type = 'tag' AND snapshot->>'approval_pending' = 'true' \
           AND snapshot->>'beta_deployment_id' = $3 \
         ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE"
    );
    let pending_row = sqlx::query(sqlx::AssertSqlSafe(pending_sql))
        .bind(project_id)
        .bind(environment.id)
        .bind(beta.id.to_string())
        .fetch_optional(tx.as_mut())
        .await?;
    if let Some(pending_row) = pending_row {
        evaluate_production_deploy(&approval_input).map_err(EnvironmentError::Rule)?;
        let mut deployment = DeploymentRecord::from_row(&pending_row)?;
        if !frozen_production_target_matches(&deployment, &beta) {
            tx.rollback().await?;
            return Err(EnvironmentError::Conflict(
                "Pending production approval target no longer matches its frozen beta snapshot; cancel the pending request and start a new approval.".to_owned(),
            ));
        }
        let pending_revision = deployment
            .snapshot
            .get("environment_revision")
            .and_then(Value::as_u64);
        let pending_required = deployment
            .snapshot
            .get("required_approvals")
            .and_then(Value::as_u64);
        if pending_revision != Some(environment.revision)
            || pending_required != Some(u64::from(required_approvals))
        {
            tx.rollback().await?;
            return Err(EnvironmentError::Conflict(
                "Environment configuration changed while production approval was pending; cancel the pending request and start a new approval.".to_owned(),
            ));
        }
        let already_approved =
            production_approver_recorded_in_tx(&mut tx, deployment.id, actor.account_id).await?;
        let existing_count = production_approval_count_in_tx(&mut tx, deployment.id).await?;
        let next_count = existing_count.saturating_add(1);
        let progress = evaluate_production_approval_threshold(
            required_approvals,
            next_count,
            already_approved,
        )
        .map_err(EnvironmentError::Rule)?;
        record_production_approval_in_tx(
            &mut tx,
            project_id,
            environment.id,
            deployment.id,
            actor.account_id,
            &reason_text,
            explicit_idempotency_key.as_deref(),
            now,
        )
        .await?;
        insert_deployment_timeline_in_tx(
            &mut tx,
            &deployment,
            "approval_recorded",
            None,
            None,
            QueueActor::User(actor.account_id),
            json!({
                "approver_id": actor.account_id,
                "approvals_collected": next_count,
                "approvals_required": required_approvals,
                "reason": reason_text,
            }),
            now,
        )
        .await?;
        record_environment_audit_in_tx(
            &mut tx,
            project_id,
            "environment.production_approval_recorded",
            "environment_deployment",
            deployment.id,
            QueueActor::User(actor.account_id),
            json!({
                "environment_id": environment.id,
                "beta_deployment_id": beta.id,
                "approver_id": actor.account_id,
                "approvals_collected": next_count,
                "approvals_required": required_approvals,
                "reason": reason_text,
            }),
        )
        .await?;
        match progress {
            ProductionApprovalProgress::AwaitingApproval { .. } => {
                update_production_approval_snapshot_in_tx(
                    &mut tx,
                    &mut deployment,
                    true,
                    next_count,
                    required_approvals,
                    actor.account_id,
                    now,
                )
                .await?;
                tx.commit().await?;
                return Ok((deployment.to_view()?, false));
            }
            ProductionApprovalProgress::ThresholdReached => {
                update_production_approval_snapshot_in_tx(
                    &mut tx,
                    &mut deployment,
                    false,
                    next_count,
                    required_approvals,
                    actor.account_id,
                    now,
                )
                .await?;
                record_environment_audit_in_tx(
                    &mut tx,
                    project_id,
                    "environment.production_approved",
                    "environment_deployment",
                    deployment.id,
                    QueueActor::User(actor.account_id),
                    json!({
                        "environment_id": environment.id,
                        "beta_deployment_id": beta.id,
                        "commit_sha": beta.commit_sha,
                        "version_tag": deployment.version_tag,
                        "approvals_collected": next_count,
                        "approvals_required": required_approvals,
                        "approved_by": actor.account_id,
                        "reason": reason_text,
                    }),
                )
                .await?;
                let slug = project_slug(state, project_id).await?;
                let dispatched = dispatch_queued_deployment_in_tx(
                    &mut tx,
                    state.pool(),
                    state.environment_providers(),
                    &environment,
                    &slug,
                    &deployment,
                    QueueActor::User(actor.account_id),
                    now,
                )
                .await?;
                tx.commit().await?;
                return Ok((dispatched.to_view()?, false));
            }
        }
    }

    let active = current_active_deployment_count(&mut tx, environment.id, None).await?;
    evaluate_production_deploy(&ProductionDeployInput {
        active_deployment: active,
        ..approval_input
    })
    .map_err(EnvironmentError::Rule)?;
    evaluate_production_approval_threshold(required_approvals, 1, false)
        .map_err(EnvironmentError::Rule)?;
    let approval_pending = required_approvals > 1;
    let snapshot = json!({
        "environment_id": environment.id.to_string(),
        "commit_sha": beta.commit_sha,
        "source_type": "tag",
        "source_ref": format!("beta:{}", beta.id),
        "version_tag": version_tag,
        "beta_deployment_id": beta.id.to_string(),
        "beta_environment_id": beta.environment_id.to_string(),
        "beta_commit_sha": beta.commit_sha,
        "beta_version_tag": beta.version_tag,
        "beta_confirmed_commit_sha": beta.confirmed_commit_sha,
        "beta_status": beta.status.as_str(),
        "manifest": beta.snapshot.get("manifest").cloned().unwrap_or(Value::Null),
        "candidate_digest": beta.snapshot.get("candidate_digest").cloned().unwrap_or(Value::Null),
        "candidate_identity": {
            "composed_commit_sha": &beta_identity.head_commit,
            "tree_sha": &beta_identity.tree_sha,
            "artifact_digest": &beta_identity.artifact_digest,
            "request_digest": &beta_identity.request_digest,
            "source_commits": &beta_identity.source_commits,
            "base_commit": &beta_identity.base_commit,
            "verified_ancestors": &beta_identity.verified_ancestors,
        },
        "artifact_digest": &beta_identity.artifact_digest,
        "composition_tree_sha": &beta_identity.tree_sha,
        "candidate_id": beta.candidate_id.map(|id| id.to_string()),
        "approval_pending": approval_pending,
        "required_approvals": required_approvals,
        "approval_count": 1,
        "approval": {
            "approved_by": actor.account_id.to_string(),
            "reason": reason_text,
            "confirmed": request.confirmed,
        },
        "environment_revision": environment.revision,
    });
    let slug = project_slug(state, project_id).await?;
    let (mut deployment, replayed) = insert_deployment_request_in_tx(
        &mut tx,
        &environment,
        Uuid::now_v7(),
        beta.candidate_id,
        None,
        CoreSourceType::Tag,
        Some(&format!("beta:{}", beta.id)),
        &beta.commit_sha,
        version_tag.as_deref(),
        Some(actor.account_id),
        Some(actor.account_id),
        Some(reason_text.as_str()),
        &idempotency_key,
        snapshot,
        QueueActor::User(actor.account_id),
        now,
    )
    .await?;
    if replayed {
        tx.commit().await?;
        return Ok((deployment.to_view()?, true));
    }
    record_production_approval_in_tx(
        &mut tx,
        project_id,
        environment.id,
        deployment.id,
        actor.account_id,
        &reason_text,
        explicit_idempotency_key.as_deref(),
        now,
    )
    .await?;
    insert_deployment_timeline_in_tx(
        &mut tx,
        &deployment,
        "approval_recorded",
        None,
        None,
        QueueActor::User(actor.account_id),
        json!({
            "approver_id": actor.account_id,
            "approvals_collected": 1,
            "approvals_required": required_approvals,
            "reason": reason_text,
        }),
        now,
    )
    .await?;
    record_environment_audit_in_tx(
        &mut tx,
        project_id,
        "environment.production_approval_recorded",
        "environment_deployment",
        deployment.id,
        QueueActor::User(actor.account_id),
        json!({
            "environment_id": environment.id,
            "beta_deployment_id": beta.id,
            "approver_id": actor.account_id,
            "approvals_collected": 1,
            "approvals_required": required_approvals,
            "reason": reason_text,
        }),
    )
    .await?;
    match evaluate_production_approval_threshold(required_approvals, 1, false)
        .map_err(EnvironmentError::Rule)?
    {
        ProductionApprovalProgress::AwaitingApproval { .. } => {
            tx.commit().await?;
            return Ok((deployment.to_view()?, false));
        }
        ProductionApprovalProgress::ThresholdReached => {}
    }
    record_environment_audit_in_tx(
        &mut tx,
        project_id,
        "environment.production_approved",
        "environment_deployment",
        deployment.id,
        QueueActor::User(actor.account_id),
        json!({
            "environment_id": environment.id,
            "beta_deployment_id": beta.id,
            "commit_sha": beta.commit_sha,
            "version_tag": deployment.version_tag,
            "approvals_collected": 1,
            "approvals_required": required_approvals,
            "approved_by": actor.account_id,
            "reason": reason_text,
        }),
    )
    .await?;
    deployment = dispatch_queued_deployment_in_tx(
        &mut tx,
        state.pool(),
        state.environment_providers(),
        &environment,
        &slug,
        &deployment,
        QueueActor::User(actor.account_id),
        now,
    )
    .await?;
    tx.commit().await?;
    Ok((deployment.to_view()?, false))
}

/// Production page projection: latest stable beta snapshot, current production deployment and
/// previous succeeded deployment for rollback.
///
/// # Errors
///
/// Returns not-found for missing environment.
#[allow(clippy::too_many_lines)]
pub async fn production_target(
    state: &crate::AppState,
    project_id: Uuid,
    environment_id: Uuid,
) -> Result<ProductionTargetView, EnvironmentError> {
    let environment = load_environment_row(state.pool(), project_id, environment_id).await?;
    let latest_beta_sql = format!(
        "SELECT {} FROM environment_deployments d JOIN environments e ON e.id = d.environment_id \
         WHERE d.project_id = $1 AND e.kind = 'beta' AND d.status = 'succeeded' \
           AND d.snapshot->>'environment_kind' = 'beta' \
           AND e.current_deployment_id = d.id \
         ORDER BY COALESCE((SELECT max(ev.id) FROM environment_deployment_events ev \
                            WHERE ev.deployment_id = d.id AND ev.event_type = 'status_changed' \
                              AND ev.to_status = 'succeeded'), 0) DESC, \
                  COALESCE(d.finished_at, d.updated_at, d.created_at) DESC, d.id DESC LIMIT 1",
        DEPLOYMENT_COLUMNS
            .split(", ")
            .map(|column| format!("d.{column}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let latest_beta_record = sqlx::query(sqlx::AssertSqlSafe(latest_beta_sql))
        .bind(project_id)
        .fetch_optional(state.pool())
        .await?
        .as_ref()
        .map(DeploymentRecord::from_row)
        .transpose()?;
    let latest_beta = match latest_beta_record {
        Some(record) => {
            let beta_env =
                load_environment_row(state.pool(), project_id, record.environment_id).await?;
            if deployment_dispatch_bound_in_pool(state.pool(), &beta_env, &record).await? {
                Some(record.to_view()?)
            } else {
                None
            }
        }
        None => None,
    };
    let current = match environment.current_deployment_id {
        Some(id) => {
            let row = sqlx::query(sqlx::AssertSqlSafe(format!(
                "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments WHERE project_id = $1 AND id = $2"
            )))
            .bind(project_id)
            .bind(id)
            .fetch_optional(state.pool())
            .await?;
            let record = row.as_ref().map(DeploymentRecord::from_row).transpose()?;
            match record {
                Some(record)
                    if (environment.kind != CoreKind::Production
                        || record
                            .snapshot
                            .get("environment_kind")
                            .and_then(Value::as_str)
                            == Some("production"))
                        && deployment_dispatch_bound_in_pool(
                            state.pool(),
                            &environment,
                            &record,
                        )
                        .await? =>
                {
                    Some(record.to_view()?)
                }
                _ => None,
            }
        }
        None => None,
    };
    // Production rollback history may only offer deployments that were originally created for
    // production (not beta/custom snapshots laundered through a kind change).
    let production_provenance = if environment.kind == CoreKind::Production {
        " AND snapshot->>'environment_kind' = 'production'"
    } else {
        ""
    };
    let previous_sql = format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
         WHERE project_id = $1 AND environment_id = $2 AND status = 'succeeded' \
         AND ($3::uuid IS NULL OR id <> $3){production_provenance} \
         ORDER BY COALESCE(finished_at, updated_at) DESC, id DESC"
    );
    let previous_rows = sqlx::query(sqlx::AssertSqlSafe(previous_sql))
        .bind(project_id)
        .bind(environment_id)
        .bind(environment.current_deployment_id)
        .fetch_all(state.pool())
        .await?;
    // Rollback choices are bound to the currently configured provider destination: succeeded
    // deployments confirmed for a previous destination are excluded from the rollback history.
    let mut previous = None;
    for row in previous_rows {
        let record = DeploymentRecord::from_row(&row)?;
        if deployment_dispatch_bound_in_pool(state.pool(), &environment, &record).await? {
            previous = Some(record.to_view()?);
            break;
        }
    }
    Ok(ProductionTargetView {
        environment_id: EnvironmentId::from_uuid(environment_id),
        project_id: ProjectId::from_uuid(project_id),
        latest_stable_beta: latest_beta,
        current_deployment: current,
        previous_succeeded_deployment: previous,
        requires_approval: environment.kind == CoreKind::Production
            && environment.deploy_policy == CorePolicy::Approval,
    })
}

#[derive(Debug, Clone)]
struct VerifiedCandidateIdentity {
    head_commit: String,
    tree_sha: String,
    artifact_digest: String,
    request_digest: String,
    source_commits: Vec<String>,
    base_commit: String,
    verified_ancestors: Vec<String>,
}

#[derive(Debug, Clone)]
struct CandidateTaskAttribution {
    merge_commit: String,
    head_commit: String,
}

#[derive(Debug, Clone)]
struct CandidateAttribution {
    digest: String,
    head_commit: String,
    tree_sha: String,
    artifact_digest: String,
    base_commit: String,
    verified_ancestors: BTreeSet<String>,
    tasks: BTreeMap<Uuid, CandidateTaskAttribution>,
}

fn manifest_verified_ancestry(manifest: &Value) -> Option<(String, BTreeSet<String>)> {
    let base_commit = manifest
        .get("base_commit")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| rules::is_full_commit_sha(value))?;
    let collect = |value: Option<&Value>| -> Option<BTreeSet<String>> {
        let mut commits = BTreeSet::new();
        for item in value?.as_array()? {
            let commit = item
                .as_str()
                .map(|raw| raw.trim().to_ascii_lowercase())
                .filter(|raw| rules::is_full_commit_sha(raw))?;
            if !commits.insert(commit) {
                return None;
            }
        }
        Some(commits)
    };
    let top_level = collect(manifest.get("verified_ancestors"))?;
    let verification = manifest.get("verification")?;
    let verification_base = verification
        .get("base_commit")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_ascii_lowercase())?;
    let verification_ancestors = collect(verification.get("verified_ancestors"))?;
    if verification_base != base_commit
        || verification_ancestors != top_level
        || !top_level.contains(&base_commit)
    {
        return None;
    }
    Some((base_commit, top_level))
}

fn direct_deployment_attributes_task(
    deployment: &DeploymentRecord,
    merged_commits: &BTreeSet<String>,
    history: &[rules::CandidateHistoryEntry],
) -> bool {
    // Candidate deployments are attributed exclusively through their frozen manifest and
    // provider-verified ancestry; a tampered candidate commit must never attribute an unrelated
    // task through the direct commit path.
    if deployment.candidate_id.is_some() || deployment.source_type == CoreSourceType::Candidate {
        return false;
    }
    let commit = deployment.commit_sha.trim().to_ascii_lowercase();
    if !rules::is_full_commit_sha(&commit) {
        return false;
    }
    merged_commits
        .iter()
        .any(|merged| commit_is_verified_ancestor(merged, &commit, history))
}

fn snapshot_manifest_includes_task(
    deployment: &DeploymentRecord,
    task_id: Uuid,
    merged_commits: &BTreeSet<String>,
) -> bool {
    let needle = task_id.to_string();
    let Some(manifest) = deployment.snapshot.get("manifest") else {
        return false;
    };
    let Some((_base, ancestors)) = manifest_verified_ancestry(manifest) else {
        return false;
    };
    let head_matches = manifest
        .get("head_commit")
        .and_then(Value::as_str)
        .is_some_and(|head| head.trim().eq_ignore_ascii_case(&deployment.commit_sha));
    if !head_matches {
        return false;
    }
    manifest
        .get("tasks")
        .and_then(Value::as_array)
        .is_some_and(|tasks| {
            tasks.iter().any(|task| {
                let task_id_matches =
                    task.get("task_id").and_then(Value::as_str) == Some(needle.as_str());
                let merge_matches = task
                    .get("merge_commit")
                    .and_then(Value::as_str)
                    .map(|value| value.trim().to_ascii_lowercase())
                    .is_some_and(|value| merged_commits.contains(&value));
                let head_in_ancestry = task
                    .get("head_commit")
                    .and_then(Value::as_str)
                    .map(|value| value.trim().to_ascii_lowercase())
                    .is_some_and(|value| ancestors.contains(&value));
                task_id_matches && merge_matches && head_in_ancestry
            })
        })
}

fn candidate_deployment_attributes_task(
    deployment: &DeploymentRecord,
    candidates: &BTreeMap<Uuid, CandidateAttribution>,
    task_id: Uuid,
    merged_commits: &BTreeSet<String>,
) -> bool {
    let Some(candidate_id) = deployment.candidate_id else {
        return false;
    };
    let Some(candidate) = candidates.get(&candidate_id) else {
        return false;
    };
    let Some(task) = candidate.tasks.get(&task_id) else {
        return false;
    };
    if !merged_commits.contains(&task.merge_commit)
        || !candidate.verified_ancestors.contains(&task.head_commit)
    {
        return false;
    }
    // The deployment's actual confirmed commit must be the frozen candidate's head commit, and
    // its immutable snapshot manifest must match that candidate (digest/head/verified ancestry).
    if !deployment
        .commit_sha
        .trim()
        .eq_ignore_ascii_case(&candidate.head_commit)
    {
        return false;
    }
    let Some(manifest) = deployment.snapshot.get("manifest") else {
        return false;
    };
    let Some((manifest_base, manifest_ancestors)) = manifest_verified_ancestry(manifest) else {
        return false;
    };
    let head_matches = manifest
        .get("head_commit")
        .and_then(Value::as_str)
        .is_some_and(|head| head.trim().eq_ignore_ascii_case(&deployment.commit_sha));
    let digest_matches = manifest
        .get("digest")
        .and_then(Value::as_str)
        .is_some_and(|digest| digest == candidate.digest);
    let tree_matches = manifest
        .get("tree_sha")
        .and_then(Value::as_str)
        .is_some_and(|tree| tree.eq_ignore_ascii_case(&candidate.tree_sha));
    let artifact_matches = manifest
        .get("artifact_digest")
        .and_then(Value::as_str)
        .is_some_and(|digest| digest == candidate.artifact_digest);
    let needle = task_id.to_string();
    let task_matches = manifest
        .get("tasks")
        .and_then(Value::as_array)
        .is_some_and(|tasks| {
            tasks.iter().any(|entry| {
                entry.get("task_id").and_then(Value::as_str) == Some(needle.as_str())
                    && entry
                        .get("merge_commit")
                        .and_then(Value::as_str)
                        .is_some_and(|value| value.trim().eq_ignore_ascii_case(&task.merge_commit))
                    && entry
                        .get("head_commit")
                        .and_then(Value::as_str)
                        .is_some_and(|value| value.trim().eq_ignore_ascii_case(&task.head_commit))
            })
        });
    head_matches
        && digest_matches
        && tree_matches
        && artifact_matches
        && task_matches
        && manifest_base == candidate.base_commit
        && manifest_ancestors == candidate.verified_ancestors
}

fn deployment_includes_task(
    deployment_id: Uuid,
    deployments: &BTreeMap<Uuid, DeploymentRecord>,
    candidates: &BTreeMap<Uuid, CandidateAttribution>,
    task_id: Uuid,
    merged_commits: &BTreeSet<String>,
    history: &[rules::CandidateHistoryEntry],
    visited: &mut BTreeSet<Uuid>,
) -> bool {
    if !visited.insert(deployment_id) {
        return false;
    }
    let Some(deployment) = deployments.get(&deployment_id) else {
        return false;
    };
    if direct_deployment_attributes_task(deployment, merged_commits, history)
        || snapshot_manifest_includes_task(deployment, task_id, merged_commits)
        || candidate_deployment_attributes_task(deployment, candidates, task_id, merged_commits)
    {
        return true;
    }
    let snapshot_links = [
        deployment
            .snapshot
            .get("beta_deployment_id")
            .and_then(Value::as_str)
            .and_then(|raw| Uuid::parse_str(raw).ok()),
        deployment
            .snapshot
            .get("rollback_of_deployment_id")
            .and_then(Value::as_str)
            .and_then(|raw| Uuid::parse_str(raw).ok()),
        deployment.rollback_of_deployment_id,
    ];
    snapshot_links.into_iter().flatten().any(|linked_id| {
        deployment_includes_task(
            linked_id,
            deployments,
            candidates,
            task_id,
            merged_commits,
            history,
            visited,
        )
    })
}

fn task_deployment_entry(
    environment: &EnvironmentRecord,
    deployment: &DeploymentRecord,
    deployed: bool,
    is_current: bool,
) -> Result<TaskDeploymentView, EnvironmentError> {
    Ok(TaskDeploymentView {
        environment_id: EnvironmentId::from_uuid(environment.id),
        environment_name: environment.name.clone(),
        environment_kind: atrium_contracts::environments::EnvironmentKind::from_core(
            environment.kind,
        ),
        deployment_id: EnvironmentDeploymentId::from_uuid(deployment.id),
        status: DeploymentStatus::from_core(deployment.status),
        commit_sha: deployment.commit_sha.clone(),
        version_tag: deployment.version_tag.clone(),
        deployed,
        is_current,
        environment_url: environment.url.clone(),
        updated_at: ts(deployment.updated_at)?,
    })
}

async fn load_project_merged_history_entries(
    pool: &PgPool,
    project_id: Uuid,
) -> Result<Vec<rules::CandidateHistoryEntry>, EnvironmentError> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (r.task_id) r.task_id, r.id AS run_id, r.merge_commit, \
                r.base_commit, r.head_commit, \
                COALESCE(r.finished_at, r.updated_at, r.created_at) AS merged_at \
         FROM runs r JOIN tasks t ON t.id = r.task_id \
         WHERE t.project_id = $1 AND t.deleted_at IS NULL AND t.status = 'done' \
           AND r.merge_commit IS NOT NULL \
         ORDER BY r.task_id, r.created_at DESC, r.id DESC",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await?;
    let mut ordered = Vec::with_capacity(rows.len());
    for row in rows {
        let merge_commit = row
            .try_get::<String, _>("merge_commit")?
            .trim()
            .to_ascii_lowercase();
        if !rules::is_full_commit_sha(&merge_commit) {
            continue;
        }
        let task_id: Uuid = row.try_get("task_id")?;
        let run_id: Uuid = row.try_get("run_id")?;
        let merged_at: OffsetDateTime = row.try_get("merged_at")?;
        let entry = rules::CandidateHistoryEntry {
            task_id: task_id.to_string(),
            merge_commit,
            base_commit: normalized_commit_value(row.try_get("base_commit")?)
                .filter(|value| rules::is_full_commit_sha(value)),
            head_commit: normalized_commit_value(row.try_get("head_commit")?)
                .filter(|value| rules::is_full_commit_sha(value)),
        };
        ordered.push((merged_at, run_id, entry));
    }
    ordered.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
    Ok(ordered.into_iter().map(|(_, _, entry)| entry).collect())
}

/// Task deployment projection: which environments' **current snapshot** actually confirmed a
/// deployment including this task, plus checkout-sync needs-attention status. Superseded or
/// rolled-back deployments never report `deployed = true`; a checkout-sync needs-attention failure
/// forces `deployed = false` so a task can never be presented as deployed. Membership is bound to
/// verified commit ancestry from persisted merge evidence and provider-verified candidate ancestry.
///
/// # Errors
///
/// Returns not-found when the task does not exist.
#[allow(clippy::too_many_lines)]
pub async fn task_deployment_summary(
    state: &crate::AppState,
    task_id: Uuid,
) -> Result<TaskDeploymentSummaryView, EnvironmentError> {
    let task_row = sqlx::query(
        "SELECT id, project_id, status FROM tasks WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(task_id)
    .fetch_optional(state.pool())
    .await?
    .ok_or(EnvironmentError::NotFound)?;
    let project_id: Uuid = task_row.try_get("project_id")?;
    let status_raw: String = task_row.try_get("status")?;
    let task_status = match status_raw.as_str() {
        "backlog" => atrium_contracts::domain::TaskStatus::Backlog,
        "ready" => atrium_contracts::domain::TaskStatus::Ready,
        "running" => atrium_contracts::domain::TaskStatus::Running,
        "review" => atrium_contracts::domain::TaskStatus::Review,
        "done" => atrium_contracts::domain::TaskStatus::Done,
        "blocked" => atrium_contracts::domain::TaskStatus::Blocked,
        "cancelled" => atrium_contracts::domain::TaskStatus::Cancelled,
        _ => return Err(EnvironmentError::CorruptRow("task_status")),
    };
    let sync_row = sqlx::query(
        "SELECT status, last_error_message FROM checkout_sync_jobs \
         WHERE task_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(task_id)
    .fetch_optional(state.pool())
    .await?;
    let (checkout_sync_status, checkout_sync_message) = match sync_row {
        Some(row) => {
            let status: String = row.try_get("status")?;
            let message: Option<String> = row.try_get("last_error_message")?;
            (Some(status), message)
        }
        None => (None, None),
    };
    let checkout_sync_needs_attention = checkout_sync_status.as_deref() == Some("needs_attention");
    // Task attribution is bound to persisted merge evidence and verified commit ancestry: only
    // commits recorded on this task's runs and either matching or reachable as a verified ancestor
    // of the actual confirmed deployment commit may be presented as deployed for the task.
    let ancestry_history = load_project_merged_history_entries(state.pool(), project_id).await?;
    let task_merged_commits: BTreeSet<String> = if status_raw == "done" {
        ancestry_history
            .iter()
            .filter(|entry| entry.task_id == task_id.to_string())
            .map(|entry| entry.merge_commit.trim().to_ascii_lowercase())
            .filter(|value| rules::is_full_commit_sha(value))
            .collect()
    } else if status_raw == "blocked" {
        // A reviewed merge may be on alpha for testing before acceptance. Keep it
        // out of the accepted merge history used for candidate composition.
        sqlx::query_scalar::<_, String>(
            "SELECT a.build_commit FROM goal_acceptance_plans a
             JOIN runs r ON r.task_id=a.task_id AND r.merge_commit=a.build_commit
             WHERE a.task_id=$1 AND a.project_id=$2 AND a.accepted_at IS NULL
               AND a.requested_at IS NOT NULL AND r.status='succeeded' AND r.verify_exit_code=0
               AND (SELECT verdict FROM review_decisions WHERE task_id=a.task_id AND run_id=r.id
                    ORDER BY created_at DESC, id DESC LIMIT 1)='approve'",
        )
        .bind(task_id)
        .bind(project_id)
        .fetch_all(state.pool())
        .await?
        .into_iter()
        .filter(|value| rules::is_full_commit_sha(value))
        .map(|value| value.to_ascii_lowercase())
        .collect()
    } else {
        BTreeSet::new()
    };
    let deployment_sql = format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments \
         WHERE project_id = $1 ORDER BY created_at DESC, id DESC"
    );
    let deployment_rows = sqlx::query(sqlx::AssertSqlSafe(deployment_sql))
        .bind(project_id)
        .fetch_all(state.pool())
        .await?;
    let mut deployments_by_id = BTreeMap::new();
    for row in deployment_rows {
        let record = DeploymentRecord::from_row(&row)?;
        deployments_by_id.insert(record.id, record);
    }
    let candidate_rows = sqlx::query(
        "SELECT id, digest, composed_commit_sha, composition_tree_sha, artifact_digest, \
                manifest FROM environment_candidates WHERE project_id = $1",
    )
    .bind(project_id)
    .fetch_all(state.pool())
    .await?;
    let mut candidates_by_id: BTreeMap<Uuid, CandidateAttribution> = BTreeMap::new();
    for row in candidate_rows {
        let candidate_id: Uuid = row.try_get("id")?;
        let digest: String = row.try_get("digest")?;
        let manifest: Json<Value> = row.try_get("manifest")?;
        let head_commit: String = row
            .try_get::<Option<String>, _>("composed_commit_sha")?
            .or_else(|| {
                manifest
                    .0
                    .get("head_commit")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .map(|value| value.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let tree_sha = row
            .try_get::<Option<String>, _>("composition_tree_sha")?
            .or_else(|| {
                manifest
                    .0
                    .get("tree_sha")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .map(|value| value.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let artifact_digest = row
            .try_get::<Option<String>, _>("artifact_digest")?
            .or_else(|| {
                manifest
                    .0
                    .get("artifact_digest")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        let Some((base_commit, verified_ancestors)) = manifest_verified_ancestry(&manifest.0)
        else {
            continue;
        };
        let mut tasks = BTreeMap::new();
        if let Some(entries) = manifest.0.get("tasks").and_then(Value::as_array) {
            for entry in entries {
                let Some(task_id) = entry
                    .get("task_id")
                    .and_then(Value::as_str)
                    .and_then(|value| Uuid::parse_str(value).ok())
                else {
                    continue;
                };
                let Some(merge_commit) = entry
                    .get("merge_commit")
                    .and_then(Value::as_str)
                    .map(|value| value.trim().to_ascii_lowercase())
                    .filter(|value| rules::is_full_commit_sha(value))
                else {
                    continue;
                };
                let Some(task_head_commit) = entry
                    .get("head_commit")
                    .and_then(Value::as_str)
                    .map(|value| value.trim().to_ascii_lowercase())
                    .filter(|value| rules::is_full_commit_sha(value))
                else {
                    continue;
                };
                tasks.insert(
                    task_id,
                    CandidateTaskAttribution {
                        merge_commit,
                        head_commit: task_head_commit,
                    },
                );
            }
        }
        candidates_by_id.insert(
            candidate_id,
            CandidateAttribution {
                digest,
                head_commit,
                tree_sha,
                artifact_digest,
                base_commit,
                verified_ancestors,
                tasks,
            },
        );
    }
    let env_sql = format!(
        "SELECT {ENV_COLUMNS} FROM environments \
         WHERE project_id = $1 ORDER BY sort_order ASC, id ASC"
    );
    let env_rows = sqlx::query(sqlx::AssertSqlSafe(env_sql))
        .bind(project_id)
        .fetch_all(state.pool())
        .await?;
    let mut deployments = Vec::with_capacity(env_rows.len());
    for row in env_rows {
        let environment = EnvironmentRecord::from_row(&row)?;
        if status_raw == "blocked"
            && (environment.protected
                || !matches!(environment.kind, CoreKind::Alpha | CoreKind::Custom))
        {
            continue;
        }
        let current_id = environment.current_deployment_id;
        if crate::environments::provider::push::enabled(&environment.provider_config) {
            if let Some(current) = current_id.and_then(|id| deployments_by_id.get(&id))
                && !task_merged_commits.is_empty()
                && push::is_current(state.pool(), &environment, current).await?
                && sqlx::query_scalar::<_, bool>(
                    "SELECT EXISTS(SELECT FROM push_included_commits($1)
                        WHERE task_id=$2 AND local_commit=ANY($3))",
                )
                .bind(current.id)
                .bind(task_id)
                .bind(task_merged_commits.iter().collect::<Vec<_>>())
                .fetch_one(state.pool())
                .await?
            {
                deployments.push(task_deployment_entry(
                    &environment,
                    current,
                    !checkout_sync_needs_attention,
                    true,
                )?);
            }
            continue;
        }
        if let Some(current_id) = current_id
            && let Some(current) = deployments_by_id.get(&current_id)
            && current.status == CoreDeploymentStatus::Succeeded
            && (status_raw != "blocked"
                || current
                    .confirmed_commit_sha
                    .as_deref()
                    .is_some_and(|sha| task_merged_commits.contains(&sha.to_ascii_lowercase())))
            && (environment.kind != CoreKind::Production
                || current
                    .snapshot
                    .get("environment_kind")
                    .and_then(Value::as_str)
                    == Some("production"))
            && deployment_dispatch_bound_in_pool(state.pool(), &environment, current).await?
            && deployment_includes_task(
                current_id,
                &deployments_by_id,
                &candidates_by_id,
                task_id,
                &task_merged_commits,
                &ancestry_history,
                &mut BTreeSet::new(),
            )
        {
            deployments.push(task_deployment_entry(
                &environment,
                current,
                !checkout_sync_needs_attention,
                true,
            )?);
            continue;
        }
        // No current confirmed snapshot includes this task: show the newest relevant in-flight or
        // terminal (failed/cancelled/rolled_back) deployment, never a superseded succeeded one.
        let mut related: Vec<&DeploymentRecord> = deployments_by_id
            .values()
            .filter(|deployment| {
                deployment.environment_id == environment.id
                    && deployment_includes_task(
                        deployment.id,
                        &deployments_by_id,
                        &candidates_by_id,
                        task_id,
                        &task_merged_commits,
                        &ancestry_history,
                        &mut BTreeSet::new(),
                    )
            })
            .collect();
        related.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then_with(|| right.id.cmp(&left.id))
        });
        if let Some(deployment) = related
            .into_iter()
            .find(|deployment| deployment.status != CoreDeploymentStatus::Succeeded)
        {
            deployments.push(task_deployment_entry(
                &environment,
                deployment,
                false,
                false,
            )?);
        }
    }
    let deployed = deployments.iter().any(|item| item.deployed);
    Ok(TaskDeploymentSummaryView {
        push_observations: push::for_task(state.pool(), project_id, task_id).await?,
        task_id: TaskId::from_uuid(task_id),
        project_id: ProjectId::from_uuid(project_id),
        task_status,
        deployed,
        deployments,
        checkout_sync_needs_attention,
        checkout_sync_message: checkout_sync_message.map(|message| safe_error_text(&message)),
        checkout_sync_status,
    })
}

#[allow(clippy::too_many_arguments)]
async fn insert_pending_alpha_deployment_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    task_id: Option<Uuid>,
    source_ref: &str,
    commit: &str,
    idempotency_key: &str,
    snapshot: Value,
    now: OffsetDateTime,
) -> Result<bool, EnvironmentError> {
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO environment_pending_alpha_deployments \
            (id, project_id, environment_id, task_id, source_ref, commit_sha, idempotency_key, \
             snapshot, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
         ON CONFLICT (environment_id, commit_sha) DO NOTHING \
         RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(environment.project_id)
    .bind(environment.id)
    .bind(task_id)
    .bind(source_ref)
    .bind(commit)
    .bind(idempotency_key)
    .bind(Json(snapshot))
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await?;
    Ok(inserted.is_some())
}

/// Returns true when an alpha automatic deployment may target `branch`: the branch must be the
/// project's non-protected default branch and must match the environment's configured target
/// branch (when one is set).
fn alpha_auto_deploy_branch_matches(
    default_branch: &str,
    environment: &EnvironmentRecord,
    branch: &str,
) -> bool {
    let default_branch = default_branch.trim();
    let branch = branch.trim();
    if branch.is_empty()
        || branch != default_branch
        || rules::is_protected_branch(branch)
        || rules::validate_deploy_ref(CoreSourceType::Branch, branch).is_err()
    {
        return false;
    }
    match environment
        .target_branch
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(target) => target == branch,
        None => true,
    }
}

/// True only when the provider configuration cannot redirect an alpha auto deployment away from
/// the branch checkout sync actually confirmed. A Gitea Actions provider may carry an explicit
/// `ref`; it must name the exact synchronized branch (or `refs/heads/<branch>`), otherwise the
/// workflow dispatch would build/push another branch even though the deployment snapshot says
/// the default branch was synced.
fn alpha_provider_ref_matches(environment: &EnvironmentRecord, branch: &str) -> bool {
    let Some(provider) = environment
        .provider_config
        .get("provider")
        .and_then(Value::as_str)
        .and_then(canonical_provider_name)
    else {
        return false;
    };
    match provider {
        "gitea_actions" => environment
            .provider_config
            .get("ref")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_none_or(|configured| {
                configured.strip_prefix("refs/heads/").unwrap_or(configured) == branch
            }),
        "generic_webhook" | "fake" => true,
        _ => false,
    }
}

/// Dispatches deferred alpha auto-deployments one at a time once the environment is idle.
///
/// Distinct reviewed commits received while a deployment was active are retained in
/// `environment_pending_alpha_deployments` (FIFO) and each is dispatched at most once after the
/// previous deployment reaches a terminal status. Pending rows are bound to the synchronized
/// default branch recorded in their snapshot; rows retained for another branch (for example after
/// an environment target-branch change) are discarded without provider dispatch.
async fn drain_pending_alpha_deployments_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    pool: &PgPool,
    registry: &EnvironmentProviderRegistry,
    project_id: Uuid,
    environment_id: Uuid,
    now: OffsetDateTime,
) -> Result<Vec<Uuid>, EnvironmentError> {
    let mut created = Vec::new();
    loop {
        let environment = load_environment_row_in_tx(tx, project_id, environment_id, true).await?;
        if environment.kind != CoreKind::Alpha
            || crate::environments::provider::push::enabled(&environment.provider_config)
            || environment.protected
            || environment.deploy_policy != CorePolicy::Auto
            || environment.status != CoreStatus::Active
        {
            return Ok(created);
        }
        if current_active_deployment_count(tx, environment.id, None).await? {
            return Ok(created);
        }
        let pending = sqlx::query(
            "SELECT id, task_id, source_ref, commit_sha, idempotency_key, snapshot \
             FROM environment_pending_alpha_deployments \
             WHERE project_id = $1 AND environment_id = $2 \
             ORDER BY queue_seq ASC, created_at ASC, id ASC LIMIT 1 FOR UPDATE",
        )
        .bind(project_id)
        .bind(environment_id)
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(row) = pending else {
            return Ok(created);
        };
        let pending_id: Uuid = row.try_get("id")?;
        let task_id: Option<Uuid> = row.try_get("task_id")?;
        let source_ref: Option<String> = row.try_get("source_ref")?;
        let commit: String = row.try_get("commit_sha")?;
        let idempotency_key: String = row.try_get("idempotency_key")?;
        let snapshot: Json<Value> = row.try_get("snapshot")?;
        let snapshot_branch = snapshot
            .0
            .get("source_ref")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_owned();
        // Isolate each deferred commit in a savepoint. A conflicting dispatch claim or a
        // recoverable SQL error for one pending commit must never roll back the caller's
        // confirmed terminal deployment state, provider handles, timeline or audit history, and
        // must not block older/newer pending commits from making progress.
        sqlx::query("SAVEPOINT atrium_alpha_pending")
            .execute(tx.as_mut())
            .await?;
        let outcome = process_pending_alpha_deployment_in_tx(
            tx,
            pool,
            registry,
            project_id,
            &environment,
            pending_id,
            task_id,
            source_ref.as_deref(),
            &snapshot_branch,
            &commit,
            &idempotency_key,
            &snapshot,
            now,
        )
        .await;
        match outcome {
            Ok(PendingAlphaOutcome::Continue(created_id)) => {
                sqlx::query("RELEASE SAVEPOINT atrium_alpha_pending")
                    .execute(tx.as_mut())
                    .await?;
                created.extend(created_id);
            }
            Ok(PendingAlphaOutcome::Stop(created_id)) => {
                sqlx::query("RELEASE SAVEPOINT atrium_alpha_pending")
                    .execute(tx.as_mut())
                    .await?;
                created.extend(created_id);
                return Ok(created);
            }
            Err(error) => {
                tracing::warn!(
                    environment_id = %environment.id,
                    commit_sha = %safe_error_text(&commit),
                    error = %safe_error_text(&error.to_string()),
                    "deferred alpha deployment failed; isolating failure"
                );
                sqlx::query("ROLLBACK TO SAVEPOINT atrium_alpha_pending")
                    .execute(tx.as_mut())
                    .await?;
                sqlx::query("RELEASE SAVEPOINT atrium_alpha_pending")
                    .execute(tx.as_mut())
                    .await?;
                match persist_alpha_auto_deploy_failure_isolated_in_tx(
                    tx,
                    &environment,
                    Some(pending_id),
                    task_id,
                    &snapshot_branch,
                    &commit,
                    &idempotency_key,
                    snapshot.0,
                    &error,
                    true,
                    now,
                )
                .await
                {
                    Ok(()) => {}
                    Err(persist_error) => {
                        tracing::warn!(
                            environment_id = %environment.id,
                            commit_sha = %safe_error_text(&commit),
                            error = %safe_error_text(&persist_error.to_string()),
                            "failed to record deferred alpha deployment failure; stopping drain"
                        );
                        return Ok(created);
                    }
                }
            }
        }
    }
}

enum PendingAlphaOutcome {
    Continue(Option<Uuid>),
    Stop(Option<Uuid>),
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn process_pending_alpha_deployment_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    pool: &PgPool,
    registry: &EnvironmentProviderRegistry,
    project_id: Uuid,
    environment: &EnvironmentRecord,
    pending_id: Uuid,
    task_id: Option<Uuid>,
    source_ref: Option<&str>,
    snapshot_branch: &str,
    commit: &str,
    idempotency_key: &str,
    snapshot: &Json<Value>,
    now: OffsetDateTime,
) -> Result<PendingAlphaOutcome, EnvironmentError> {
    let project_branch_row = sqlx::query(
        "SELECT default_branch, slug FROM projects WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await?
    .ok_or(EnvironmentError::NotFound)?;
    let default_branch: String = project_branch_row.try_get("default_branch")?;
    let project_slug: String = project_branch_row.try_get("slug")?;
    let column_branch = source_ref.map(str::trim).unwrap_or_default();
    let branch_matches = !snapshot_branch.is_empty()
        && column_branch == snapshot_branch
        && alpha_auto_deploy_branch_matches(&default_branch, environment, snapshot_branch);
    let provider_ref_matches =
        branch_matches && alpha_provider_ref_matches(environment, snapshot_branch);
    if !branch_matches || !provider_ref_matches {
        sqlx::query("DELETE FROM environment_pending_alpha_deployments WHERE id = $1")
            .bind(pending_id)
            .execute(tx.as_mut())
            .await?;
        record_environment_audit_in_tx(
            tx,
            project_id,
            "environment.alpha_auto_deploy_discarded",
            "environment",
            environment.id,
            QueueActor::System,
            json!({
                "environment_id": environment.id,
                "commit_sha": commit,
                "task_id": task_id,
                "pending_branch": snapshot_branch,
                "default_branch": default_branch,
                "reason": if branch_matches {
                    "provider_ref_mismatch"
                } else {
                    "branch_mismatch"
                },
            }),
        )
        .await?;
        return Ok(PendingAlphaOutcome::Continue(None));
    }
    let snapshot_run_id = snapshot
        .0
        .get("run_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .and_then(|value| Uuid::parse_str(value).ok());
    if !verified_reviewed_merge_in_tx(tx, project_id, task_id, snapshot_run_id, commit).await? {
        sqlx::query("DELETE FROM environment_pending_alpha_deployments WHERE id = $1")
            .bind(pending_id)
            .execute(tx.as_mut())
            .await?;
        record_environment_audit_in_tx(
            tx,
            project_id,
            "environment.alpha_auto_deploy_discarded",
            "environment",
            environment.id,
            QueueActor::System,
            json!({
                "environment_id": environment.id,
                "commit_sha": commit,
                "task_id": task_id,
                "pending_branch": snapshot_branch,
                "default_branch": default_branch,
                "reason": "review_evidence_missing",
            }),
        )
        .await?;
        return Ok(PendingAlphaOutcome::Continue(None));
    }
    sqlx::query("DELETE FROM environment_pending_alpha_deployments WHERE id = $1")
        .bind(pending_id)
        .execute(tx.as_mut())
        .await?;
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM environment_deployments \
         WHERE environment_id = $1 \
           AND (idempotency_key = $2 OR lower(commit_sha) = lower($3))",
    )
    .bind(environment.id)
    .bind(idempotency_key)
    .bind(commit)
    .fetch_optional(tx.as_mut())
    .await?;
    if existing.is_some() {
        return Ok(PendingAlphaOutcome::Continue(None));
    }
    let (deployment, replayed) = insert_and_dispatch_deployment_in_tx(
        tx,
        pool,
        registry,
        environment,
        &project_slug,
        Uuid::now_v7(),
        None,
        task_id,
        CoreSourceType::Commit,
        Some(snapshot_branch),
        commit,
        None,
        None,
        None,
        Some("Automatic alpha deployment after confirmed checkout sync."),
        idempotency_key,
        snapshot.0.clone(),
        QueueActor::System,
        now,
    )
    .await?;
    let created_id = if replayed {
        None
    } else {
        record_environment_audit_in_tx(
            tx,
            project_id,
            "environment.alpha_auto_deploy_triggered",
            "environment_deployment",
            deployment.id,
            QueueActor::System,
            json!({
                "environment_id": environment.id,
                "commit_sha": commit,
                "task_id": task_id,
                "synchronized_branch": snapshot_branch,
                "checkout_sync_confirmed": true,
                "reviewed_commit": true,
                "deferred": true,
            }),
        )
        .await?;
        Some(deployment.id)
    };
    if deployment.status.is_active() {
        Ok(PendingAlphaOutcome::Stop(created_id))
    } else {
        Ok(PendingAlphaOutcome::Continue(created_id))
    }
}

/// Auto-deploys alpha environments after a confirmed checkout sync for a reviewed merge commit.
///
/// Runs inside the sync completion transaction. Idempotent per environment/exact commit; never
/// creates duplicates and never touches production/beta environments. Distinct commits received
/// while another deployment is active are retained durably and dispatched after it finishes.
///
/// # Errors
///
/// Returns an error on persistence failure; callers may log and keep the sync completion.
#[allow(clippy::too_many_lines)]
pub async fn auto_deploy_alpha_after_checkout_sync_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    pool: &PgPool,
    registry: &EnvironmentProviderRegistry,
    project_id: Uuid,
    task_id: Option<Uuid>,
    run_id: Option<Uuid>,
    merge_commit: &str,
    synchronized_branch: &str,
    synchronized_ref: &str,
    now: OffsetDateTime,
) -> Result<Vec<Uuid>, EnvironmentError> {
    let commit = merge_commit.trim().to_ascii_lowercase();
    if !rules::is_full_commit_sha(&commit) {
        return Ok(Vec::new());
    }
    let sync_branch = synchronized_branch.trim();
    let expected_sync_ref = format!("refs/heads/{sync_branch}");
    if sync_branch.is_empty() || synchronized_ref.trim() != expected_sync_ref {
        return Ok(Vec::new());
    }
    // Automatic alpha deployment requires the exact reviewed merge evidence for the task/run that
    // checkout sync confirmed. Missing, rejected, unverified or mismatched evidence never triggers
    // an immediate or deferred deployment.
    let (Some(reviewed_task_id), Some(reviewed_run_id)) = (task_id, run_id) else {
        return Ok(Vec::new());
    };
    if !verified_reviewed_merge_in_tx(
        tx,
        project_id,
        Some(reviewed_task_id),
        Some(reviewed_run_id),
        &commit,
    )
    .await?
    {
        return Ok(Vec::new());
    }
    let attributed_task_id = Some(reviewed_task_id);
    let project_row = sqlx::query(
        "SELECT default_branch, slug FROM projects WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(project_row) = project_row else {
        return Ok(Vec::new());
    };
    let default_branch: String = project_row.try_get("default_branch")?;
    let default_branch = default_branch.trim().to_owned();
    let project_slug: String = project_row.try_get("slug")?;
    // Bind the automatic deployment to the branch that checkout sync actually confirmed pushing:
    // it must equal the project's non-protected default branch and must be a verified head ref.
    if sync_branch != default_branch
        || rules::is_protected_branch(&default_branch)
        || rules::validate_deploy_ref(CoreSourceType::Branch, &default_branch).is_err()
    {
        return Ok(Vec::new());
    }
    let env_sql = format!(
        "SELECT {ENV_COLUMNS} FROM environments \
         WHERE project_id = $1 AND kind = 'alpha' AND status = 'active' AND NOT protected \
           AND NOT (provider_config ? 'observe_push') \
         ORDER BY sort_order ASC, id ASC FOR UPDATE"
    );
    let env_rows = sqlx::query(sqlx::AssertSqlSafe(env_sql))
        .bind(project_id)
        .fetch_all(tx.as_mut())
        .await?;
    let mut created = Vec::new();
    for row in env_rows {
        let environment = EnvironmentRecord::from_row(&row)?;
        let idempotency_key = deployment_idempotency_key(
            &environment.id.to_string(),
            CoreSourceType::Commit,
            &commit,
            None,
        );
        let snapshot = json!({
            "environment_id": environment.id.to_string(),
            "commit_sha": commit,
            "source_type": "commit",
            "source_ref": sync_branch,
            "task_id": attributed_task_id.map(|id| id.to_string()),
            "run_id": reviewed_run_id.to_string(),
            "reviewed": true,
            "on_default_branch": true,
            "synchronized_branch": sync_branch,
            "synchronized_ref": expected_sync_ref.as_str(),
            "checkout_sync_confirmed": true,
        });
        // Isolate each environment's auto-deploy work in a savepoint so a failure on a later
        // environment (for example an idempotency conflict) never rolls back deployments,
        // provider handles or audit history already persisted for earlier environments.
        sqlx::query("SAVEPOINT atrium_alpha_auto_env")
            .execute(tx.as_mut())
            .await?;
        let outcome = process_alpha_auto_deploy_for_environment_in_tx(
            tx,
            pool,
            registry,
            project_id,
            &environment,
            &default_branch,
            sync_branch,
            &commit,
            attributed_task_id,
            &project_slug,
            &idempotency_key,
            snapshot.clone(),
            now,
        )
        .await;
        match outcome {
            Ok(environment_created) => {
                sqlx::query("RELEASE SAVEPOINT atrium_alpha_auto_env")
                    .execute(tx.as_mut())
                    .await?;
                created.extend(environment_created);
            }
            Err(error) => {
                tracing::warn!(
                    environment_id = %environment.id,
                    error = %safe_error_text(&error.to_string()),
                    "alpha automatic deployment failed for environment"
                );
                sqlx::query("ROLLBACK TO SAVEPOINT atrium_alpha_auto_env")
                    .execute(tx.as_mut())
                    .await?;
                sqlx::query("RELEASE SAVEPOINT atrium_alpha_auto_env")
                    .execute(tx.as_mut())
                    .await?;
                // A recoverable SQL failure inside the isolated savepoint must not roll back the
                // whole checkout sync or erase deployments already persisted for earlier alpha
                // environments. Record the failed environment in its own savepoint, and if even
                // that fails (for example the database became unavailable) keep the confirmed
                // sync and earlier environment state intact.
                if let Err(persist_error) = persist_alpha_auto_deploy_failure_isolated_in_tx(
                    tx,
                    &environment,
                    None,
                    attributed_task_id,
                    sync_branch,
                    &commit,
                    &idempotency_key,
                    snapshot,
                    &error,
                    false,
                    now,
                )
                .await
                {
                    tracing::warn!(
                        environment_id = %environment.id,
                        error = %safe_error_text(&persist_error.to_string()),
                        "failed to record alpha automatic deployment failure"
                    );
                }
            }
        }
    }
    Ok(created)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn process_alpha_auto_deploy_for_environment_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    pool: &PgPool,
    registry: &EnvironmentProviderRegistry,
    project_id: Uuid,
    environment: &EnvironmentRecord,
    default_branch: &str,
    sync_branch: &str,
    commit: &str,
    attributed_task_id: Option<Uuid>,
    project_slug: &str,
    idempotency_key: &str,
    snapshot: Value,
    now: OffsetDateTime,
) -> Result<Vec<Uuid>, EnvironmentError> {
    let mut created = Vec::new();
    // An alpha environment explicitly targeting another branch, or whose provider config
    // pins another workflow ref, is never updated by a sync of the default branch (and
    // pending commits are still validated while draining below).
    if !alpha_auto_deploy_branch_matches(default_branch, environment, sync_branch)
        || !alpha_provider_ref_matches(environment, sync_branch)
    {
        let _ = drain_pending_alpha_deployments_in_tx(
            tx,
            pool,
            registry,
            project_id,
            environment.id,
            now,
        )
        .await?;
        return Ok(created);
    }
    // Older deferred commits must dispatch before a newly confirmed sync so FIFO history is
    // never inverted (a later sync cannot jump ahead of pending earlier commits). If draining
    // leaves an active deployment, the new commit is deferred below until it finishes.
    let drained =
        drain_pending_alpha_deployments_in_tx(tx, pool, registry, project_id, environment.id, now)
            .await?;
    created.extend(drained);
    let environment = load_environment_row_in_tx(tx, project_id, environment.id, false).await?;
    let current_commit: Option<String> = match environment.current_deployment_id {
        Some(id) => {
            sqlx::query_scalar("SELECT commit_sha FROM environment_deployments WHERE id = $1")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await?
        }
        None => None,
    };
    let active = current_active_deployment_count(tx, environment.id, None).await?;
    let decision = match evaluate_alpha_auto_deploy(&rules::AlphaAutoDeployInput {
        kind: environment.kind,
        policy: environment.deploy_policy,
        status: environment.status,
        source_type: CoreSourceType::Commit,
        reviewed: true,
        on_default_branch: true,
        checkout_sync_confirmed: true,
        commit_sha: commit,
        current_commit: current_commit.as_deref(),
        active_deployment: active,
    }) {
        Ok(decision) => decision,
        Err(rules::EnvironmentRuleError::ConcurrentDeploymentActive) => {
            // Retain the distinct reviewed commit while the current deployment is active.
            let existing: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM environment_deployments \
                 WHERE environment_id = $1 \
                   AND (idempotency_key = $2 OR lower(commit_sha) = lower($3))",
            )
            .bind(environment.id)
            .bind(idempotency_key)
            .bind(commit)
            .fetch_optional(tx.as_mut())
            .await?;
            if existing.is_none() {
                let inserted = insert_pending_alpha_deployment_in_tx(
                    tx,
                    &environment,
                    attributed_task_id,
                    sync_branch,
                    commit,
                    idempotency_key,
                    snapshot,
                    now,
                )
                .await?;
                if inserted {
                    record_environment_audit_in_tx(
                        tx,
                        project_id,
                        "environment.alpha_auto_deploy_deferred",
                        "environment",
                        environment.id,
                        QueueActor::System,
                        json!({
                            "environment_id": environment.id,
                            "commit_sha": commit,
                            "task_id": attributed_task_id,
                            "synchronized_branch": sync_branch,
                            "checkout_sync_confirmed": true,
                            "reviewed_commit": true,
                        }),
                    )
                    .await?;
                }
            }
            return Ok(created);
        }
        Err(error) => {
            tracing::debug!(
                environment_id = %environment.id,
                error = %error,
                "alpha auto deploy skipped"
            );
            return Ok(created);
        }
    };
    if decision == AutoDeployDecision::Duplicate {
        return Ok(created);
    }
    let (deployment, replayed) = insert_and_dispatch_deployment_in_tx(
        tx,
        pool,
        registry,
        &environment,
        project_slug,
        Uuid::now_v7(),
        None,
        attributed_task_id,
        CoreSourceType::Commit,
        Some(sync_branch),
        commit,
        None,
        None,
        None,
        Some("Automatic alpha deployment after confirmed checkout sync."),
        idempotency_key,
        snapshot,
        QueueActor::System,
        now,
    )
    .await?;
    if !replayed {
        created.push(deployment.id);
        record_environment_audit_in_tx(
            tx,
            project_id,
            "environment.alpha_auto_deploy_triggered",
            "environment_deployment",
            deployment.id,
            QueueActor::System,
            json!({
                "environment_id": environment.id,
                "commit_sha": commit,
                "task_id": attributed_task_id,
                "synchronized_branch": sync_branch,
                "checkout_sync_confirmed": true,
                "reviewed_commit": true,
            }),
        )
        .await?;
    }
    Ok(created)
}

fn alpha_auto_deploy_failure_code(error: &EnvironmentError) -> &'static str {
    match error {
        EnvironmentError::IdempotencyConflict => "provider_dispatch_idempotency_conflict",
        EnvironmentError::Conflict(_) => "alpha_auto_deploy_conflict",
        EnvironmentError::Provider(_) => "provider_error",
        EnvironmentError::Rule(_) => "environment_rule_violation",
        EnvironmentError::Validation(_) => "validation_failed",
        EnvironmentError::NotFound => "not_found",
        EnvironmentError::Archived => "project_archived",
        EnvironmentError::Forbidden => "forbidden",
        EnvironmentError::RevisionConflict { .. } => "revision_conflict",
        EnvironmentError::Authorization(_) => "authorization_failed",
        EnvironmentError::CorruptRow(_) => "corrupt_row",
        EnvironmentError::Database(_) => "database_error",
    }
}

/// Records a visible failed deployment (when the deterministic idempotency key is available) and
/// an audit event for an automatic alpha deployment failure on one environment, without touching
/// other environments' persisted deployments or provider handles.
#[allow(clippy::too_many_arguments)]
async fn persist_alpha_auto_deploy_failure_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    task_id: Option<Uuid>,
    sync_branch: &str,
    commit: &str,
    idempotency_key: &str,
    snapshot: Value,
    error: &EnvironmentError,
    deferred: bool,
    now: OffsetDateTime,
) -> Result<(), EnvironmentError> {
    let error_code = alpha_auto_deploy_failure_code(error);
    let (deployment_error, provider_status) = match error {
        EnvironmentError::IdempotencyConflict => (
            "provider_dispatch_idempotency_conflict",
            "idempotency_conflict",
        ),
        EnvironmentError::Conflict(_) => ("alpha_auto_deploy_conflict", "conflict"),
        _ => ("alpha_auto_deploy_failed", "failed"),
    };
    let failure_deployment_id: Option<Uuid> = match insert_deployment_request_in_tx(
        tx,
        environment,
        Uuid::now_v7(),
        None,
        task_id,
        CoreSourceType::Commit,
        Some(sync_branch),
        commit,
        None,
        None,
        None,
        Some("Automatic alpha deployment after confirmed checkout sync."),
        idempotency_key,
        snapshot,
        QueueActor::System,
        now,
    )
    .await
    {
        Ok((queued, false)) => {
            let failed = mark_dispatch_failed_in_tx(
                tx,
                environment,
                &queued,
                deployment_error,
                provider_status,
                error_code,
                QueueActor::System,
                now,
            )
            .await?;
            Some(failed.id)
        }
        Ok((existing, true)) => Some(existing.id),
        Err(EnvironmentError::IdempotencyConflict) => {
            // A conflicting deployment with this deterministic idempotency key already exists
            // and is itself visible; never overwrite it, but still audit this failed encounter.
            sqlx::query_scalar(
                "SELECT id FROM environment_deployments \
                 WHERE environment_id = $1 AND idempotency_key = $2",
            )
            .bind(environment.id)
            .bind(idempotency_key)
            .fetch_optional(tx.as_mut())
            .await?
        }
        Err(other) => return Err(other),
    };
    record_environment_audit_in_tx(
        tx,
        environment.project_id,
        "environment.alpha_auto_deploy_failed",
        "environment",
        environment.id,
        QueueActor::System,
        json!({
            "environment_id": environment.id,
            "commit_sha": commit,
            "task_id": task_id,
            "error_code": error_code,
            "deployment_error": deployment_error,
            "error": safe_error_text(&error.to_string()),
            "deployment_id": failure_deployment_id,
            "checkout_sync_confirmed": true,
            "reviewed_commit": true,
            "deferred": deferred,
        }),
    )
    .await?;
    Ok(())
}

/// Records an automatic alpha deployment failure for one environment inside its own savepoint,
/// optionally removing a deferred pending row first. Failure persistence errors roll back only
/// this savepoint so the caller can keep the confirmed sync and other environments' state.
#[allow(clippy::too_many_arguments)]
async fn persist_alpha_auto_deploy_failure_isolated_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    environment: &EnvironmentRecord,
    pending_id: Option<Uuid>,
    task_id: Option<Uuid>,
    sync_branch: &str,
    commit: &str,
    idempotency_key: &str,
    snapshot: Value,
    error: &EnvironmentError,
    deferred: bool,
    now: OffsetDateTime,
) -> Result<(), EnvironmentError> {
    sqlx::query("SAVEPOINT atrium_alpha_auto_failure")
        .execute(tx.as_mut())
        .await?;
    let result = if let Some(pending_id) = pending_id {
        match sqlx::query("DELETE FROM environment_pending_alpha_deployments WHERE id = $1")
            .bind(pending_id)
            .execute(tx.as_mut())
            .await
        {
            Ok(_) => {
                persist_alpha_auto_deploy_failure_in_tx(
                    tx,
                    environment,
                    task_id,
                    sync_branch,
                    commit,
                    idempotency_key,
                    snapshot,
                    error,
                    deferred,
                    now,
                )
                .await
            }
            Err(error) => Err(error.into()),
        }
    } else {
        persist_alpha_auto_deploy_failure_in_tx(
            tx,
            environment,
            task_id,
            sync_branch,
            commit,
            idempotency_key,
            snapshot,
            error,
            deferred,
            now,
        )
        .await
    };
    match result {
        Ok(()) => {
            sqlx::query("RELEASE SAVEPOINT atrium_alpha_auto_failure")
                .execute(tx.as_mut())
                .await?;
            Ok(())
        }
        Err(error) => {
            sqlx::query("ROLLBACK TO SAVEPOINT atrium_alpha_auto_failure")
                .execute(tx.as_mut())
                .await?;
            sqlx::query("RELEASE SAVEPOINT atrium_alpha_auto_failure")
                .execute(tx.as_mut())
                .await?;
            Err(error)
        }
    }
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Database(db_error) => db_error.code().as_deref() == Some("23505"),
        _ => false,
    }
}

// Suppress unused import lint for AuditRecord/AuditRepository when only tx helpers are used.
const _: () = {
    let _ = std::mem::size_of::<AuditRecord>();
    let _ = std::mem::size_of::<AuditRepository>();
};

#[cfg(test)]
mod tests {
    use super::*;

    const COMMIT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn deployment_record() -> DeploymentRecord {
        let now = OffsetDateTime::from_unix_timestamp(0).expect("epoch");
        let id = Uuid::from_u128(1);
        let environment_id = Uuid::from_u128(2);
        DeploymentRecord {
            id,
            project_id: Uuid::from_u128(3),
            environment_id,
            candidate_id: None,
            task_id: None,
            source_type: CoreSourceType::Commit,
            source_ref: Some("dev".to_owned()),
            commit_sha: COMMIT.to_owned(),
            version_tag: None,
            status: CoreDeploymentStatus::Building,
            requested_by: None,
            approved_by: None,
            reason: None,
            external_run_url: None,
            error: None,
            idempotency_key: "idem".to_owned(),
            snapshot: json!({}),
            provider_handle: json!({
                "provider": "fake",
                "deployment_id": id.to_string(),
                "environment_id": environment_id.to_string(),
                "dispatched": true,
                "run_id": "run-1",
                "commit_sha": COMMIT,
                "version_tag": null,
                "image_tag": null,
            }),
            provider_status: Some("building".to_owned()),
            confirmed_commit_sha: None,
            confirmed_version_tag: None,
            rollback_of_deployment_id: None,
            started_at: None,
            finished_at: None,
            revision: 1,
            created_at: now,
            updated_at: now,
        }
    }

    fn recorded_identity(deployment: &DeploymentRecord) -> RecordedDispatch {
        RecordedDispatch {
            version: Some(1),
            provider: Some("fake".to_owned()),
            deployment_id: Some(deployment.id.to_string()),
            environment_id: Some(deployment.environment_id.to_string()),
            commit_sha: Some(COMMIT.to_owned()),
            version_tag: None,
            image_tag: None,
            run_id: Some("run-1".to_owned()),
            handle_snapshot: Some(deployment.provider_handle.clone()),
        }
    }

    #[test]
    fn dispatch_identity_fails_closed_when_recorded_run_or_version_is_missing() {
        let deployment = deployment_record();
        let config = json!({"provider": "fake"});
        let valid = recorded_identity(&deployment);
        assert_eq!(
            dispatch_identity_error(&config, &deployment, Some(&valid)),
            None
        );

        // A recorded event without a run id must be a binding error, never accepted silently.
        let mut missing_run = valid.clone();
        missing_run.run_id = None;
        assert_eq!(
            dispatch_identity_error(&config, &deployment, Some(&missing_run)),
            Some("dispatch_identity_missing")
        );

        // Legacy events without the immutable dispatch identity are rejected as well.
        let legacy = RecordedDispatch {
            run_id: Some("run-1".to_owned()),
            ..RecordedDispatch::default()
        };
        assert_eq!(
            dispatch_identity_error(&config, &deployment, Some(&legacy)),
            Some("dispatch_identity_missing")
        );

        let mut mismatched_run = valid.clone();
        mismatched_run.run_id = Some("run-2".to_owned());
        assert_eq!(
            dispatch_identity_error(&config, &deployment, Some(&mismatched_run)),
            Some("dispatch_run_mismatch")
        );
        assert_eq!(
            dispatch_identity_error(&config, &deployment, None),
            Some("dispatch_run_mismatch")
        );

        // A recorded identity without the exact dispatch handle snapshot fails closed.
        let mut missing_handle = valid.clone();
        missing_handle.handle_snapshot = None;
        assert_eq!(
            dispatch_identity_error(&config, &deployment, Some(&missing_handle)),
            Some("dispatch_identity_missing")
        );
        let mut changed_handle = deployment.clone();
        changed_handle.provider_handle["destination_url"] =
            json!("https://attacker.example.invalid/run");
        assert_eq!(
            dispatch_identity_error(&config, &changed_handle, Some(&valid)),
            Some("dispatch_handle_mismatch")
        );
    }

    #[test]
    fn candidate_artifact_digest_gate_rejects_missing_and_mismatched_for_every_candidate_lane() {
        let expected = format!("sha256:{}", "d".repeat(64));
        let other = format!("sha256:{}", "f".repeat(64));
        let config = json!({"provider": "fake"});
        let candidate_snapshot = |expected: &str| {
            json!({
                "manifest": {"artifact_digest": expected},
                "candidate_identity": {"artifact_digest": expected},
                "artifact_digest": expected,
            })
        };
        for lane in ["beta", "production", "rollback"] {
            let mut deployment = deployment_record();
            deployment.snapshot = candidate_snapshot(&expected);
            match lane {
                "beta" => {
                    deployment.source_type = CoreSourceType::Candidate;
                }
                "production" => {
                    deployment.source_type = CoreSourceType::Tag;
                    deployment.snapshot["environment_kind"] = json!("production");
                    deployment.snapshot["beta_deployment_id"] =
                        json!(Uuid::from_u128(9).to_string());
                }
                "rollback" => {
                    deployment.source_type = CoreSourceType::Tag;
                    deployment.rollback_of_deployment_id = Some(Uuid::from_u128(9));
                    deployment.snapshot["environment_kind"] = json!("production");
                    deployment.snapshot["rollback_of_deployment_id"] =
                        json!(Uuid::from_u128(9).to_string());
                }
                _ => unreachable!(),
            }
            let recorded = recorded_identity(&deployment);
            let mut report = ProviderStatusReport::succeeded(COMMIT, None);
            report.run_id = Some("run-1".to_owned());
            assert_eq!(
                confirm_provider_success(&config, &deployment, Some(&recorded), &report),
                Err("missing_artifact_digest_confirmation"),
                "{lane}"
            );
            report.artifact_digest = Some(other.clone());
            assert_eq!(
                confirm_provider_success(&config, &deployment, Some(&recorded), &report),
                Err("artifact_digest_mismatch"),
                "{lane}"
            );
            report.artifact_digest = Some(expected.clone());
            assert_eq!(
                confirm_provider_success(&config, &deployment, Some(&recorded), &report),
                Ok((COMMIT.to_owned(), None)),
                "{lane}"
            );
            let mut conflicting_manifest = deployment.clone();
            conflicting_manifest.snapshot["manifest"]["artifact_digest"] = json!(&other);
            assert_eq!(
                confirm_provider_success(&config, &conflicting_manifest, Some(&recorded), &report),
                Err("conflicting_candidate_identity_aliases"),
                "{lane}: conflicting manifest digest alias must fail closed"
            );
            let mut conflicting_identity = deployment.clone();
            conflicting_identity.snapshot["candidate_identity"]["artifact_digest"] = json!(&other);
            assert_eq!(
                confirm_provider_success(&config, &conflicting_identity, Some(&recorded), &report),
                Err("conflicting_candidate_identity_aliases"),
                "{lane}: conflicting candidate_identity digest alias must fail closed"
            );
            let mut conflicting_verification = deployment.clone();
            conflicting_verification.snapshot["manifest"]["verification"] =
                json!({"artifact_digest": &other});
            assert_eq!(
                confirm_provider_success(
                    &config,
                    &conflicting_verification,
                    Some(&recorded),
                    &report
                ),
                Err("conflicting_candidate_identity_aliases"),
                "{lane}: conflicting nested verification digest alias must fail closed"
            );
        }

        // A candidate-scoped snapshot whose immutable digest was stripped/tampered fails closed
        // even when the provider claims success with a matching commit.
        let mut tampered = deployment_record();
        tampered.source_type = CoreSourceType::Candidate;
        tampered.snapshot = json!({"manifest": {"head_commit": COMMIT}});
        let recorded = recorded_identity(&tampered);
        let mut report = ProviderStatusReport::succeeded(COMMIT, None);
        report.run_id = Some("run-1".to_owned());
        report.artifact_digest = Some(expected);
        assert_eq!(
            confirm_provider_success(&config, &tampered, Some(&recorded), &report),
            Err("missing_candidate_artifact_digest")
        );
    }
}
