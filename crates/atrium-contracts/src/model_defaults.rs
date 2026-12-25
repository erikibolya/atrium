//! Instance-wide default `OpenCode` models per canonical role.
//!
//! These defaults are shared by every project in one Atrium instance. Each role stores the
//! model reference (`provider/id`) and its optional variant separately; credentials are never
//! part of this document. The four role keys in scope are `orchestrator`, `reviewer`,
//! `programmer` and `qa`.
//!
//! Routes:
//! - `GET /api/v1/settings/model-defaults` returns [`InstanceModelDefaultsView`] with the
//!   monotonically increasing optimistic-concurrency `revision`.
//! - `PUT /api/v1/settings/model-defaults` replaces all four role defaults using
//!   [`UpdateInstanceModelDefaultsRequest`].
//! - `PATCH /api/v1/settings/model-defaults` partially updates one or more role defaults using
//!   [`PatchInstanceModelDefaultsRequest`].
//!
//! Both mutations require a revision precondition (`expected_revision` and/or
//! `If-Match: W/"<revision>"`); omitting both returns `validation_failed` and stale revisions
//! return `409 revision_conflict` with `details.revision`.

use atrium_core::knowledge::contains_secret;
use atrium_core::roles::{
    ORCHESTRATOR_ROLE_KEY, PROGRAMMER_ROLE_KEY, QA_ROLE_KEY, REVIEWER_ROLE_KEY,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ids::{CommandId, ProjectId, TaskId, WorkerId};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue};

/// Schema version of the instance role model defaults document.
pub const MODEL_DEFAULTS_SCHEMA_VERSION: u32 = 1;
/// Maximum length of a stored model reference in Unicode scalar values.
pub const MAX_MODEL_CHARS: usize = 200;
/// Maximum length of a stored model variant in Unicode scalar values.
pub const MAX_VARIANT_CHARS: usize = 64;

/// Built-in default model for `orchestrator`.
pub const ORCHESTRATOR_DEFAULT_MODEL: &str = "openai/gpt-6.3-astra";
/// Built-in default variant for `orchestrator`.
pub const ORCHESTRATOR_DEFAULT_VARIANT: Option<&str> = Some("high");
/// Built-in default model for `reviewer`.
pub const REVIEWER_DEFAULT_MODEL: &str = "openai/gpt-6.3-astra";
/// Built-in default variant for `reviewer`.
pub const REVIEWER_DEFAULT_VARIANT: Option<&str> = Some("high");
/// Built-in default model for `programmer`.
pub const PROGRAMMER_DEFAULT_MODEL: &str = "deepseek/deepseek-flash";
/// Built-in default variant for `programmer`.
pub const PROGRAMMER_DEFAULT_VARIANT: Option<&str> = None;
/// Built-in default model for `qa`.
pub const QA_DEFAULT_MODEL: &str = "deepseek/deepseek-flash";
/// Built-in default variant for `qa`.
pub const QA_DEFAULT_VARIANT: Option<&str> = None;

/// Role keys covered by the instance model defaults, in deterministic order.
pub const MODEL_DEFAULT_ROLE_KEYS: [&str; 4] = [
    ORCHESTRATOR_ROLE_KEY,
    REVIEWER_ROLE_KEY,
    PROGRAMMER_ROLE_KEY,
    QA_ROLE_KEY,
];

/// One role's default model reference and optional variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleModelDefault {
    /// Model reference in `provider/id` form (never includes a `#variant` suffix or credentials).
    pub model: String,
    /// Optional model variant (for example `high`); `null`/omitted means the model default.
    #[serde(default)]
    pub variant: Option<String>,
}

/// Source layer that supplied an effective model selection (AT-S10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModelSelectionSource {
    /// Explicit per-agent override (`agent_instances.model`).
    Agent,
    /// Team-scoped role override (`roles.model` with `team_id`).
    TeamRole,
    /// Project-wide role override (`roles.model` with `team_id IS NULL`).
    ProjectRole,
    /// Instance-wide default for the canonical role.
    GlobalDefault,
    /// No layer configured a model; the worker runtime default applies.
    WorkerDefault,
}

impl ModelSelectionSource {
    /// Returns the stable lowercase source name used in API read models.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::TeamRole => "team_role",
            Self::ProjectRole => "project_role",
            Self::GlobalDefault => "global_default",
            Self::WorkerDefault => "worker_default",
        }
    }
}

/// Resolved effective model selection with separate model, optional variant and source layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EffectiveModel {
    /// Model reference in `provider/id` form without any `#variant` suffix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Optional variant (for example `high`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    /// Layer that supplied the selection (`worker_default` when no layer is configured).
    pub source: ModelSelectionSource,
}

impl EffectiveModel {
    /// Creates a resolved selection for a concrete model and variant.
    #[must_use]
    pub fn resolved(
        model: impl Into<String>,
        variant: Option<String>,
        source: ModelSelectionSource,
    ) -> Self {
        Self {
            model: Some(model.into()),
            variant,
            source,
        }
    }

    /// Creates the worker-default selection used only when no layer configured a model.
    #[must_use]
    pub const fn worker_default() -> Self {
        Self {
            model: None,
            variant: None,
            source: ModelSelectionSource::WorkerDefault,
        }
    }

    /// Returns the full `OpenCode` model reference (`provider/id` or `provider/id#variant`).
    #[must_use]
    pub fn full_reference(&self) -> Option<String> {
        let model = self.model.as_deref()?;
        Some(match self.variant.as_deref() {
            Some(variant) => format!("{model}#{variant}"),
            None => model.to_owned(),
        })
    }
}

/// Why a queued task was paused for model availability (AT-S12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModelAvailabilityReason {
    /// The claiming worker does not advertise the task role's effective model.
    AgentModelNotOffered,
    /// The claiming worker does not advertise the reviewer's effective model.
    ReviewerModelNotOffered,
    /// The task role's prescribed model configuration is missing or malformed.
    AgentModelMissing,
    /// The independent reviewer's prescribed model configuration is missing or malformed.
    ReviewerModelMissing,
}

impl ModelAvailabilityReason {
    /// Returns the stable `snake_case` wire/DB name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AgentModelNotOffered => "agent_model_not_offered",
            Self::ReviewerModelNotOffered => "reviewer_model_not_offered",
            Self::AgentModelMissing => "agent_model_missing",
            Self::ReviewerModelMissing => "reviewer_model_missing",
        }
    }

    /// Parses a persisted reason.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "agent_model_not_offered" => Some(Self::AgentModelNotOffered),
            "reviewer_model_not_offered" => Some(Self::ReviewerModelNotOffered),
            "agent_model_missing" => Some(Self::AgentModelMissing),
            "reviewer_model_missing" => Some(Self::ReviewerModelMissing),
            _ => None,
        }
    }

    /// True when the missing requirement belongs to the independent reviewer.
    #[must_use]
    pub const fn is_reviewer(self) -> bool {
        matches!(
            self,
            Self::ReviewerModelNotOffered | Self::ReviewerModelMissing
        )
    }
}

/// Lifecycle state of a model availability pause record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModelAvailabilityStatus {
    /// Affected task is paused waiting for a compatible worker or model fix.
    Active,
    /// Affected work was claimed successfully after the issue was remedied.
    Resolved,
}

impl ModelAvailabilityStatus {
    /// Returns the stable `snake_case` wire/DB name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Resolved => "resolved",
        }
    }

    /// Parses a persisted status.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "resolved" => Some(Self::Resolved),
            _ => None,
        }
    }
}

/// Persisted model availability pause read model (AT-S12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ModelAvailabilityPauseView {
    /// Pause record id.
    pub id: String,
    /// Owning project.
    pub project_id: ProjectId,
    /// Affected task.
    pub task_id: TaskId,
    /// Bounded task title for administrator context.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_title: Option<String>,
    /// Resolved team scope used when the unavailable requirement was selected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<String>,
    /// Deterministic agent whose requirement was unavailable, when one was resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// Queued command that remains paused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_id: Option<CommandId>,
    /// Worker that could not run the required model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<WorkerId>,
    /// Worker display name reported at registration.
    pub worker_name: String,
    /// Role key that supplied the required model (`programmer`, `reviewer`, ...).
    pub role_key: String,
    /// Human-readable role display name.
    pub role_name: String,
    /// Required agent/reviewer model reference when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_model: Option<String>,
    /// Reviewer model reference considered for the same task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_model: Option<String>,
    /// Why the task is paused.
    pub reason: ModelAvailabilityReason,
    /// Current record status.
    pub status: ModelAvailabilityStatus,
    /// When the pause was first recorded.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// When the pause was resolved after a successful claim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<Timestamp>,
}

/// Project model availability pauses response (`GET /api/v1/projects/{id}/model-availability`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ModelAvailabilityView {
    /// Project the pause list belongs to.
    pub project_id: ProjectId,
    /// Response generation timestamp.
    pub generated_at: Timestamp,
    /// Active (or optionally resolved) pauses ordered newest-first.
    pub items: Vec<ModelAvailabilityPauseView>,
}

/// Parses one stored role/agent model reference (`provider/id` or `provider/id#variant`) into a
/// validated [`RoleModelDefault`] (base model plus optional variant).
///
/// Returns a fixed error string (never echoing the supplied value) for blank, malformed or
/// credential-bearing references.
///
/// # Errors
///
/// Returns a fixed message when the reference is blank, has surrounding whitespace, contains
/// malformed `provider/id` syntax/variant or looks like a credential/secret.
pub fn parse_model_reference(value: &str) -> Result<RoleModelDefault, &'static str> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err("Model must not be empty.");
    }
    if trimmed != value {
        return Err("Model must not have leading or trailing whitespace.");
    }
    let (model, variant) = match trimmed.split_once('#') {
        Some((model, variant)) => {
            if variant.contains('#') {
                return Err("Model reference may contain at most one #variant suffix.");
            }
            (model, Some(variant))
        }
        None => (trimmed, None),
    };
    let mut issues = Vec::new();
    validate_model_value("/model", model, &mut issues);
    if let Some(variant) = variant {
        validate_variant_value("/variant", variant, &mut issues);
    }
    if let Some(issue) = issues.first() {
        return Err(match issue.code.as_str() {
            "secret_detected" => "Model references must not embed credentials or secrets.",
            "required" => "Model must not be empty.",
            "too_long" => "Model reference is too long.",
            _ => "Model must use valid provider/id syntax with an optional variant.",
        });
    }
    Ok(RoleModelDefault {
        model: model.to_owned(),
        variant: variant.map(str::to_owned),
    })
}

/// Combines a validated base model reference and optional variant into the stored role/agent
/// representation (`provider/id` or `provider/id#variant`).
#[must_use]
pub fn format_model_reference(model: &str, variant: Option<&str>) -> String {
    match variant {
        Some(variant) => format!("{model}#{variant}"),
        None => model.to_owned(),
    }
}

/// Returns the trimmed model reference when it is a valid credential-safe
/// `provider/id` (with optional `#variant`) reference, or `None` otherwise.
///
/// Used by runtime-evidence boundaries to drop malformed or credential-bearing reported models
/// without echoing the rejected value.
#[must_use]
pub fn valid_model_reference(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    (!trimmed.is_empty() && parse_model_reference(trimmed).is_ok()).then_some(trimmed)
}

/// Computes the effective model selection for an agent/role given explicit values at each layer:
/// agent -> team role -> project role -> global default.
///
/// `None` means the layer is not configured and is skipped; `Some` values must be valid model
/// references (base `provider/id` with optional `#variant`), otherwise an error is returned
/// instead of silently falling through to a different model.
///
/// # Errors
///
/// Returns a fixed message when a configured layer holds a blank/malformed model reference or when
/// a canonical role has no global default.
pub fn resolve_effective_model(
    defaults: Option<&RoleModelDefaults>,
    role_key: Option<&str>,
    agent_model: Option<&str>,
    team_role_model: Option<&str>,
    project_role_model: Option<&str>,
) -> Result<EffectiveModel, &'static str> {
    if let Some(value) = agent_model {
        let parsed = parse_model_reference(value)?;
        return Ok(EffectiveModel::resolved(
            parsed.model,
            parsed.variant,
            ModelSelectionSource::Agent,
        ));
    }
    if let Some(value) = team_role_model {
        let parsed = parse_model_reference(value)?;
        return Ok(EffectiveModel::resolved(
            parsed.model,
            parsed.variant,
            ModelSelectionSource::TeamRole,
        ));
    }
    if let Some(value) = project_role_model {
        let parsed = parse_model_reference(value)?;
        return Ok(EffectiveModel::resolved(
            parsed.model,
            parsed.variant,
            ModelSelectionSource::ProjectRole,
        ));
    }
    let Some(role_key) = role_key else {
        return Ok(EffectiveModel::worker_default());
    };
    if let Some(default) = defaults.and_then(|defaults| defaults.get(role_key)) {
        let mut issues = Vec::new();
        validate_model_value("/model", &default.model, &mut issues);
        if let Some(variant) = default.variant.as_deref() {
            validate_variant_value("/variant", variant, &mut issues);
        }
        if let Some(issue) = issues.first() {
            return Err(match issue.code.as_str() {
                "secret_detected" => "Model references must not embed credentials or secrets.",
                "required" => "Model must not be empty.",
                "too_long" => "Model reference is too long.",
                _ => "Model must use valid provider/id syntax with an optional variant.",
            });
        }
        return Ok(EffectiveModel::resolved(
            default.model.clone(),
            default.variant.clone(),
            ModelSelectionSource::GlobalDefault,
        ));
    }
    if MODEL_DEFAULT_ROLE_KEYS.contains(&role_key) {
        return Err("Prescribed global model default is missing for this role.");
    }
    Ok(EffectiveModel::worker_default())
}

impl RoleModelDefault {
    /// Creates a role default from a model reference and optional variant.
    #[must_use]
    pub fn new(model: impl Into<String>, variant: Option<&str>) -> Self {
        Self {
            model: model.into(),
            variant: variant.map(str::to_owned),
        }
    }

    /// Returns the full `OpenCode` model reference (`provider/id` or `provider/id#variant`).
    #[must_use]
    pub fn full_reference(&self) -> String {
        match self.variant.as_deref() {
            Some(variant) => format!("{}#{variant}", self.model),
            None => self.model.clone(),
        }
    }
}

/// The four role defaults stored for the instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleModelDefaults {
    /// Orchestrator role default.
    pub orchestrator: RoleModelDefault,
    /// Reviewer role default.
    pub reviewer: RoleModelDefault,
    /// Programmer role default.
    pub programmer: RoleModelDefault,
    /// QA role default.
    pub qa: RoleModelDefault,
}

impl Default for RoleModelDefaults {
    fn default() -> Self {
        Self::built_in_defaults()
    }
}

impl RoleModelDefaults {
    /// Returns the built-in task defaults: orchestrator/reviewer on `openai/gpt-6.3-astra#high`,
    /// programmer/QA on `deepseek/deepseek-flash`.
    #[must_use]
    pub fn built_in_defaults() -> Self {
        Self {
            orchestrator: RoleModelDefault::new(
                ORCHESTRATOR_DEFAULT_MODEL,
                ORCHESTRATOR_DEFAULT_VARIANT,
            ),
            reviewer: RoleModelDefault::new(REVIEWER_DEFAULT_MODEL, REVIEWER_DEFAULT_VARIANT),
            programmer: RoleModelDefault::new(PROGRAMMER_DEFAULT_MODEL, PROGRAMMER_DEFAULT_VARIANT),
            qa: RoleModelDefault::new(QA_DEFAULT_MODEL, QA_DEFAULT_VARIANT),
        }
    }

    /// Returns the default for a canonical role key.
    #[must_use]
    pub fn get(&self, role_key: &str) -> Option<&RoleModelDefault> {
        match role_key {
            ORCHESTRATOR_ROLE_KEY => Some(&self.orchestrator),
            REVIEWER_ROLE_KEY => Some(&self.reviewer),
            PROGRAMMER_ROLE_KEY => Some(&self.programmer),
            QA_ROLE_KEY => Some(&self.qa),
            _ => None,
        }
    }

    /// Returns the defaults for all four role keys in deterministic order.
    #[must_use]
    pub fn entries(&self) -> [(&'static str, &RoleModelDefault); 4] {
        [
            (ORCHESTRATOR_ROLE_KEY, &self.orchestrator),
            (REVIEWER_ROLE_KEY, &self.reviewer),
            (PROGRAMMER_ROLE_KEY, &self.programmer),
            (QA_ROLE_KEY, &self.qa),
        ]
    }

    /// Returns a mutable default for a canonical role key.
    #[must_use]
    pub fn get_mut(&mut self, role_key: &str) -> Option<&mut RoleModelDefault> {
        match role_key {
            ORCHESTRATOR_ROLE_KEY => Some(&mut self.orchestrator),
            REVIEWER_ROLE_KEY => Some(&mut self.reviewer),
            PROGRAMMER_ROLE_KEY => Some(&mut self.programmer),
            QA_ROLE_KEY => Some(&mut self.qa),
            _ => None,
        }
    }

    /// Resolves the effective full model reference for a role: an explicit non-empty project role
    /// override wins verbatim, otherwise the role inherits the instance default when its key is
    /// canonical.
    #[must_use]
    pub fn resolve_role_model(
        &self,
        role_key: &str,
        explicit_model: Option<&str>,
    ) -> Option<String> {
        if let Some(explicit) = explicit_model
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Some(explicit.to_owned());
        }
        self.get(role_key).map(RoleModelDefault::full_reference)
    }

    /// Resolves the effective full model reference for an agent: an explicit agent override wins,
    /// then an explicit project role override, otherwise the instance default for the role key.
    #[must_use]
    pub fn resolve_agent_model(
        &self,
        role_key: Option<&str>,
        explicit_role_model: Option<&str>,
        explicit_agent_model: Option<&str>,
    ) -> Option<String> {
        if let Some(explicit) = explicit_agent_model
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Some(explicit.to_owned());
        }
        if let Some(explicit) = explicit_role_model
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Some(explicit.to_owned());
        }
        role_key.and_then(|key| self.get(key).map(RoleModelDefault::full_reference))
    }

    fn validate_all(&self, issues: &mut Vec<ValidationIssue>) {
        validate_role_default_root(
            ORCHESTRATOR_ROLE_KEY,
            &self.orchestrator,
            "/roles/orchestrator",
            issues,
        );
        validate_role_default_root(REVIEWER_ROLE_KEY, &self.reviewer, "/roles/reviewer", issues);
        validate_role_default_root(
            PROGRAMMER_ROLE_KEY,
            &self.programmer,
            "/roles/programmer",
            issues,
        );
        validate_role_default_root(QA_ROLE_KEY, &self.qa, "/roles/qa", issues);
    }
}

fn validate_role_default_root(
    role_key: &str,
    value: &RoleModelDefault,
    path: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    let _ = role_key;
    validate_model_value(&format!("{path}/model"), &value.model, issues);
    if let Some(variant) = value.variant.as_deref() {
        validate_variant_value(&format!("{path}/variant"), variant, issues);
    }
}

/// Returns true for model-reference syntax that can carry URL userinfo, query parameters or
/// percent-encoded credentials. Valid plain `provider/id` references never need these characters.
fn has_credential_bearing_syntax(value: &str) -> bool {
    value.contains("://")
        || value
            .bytes()
            .any(|byte| matches!(byte, b'@' | b'?' | b'&' | b'=' | b'%'))
}

fn is_provider_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')
}

fn is_model_id_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b':')
}

/// Validates one model reference.
///
/// A reference must be a plain `provider/id` (optionally with additional `/`-separated ID
/// segments), with no `#variant` suffix, whitespace/control characters, URL userinfo, query
/// strings, percent-encoding or secret-looking text. Valid providers use ASCII letters, digits,
/// `.`, `_` and `-`; each model ID segment additionally allows `:` for tags such as
/// `ollama/llama3:latest` and must not be empty, `.` or `..`.
pub fn validate_model_value(path: &str, value: &str, issues: &mut Vec<ValidationIssue>) {
    if value.is_empty() {
        issues.push(ValidationIssue::body(
            path,
            "required",
            "Model must not be empty.",
        ));
        return;
    }
    if value.chars().count() > MAX_MODEL_CHARS {
        issues.push(ValidationIssue::body(
            path,
            "too_long",
            format!("Model must be at most {MAX_MODEL_CHARS} characters."),
        ));
        return;
    }
    if contains_secret(value) {
        issues.push(ValidationIssue::body(
            path,
            "secret_detected",
            "Credentials or secrets must not be stored in model defaults.",
        ));
        return;
    }
    if has_credential_bearing_syntax(value) {
        issues.push(ValidationIssue::body(
            path,
            "secret_detected",
            "Model references must not embed URL userinfo, query parameters or credentials.",
        ));
        return;
    }
    if value.contains(char::is_whitespace) || value.contains(char::is_control) {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Model must not contain whitespace or control characters.",
        ));
        return;
    }
    let Some((provider, id)) = value.split_once('/') else {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Model must use provider/id format.",
        ));
        return;
    };
    if provider.is_empty() || id.is_empty() {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Model must use provider/id format with non-empty provider and id.",
        ));
        return;
    }
    let provider_valid =
        provider != "." && provider != ".." && provider.bytes().all(is_provider_char);
    let id_valid = id.split('/').all(|segment| {
        !segment.is_empty()
            && segment != "."
            && segment != ".."
            && segment.bytes().all(is_model_id_char)
    });
    if !provider_valid || !id_valid {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Model must be a single provider/id reference using only letters, digits, '.', '_', '-', '/' and ':' (in the id), without spaces, control characters or a #variant suffix.",
        ));
    }
}

/// Validates one variant token (1..=64 chars from `[A-Za-z0-9._-]`, no secret-looking text).
pub fn validate_variant_value(path: &str, value: &str, issues: &mut Vec<ValidationIssue>) {
    if value.is_empty() {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Variant must not be empty; use null to clear it.",
        ));
        return;
    }
    if value.chars().count() > MAX_VARIANT_CHARS {
        issues.push(ValidationIssue::body(
            path,
            "too_long",
            format!("Variant must be at most {MAX_VARIANT_CHARS} characters."),
        ));
        return;
    }
    if contains_secret(value) {
        issues.push(ValidationIssue::body(
            path,
            "secret_detected",
            "Credentials or secrets must not be stored in model defaults.",
        ));
        return;
    }
    if !value
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.'))
    {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Variant must contain only letters, digits, '-', '_' or '.'.",
        ));
    }
}

/// Response read model for the instance-wide role model defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InstanceModelDefaultsView {
    /// Document schema version (`1`).
    pub schema_version: u32,
    /// Monotonically increasing optimistic-concurrency revision.
    pub revision: u64,
    /// Timestamp of the last persisted change.
    pub updated_at: Timestamp,
    /// Defaults for orchestrator, reviewer, programmer and QA.
    pub roles: RoleModelDefaults,
}

impl InstanceModelDefaultsView {
    /// Builds the wire view from persisted state.
    #[must_use]
    pub const fn new(revision: u64, updated_at: Timestamp, roles: RoleModelDefaults) -> Self {
        Self {
            schema_version: MODEL_DEFAULTS_SCHEMA_VERSION,
            revision,
            updated_at,
            roles,
        }
    }
}

/// Full-replacement request for `PUT /api/v1/settings/model-defaults`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInstanceModelDefaultsRequest {
    /// Expected current revision (required unless `If-Match` is supplied).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
    /// Replacement defaults for all four roles.
    pub roles: RoleModelDefaults,
}

impl Validate for RoleModelDefaults {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        self.validate_all(&mut issues);
        issues
    }
}

impl Validate for UpdateInstanceModelDefaultsRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        self.roles.validate_all(&mut issues);
        issues
    }
}

#[allow(clippy::option_option)]
fn deserialize_double_option<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<String>::deserialize(deserializer)?))
}

/// One partial role update for `PATCH /api/v1/settings/model-defaults`.
#[allow(clippy::option_option)]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PatchRoleModelDefault {
    /// Replacement model reference; omit to keep the current model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Replacement variant; omit to keep the current variant, explicit `null` clears it.
    #[serde(
        default,
        deserialize_with = "deserialize_double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub variant: Option<Option<String>>,
}

/// Partial request for `PATCH /api/v1/settings/model-defaults`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PatchInstanceModelDefaultsRequest {
    /// Expected current revision (required unless `If-Match` is supplied).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
    /// Role updates; omitted roles keep their current default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roles: Option<PatchRoleModelDefaults>,
}

/// Optional per-role patch entries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PatchRoleModelDefaults {
    /// Orchestrator role update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orchestrator: Option<PatchRoleModelDefault>,
    /// Reviewer role update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<PatchRoleModelDefault>,
    /// Programmer role update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub programmer: Option<PatchRoleModelDefault>,
    /// QA role update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qa: Option<PatchRoleModelDefault>,
}

impl PatchRoleModelDefaults {
    /// Returns patch entries paired with their role keys.
    #[must_use]
    pub fn entries(&self) -> [(&'static str, Option<&PatchRoleModelDefault>); 4] {
        [
            (ORCHESTRATOR_ROLE_KEY, self.orchestrator.as_ref()),
            (REVIEWER_ROLE_KEY, self.reviewer.as_ref()),
            (PROGRAMMER_ROLE_KEY, self.programmer.as_ref()),
            (QA_ROLE_KEY, self.qa.as_ref()),
        ]
    }

    fn is_empty(&self) -> bool {
        self.orchestrator.is_none()
            && self.reviewer.is_none()
            && self.programmer.is_none()
            && self.qa.is_none()
    }
}

impl Validate for PatchInstanceModelDefaultsRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let Some(roles) = self.roles.as_ref() else {
            issues.push(ValidationIssue::body(
                "/roles",
                "required",
                "Provide at least one role update.",
            ));
            return issues;
        };
        if roles.is_empty() {
            issues.push(ValidationIssue::body(
                "/roles",
                "required",
                "Provide at least one role update.",
            ));
            return issues;
        }
        for (role_key, patch) in roles.entries() {
            let Some(patch) = patch else {
                continue;
            };
            let field_path = format!("/roles/{role_key}");
            if patch.model.is_none() && patch.variant.is_none() {
                issues.push(ValidationIssue::body(
                    field_path,
                    "required",
                    "Provide model and/or variant.",
                ));
                continue;
            }
            if let Some(model) = patch.model.as_deref() {
                validate_model_value(&format!("{field_path}/model"), model, &mut issues);
            }
            if let Some(Some(variant)) = patch.variant.as_ref() {
                validate_variant_value(&format!("{field_path}/variant"), variant, &mut issues);
            }
        }
        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_defaults_match_task_values() {
        let defaults = RoleModelDefaults::built_in_defaults();
        assert_eq!(
            defaults.orchestrator,
            RoleModelDefault::new("openai/gpt-6.3-astra", Some("high"))
        );
        assert_eq!(
            defaults.reviewer,
            RoleModelDefault::new("openai/gpt-6.3-astra", Some("high"))
        );
        assert_eq!(
            defaults.programmer,
            RoleModelDefault::new("deepseek/deepseek-flash", None)
        );
        assert_eq!(
            defaults.qa,
            RoleModelDefault::new("deepseek/deepseek-flash", None)
        );
        assert_eq!(
            defaults.orchestrator.full_reference(),
            "openai/gpt-6.3-astra#high"
        );
        assert_eq!(
            defaults.programmer.full_reference(),
            "deepseek/deepseek-flash"
        );
    }

    #[test]
    fn inheritance_uses_instance_defaults_and_preserves_explicit_overrides() {
        let defaults = RoleModelDefaults::built_in_defaults();
        assert_eq!(
            defaults.resolve_role_model("orchestrator", None).as_deref(),
            Some("openai/gpt-6.3-astra#high")
        );
        assert_eq!(
            defaults
                .resolve_role_model("programmer", Some("  "))
                .as_deref(),
            Some("deepseek/deepseek-flash")
        );
        assert_eq!(
            defaults
                .resolve_role_model("programmer", Some("anthropic/claude-explicit#max"))
                .as_deref(),
            Some("anthropic/claude-explicit#max")
        );
        assert_eq!(defaults.resolve_role_model("designer", None), None);
        assert_eq!(
            defaults
                .resolve_role_model("designer", Some("openai/designer-explicit"))
                .as_deref(),
            Some("openai/designer-explicit")
        );

        assert_eq!(
            defaults
                .resolve_agent_model(Some("reviewer"), None, None)
                .as_deref(),
            Some("openai/gpt-6.3-astra#high")
        );
        assert_eq!(
            defaults
                .resolve_agent_model(
                    Some("reviewer"),
                    Some("anthropic/role-explicit"),
                    Some("google/agent-explicit")
                )
                .as_deref(),
            Some("google/agent-explicit")
        );
        assert_eq!(
            defaults
                .resolve_agent_model(Some("reviewer"), Some("anthropic/role-explicit"), None)
                .as_deref(),
            Some("anthropic/role-explicit")
        );
        assert_eq!(
            defaults
                .resolve_agent_model(Some("designer"), None, Some("openai/designer-agent"))
                .as_deref(),
            Some("openai/designer-agent")
        );
        assert_eq!(
            defaults.resolve_agent_model(Some("designer"), None, None),
            None
        );
        assert_eq!(defaults.resolve_agent_model(None, None, None), None);
    }

    #[test]
    fn validation_rejects_malformed_models_variants_and_secrets() {
        let request = UpdateInstanceModelDefaultsRequest {
            expected_revision: None,
            roles: RoleModelDefaults {
                orchestrator: RoleModelDefault::new("missing-provider", Some("high")),
                reviewer: RoleModelDefault::new("openai/gpt-6.3-astra#high", Some("bad variant")),
                programmer: RoleModelDefault::new("", None),
                qa: RoleModelDefault::new("sk-1234567890abcdefghijklmnopqrstuv", None),
            },
        };
        let issues = request.validate().expect_err("invalid defaults");
        let codes: Vec<(&str, &str)> = issues
            .iter()
            .map(|issue| (issue.path.as_str(), issue.code.as_str()))
            .collect();
        assert!(codes.contains(&("/roles/orchestrator/model", "invalid_format")));
        assert!(codes.contains(&("/roles/reviewer/model", "invalid_format")));
        assert!(codes.contains(&("/roles/reviewer/variant", "invalid_format")));
        assert!(codes.contains(&("/roles/programmer/model", "required")));
        assert!(codes.contains(&("/roles/qa/model", "secret_detected")));
    }

    #[test]
    fn validation_rejects_credential_bearing_references_and_malformed_syntax() {
        for valid in [
            "openai/gpt-6.3-astra",
            "deepseek/deepseek-flash",
            "openrouter/anthropic/claude-3.5-sonnet",
            "ollama/llama3:latest",
        ] {
            let mut issues = Vec::new();
            validate_model_value("/roles/qa/model", valid, &mut issues);
            assert!(
                issues.is_empty(),
                "expected {valid} to be valid: {issues:?}"
            );
        }

        let cases = [
            (
                "https://alice:hunter2@models.example.test/openai/gpt-6.3-astra",
                "secret_detected",
            ),
            (
                "alice:hunter2@models.example.test/openai",
                "secret_detected",
            ),
            (
                "openai/gpt-6.3-astra?api_key=TEST_ATS09_CREDENTIAL",
                "secret_detected",
            ),
            (
                "openai/gpt-6.3-astra?key=TEST_ATS09_CREDENTIAL",
                "secret_detected",
            ),
            (
                "openai/sk-1234567890abcdefghijklmnopqrstuv",
                "secret_detected",
            ),
            (
                "openai/gpt-6.3-astra%3Fapi_key%3DTEST_ATS09_CREDENTIAL",
                "secret_detected",
            ),
            ("openai/gpt-6.3-astra#high", "invalid_format"),
            ("openai//gpt-6.3-astra", "invalid_format"),
            ("openai/..", "invalid_format"),
            ("openai/gpt 4", "invalid_format"),
            ("openai/gpt;foo", "invalid_format"),
            ("openai:gpt", "invalid_format"),
            ("gpt-without-provider", "invalid_format"),
        ];
        for (value, expected_code) in cases {
            let mut issues = Vec::new();
            validate_model_value("/roles/qa/model", value, &mut issues);
            assert_eq!(
                issues.len(),
                1,
                "expected one issue for {value}: {issues:?}"
            );
            assert_eq!(issues[0].path, "/roles/qa/model");
            assert_eq!(issues[0].code, expected_code, "for {value}");
            assert!(
                !issues[0].message.contains("TEST_ATS09_CREDENTIAL")
                    && !issues[0].message.contains("hunter2"),
                "validation error must not echo credential input: {}",
                issues[0].message
            );
        }
    }

    #[test]
    fn patch_distinguishes_omitted_variant_from_explicit_null() {
        let cleared: PatchInstanceModelDefaultsRequest =
            serde_json::from_value(serde_json::json!({
                "roles": {"qa": {"variant": null}}
            }))
            .expect("patch with explicit null variant");
        let qa = cleared.roles.expect("roles").qa.expect("qa patch");
        assert_eq!(qa.model, None);
        assert_eq!(qa.variant, Some(None));

        let model_only: PatchInstanceModelDefaultsRequest =
            serde_json::from_value(serde_json::json!({
                "roles": {"qa": {"model": "deepseek/deepseek-flash"}}
            }))
            .expect("patch with omitted variant");
        let qa = model_only.roles.expect("roles").qa.expect("qa patch");
        assert_eq!(qa.model.as_deref(), Some("deepseek/deepseek-flash"));
        assert_eq!(qa.variant, None);
    }

    #[test]
    fn effective_model_chain_resolves_all_layers_clear_and_missing() {
        let defaults = RoleModelDefaults::built_in_defaults();
        let resolved = resolve_effective_model(Some(&defaults), Some("reviewer"), None, None, None)
            .expect("global default");
        assert_eq!(resolved.source, ModelSelectionSource::GlobalDefault);
        assert_eq!(resolved.model.as_deref(), Some("openai/gpt-6.3-astra"));
        assert_eq!(resolved.variant.as_deref(), Some("high"));
        assert_eq!(
            resolved.full_reference().as_deref(),
            Some("openai/gpt-6.3-astra#high")
        );

        let project = resolve_effective_model(
            Some(&defaults),
            Some("reviewer"),
            None,
            None,
            Some("anthropic/claude-project#max"),
        )
        .expect("project role");
        assert_eq!(project.source, ModelSelectionSource::ProjectRole);
        assert_eq!(
            project.full_reference().as_deref(),
            Some("anthropic/claude-project#max")
        );

        let team = resolve_effective_model(
            Some(&defaults),
            Some("reviewer"),
            None,
            Some("google/gemini-team"),
            Some("anthropic/claude-project#max"),
        )
        .expect("team role");
        assert_eq!(team.source, ModelSelectionSource::TeamRole);
        assert_eq!(team.full_reference().as_deref(), Some("google/gemini-team"));

        let agent = resolve_effective_model(
            Some(&defaults),
            Some("reviewer"),
            Some("deepseek/deepseek-agent#low"),
            Some("google/gemini-team"),
            Some("anthropic/claude-project#max"),
        )
        .expect("agent");
        assert_eq!(agent.source, ModelSelectionSource::Agent);
        assert_eq!(
            agent.full_reference().as_deref(),
            Some("deepseek/deepseek-agent#low")
        );

        // Clear exceptions by passing None at each layer.
        let cleared =
            resolve_effective_model(Some(&defaults), Some("programmer"), None, None, None)
                .expect("global programmer");
        assert_eq!(cleared.source, ModelSelectionSource::GlobalDefault);
        assert_eq!(
            cleared.full_reference().as_deref(),
            Some("deepseek/deepseek-flash")
        );

        // Custom roles without any setting fall back to the worker default, not another role.
        let worker = resolve_effective_model(Some(&defaults), Some("designer"), None, None, None)
            .expect("worker default");
        assert_eq!(worker.source, ModelSelectionSource::WorkerDefault);
        assert_eq!(worker.model, None);
        assert_eq!(worker.full_reference(), None);

        // Configured but invalid/blank values never silently fall through.
        assert!(
            resolve_effective_model(
                Some(&defaults),
                Some("reviewer"),
                Some("   "),
                Some("google/gemini-team"),
                None,
            )
            .is_err()
        );
        assert!(
            resolve_effective_model(
                Some(&defaults),
                Some("reviewer"),
                None,
                Some("not-a-model"),
                Some("anthropic/claude-project"),
            )
            .is_err()
        );
        // Canonical role with missing global defaults fails instead of picking another model.
        let missing = RoleModelDefaults {
            reviewer: RoleModelDefault::new("openai/gpt-6.3-astra", Some("high")),
            ..RoleModelDefaults::built_in_defaults()
        };
        assert!(resolve_effective_model(Some(&missing), Some("qa"), None, None, None).is_ok());
        assert!(resolve_effective_model(None, Some("qa"), None, None, None).is_err());
        assert_eq!(
            parse_model_reference("openai/gpt-6.3-astra#high")
                .expect("parse full reference")
                .variant
                .as_deref(),
            Some("high")
        );
        assert!(parse_model_reference("openai/gpt-6.3-astra#").is_err());
        assert!(parse_model_reference("openai/gpt-6.3-astra#high#extra").is_err());
    }

    #[test]
    fn patch_validation_accepts_variant_only_and_rejects_empty_body() {
        let patch = PatchInstanceModelDefaultsRequest {
            expected_revision: Some(1),
            roles: Some(PatchRoleModelDefaults {
                programmer: Some(PatchRoleModelDefault {
                    model: None,
                    variant: Some(Some("max".to_owned())),
                }),
                ..PatchRoleModelDefaults::default()
            }),
        };
        assert!(patch.validate().is_ok());

        let empty = PatchInstanceModelDefaultsRequest::default();
        let issues = empty.validate().expect_err("empty patch");
        assert_eq!(issues[0].path, "/roles");
        assert_eq!(issues[0].code, "required");
    }
}
