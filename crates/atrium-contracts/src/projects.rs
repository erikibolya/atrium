//! Project, membership, role and agent-instance DTOs.
//!
//! Projects are archived (soft) rather than deleted; archived projects reject domain mutations
//! with `409 conflict`. Non-members receive `404 not_found` for project resources; members without
//! the required role receive `403 forbidden`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::auth::AccountView;
use crate::common::{CursorPage, Metadata};
use crate::domain::MergePolicy;
use crate::ids::{AccountId, AgentInstanceId, ProjectId, RoleId};
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, is_valid_branch_name, is_valid_repository_url, is_valid_slug,
    push_bounds, push_optional_text, push_required_text,
};

/// Canonical project agent role keys in deterministic order.
pub const CANONICAL_ROLE_KEYS: [&str; 5] = atrium_core::roles::CANONICAL_ROLE_KEYS;

/// Maximum project/membership display name length.
pub const MAX_PROJECT_NAME_CHARS: usize = 120;
/// Maximum project description length.
pub const MAX_PROJECT_DESCRIPTION_CHARS: usize = 4000;
/// Project settings key storing the configured agent output language.
pub const OUTPUT_LANGUAGE_SETTING_KEY: &str = "output_language";

/// Supported output languages for agent-authored prose stored in project settings.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Default,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum OutputLanguage {
    /// English (default).
    #[default]
    En,
    /// Czech.
    Cs,
}

impl OutputLanguage {
    /// Stable lowercase wire/configuration code.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Cs => "cs",
        }
    }

    /// Parses a persisted/wire output language code.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "en" => Some(Self::En),
            "cs" => Some(Self::Cs),
            _ => None,
        }
    }

    /// Converts to the pure prompt-renderer language enum.
    #[must_use]
    pub const fn to_prompt_language(self) -> atrium_core::prompt::OutputLanguage {
        match self {
            Self::En => atrium_core::prompt::OutputLanguage::En,
            Self::Cs => atrium_core::prompt::OutputLanguage::Cs,
        }
    }
}

impl std::fmt::Display for OutputLanguage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Reads the validated project output-language setting, or `None` when unset/invalid.
///
/// An unset setting preserves the pre-output-language prompt behaviour. Invalid persisted values
/// are ignored on read so old rows never break claim/prompt generation; API writes are rejected
/// by [`validate_project_settings`].
#[must_use]
pub fn output_language_from_settings(settings: &Metadata) -> Option<OutputLanguage> {
    settings
        .get(OUTPUT_LANGUAGE_SETTING_KEY)
        .and_then(serde_json::Value::as_str)
        .and_then(OutputLanguage::parse)
}

/// Reads the output-language setting from a raw JSON project settings object.
#[must_use]
pub fn output_language_from_settings_value(settings: &serde_json::Value) -> Option<OutputLanguage> {
    settings
        .get(OUTPUT_LANGUAGE_SETTING_KEY)
        .and_then(serde_json::Value::as_str)
        .and_then(OutputLanguage::parse)
}

/// Validates project settings fields owned by the contract (currently `output_language`).
#[must_use]
pub fn validate_project_settings(settings: &Metadata) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if let Some(value) = settings.get(OUTPUT_LANGUAGE_SETTING_KEY) {
        match value.as_str() {
            Some(raw) if OutputLanguage::parse(raw).is_some() => {}
            Some(_) => issues.push(ValidationIssue::body(
                format!("/settings/{OUTPUT_LANGUAGE_SETTING_KEY}"),
                "invalid_value",
                "Supported output languages are en and cs.",
            )),
            None => issues.push(ValidationIssue::body(
                format!("/settings/{OUTPUT_LANGUAGE_SETTING_KEY}"),
                "invalid_type",
                "Output language must be a string (en or cs).",
            )),
        }
    }
    issues
}

/// Project lifecycle status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    /// Active project accepting mutations.
    Active,
    /// Soft-archived read-only project.
    Archived,
}

/// Project membership role.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ProjectRole {
    /// Project settings, memberships, roles and agents.
    Manager,
    /// Developer/member: tasks, runs, review and captures.
    Member,
    /// Read-only plus capture/comment.
    Viewer,
    /// Tester: read plus test/capture flows.
    Tester,
}

/// Project-scoped agent-instance status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    /// Agent record is enabled.
    Active,
    /// Agent record is disabled.
    Disabled,
}

/// Project read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectView {
    /// Project id.
    pub id: ProjectId,
    /// Project name.
    pub name: String,
    /// Unique lowercase kebab-case slug.
    pub slug: String,
    /// Optional description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Lifecycle status.
    pub status: ProjectStatus,
    /// Archive timestamp when archived.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<Timestamp>,
    /// Default integration branch (defaults to `dev`).
    pub default_branch: String,
    /// Optional repository URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_url: Option<String>,
    /// Verify command stored as data (never executed by the server).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_command: Option<String>,
    /// Review/merge policy.
    pub review_policy: MergePolicy,
    /// Open project settings object.
    #[serde(default)]
    pub settings: Metadata,
    /// Creating account.
    pub created_by: AccountId,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// `POST /api/v1/projects` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProjectRequest {
    /// Project name.
    pub name: String,
    /// Optional slug; the server normalizes/derives it when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    /// Optional description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Default integration branch; defaults to `dev`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    /// Optional repository URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_url: Option<String>,
    /// Optional verify command stored as data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_command: Option<String>,
    /// Review/merge policy; defaults to `human_approval`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_policy: Option<MergePolicy>,
    /// Optional settings object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Metadata>,
}

impl Validate for CreateProjectRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/name", &self.name, MAX_PROJECT_NAME_CHARS);
        if let Some(slug) = self.slug.as_deref()
            && !is_valid_slug(slug)
        {
            issues.push(ValidationIssue::body(
                "/slug",
                "invalid_format",
                "Must be lowercase letters, digits and single hyphens.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/description",
            self.description.as_deref(),
            MAX_PROJECT_DESCRIPTION_CHARS,
        );
        validate_project_config(
            &mut issues,
            self.default_branch.as_deref(),
            self.repository_url.as_deref(),
            self.verify_command.as_deref(),
        );
        if let Some(settings) = &self.settings {
            issues.extend(validate_project_settings(settings));
        }
        issues
    }
}

/// `PATCH /api/v1/projects/{id}` request body.
///
/// Fields omitted are unchanged; nullable fields (`description`, `repository_url`,
/// `verify_command`) can be cleared with explicit `null`. `expected_revision` is an alternative to
/// `If-Match`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProjectRequest {
    /// New name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// New slug.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    /// New description; `Some(None)` clears it with explicit `null`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub description: Option<Option<String>>,
    /// New default branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    /// New repository URL; `Some(None)` clears it with explicit `null`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub repository_url: Option<Option<String>>,
    /// New verify command; `Some(None)` clears it with explicit `null`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub verify_command: Option<Option<String>>,
    /// New review policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_policy: Option<MergePolicy>,
    /// Replacement settings object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Metadata>,
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for UpdateProjectRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(name) = self.name.as_deref() {
            push_required_text(&mut issues, "/name", name, MAX_PROJECT_NAME_CHARS);
        }
        if let Some(slug) = self.slug.as_deref()
            && !is_valid_slug(slug)
        {
            issues.push(ValidationIssue::body(
                "/slug",
                "invalid_format",
                "Must be lowercase letters, digits and single hyphens.",
            ));
        }
        if let Some(Some(description)) = &self.description {
            push_optional_text(
                &mut issues,
                "/description",
                Some(description),
                MAX_PROJECT_DESCRIPTION_CHARS,
            );
        }
        if let Some(branch) = self.default_branch.as_deref()
            && !is_valid_branch_name(branch)
        {
            issues.push(ValidationIssue::body(
                "/default_branch",
                "invalid_format",
                "Must be a valid git branch name.",
            ));
        }
        if let Some(Some(url)) = &self.repository_url
            && !is_valid_repository_url(url)
        {
            issues.push(ValidationIssue::body(
                "/repository_url",
                "invalid_format",
                "Must be a supported repository URL.",
            ));
        }
        if matches!(self.verify_command, Some(Some(ref command)) if command.trim().is_empty()) {
            issues.push(ValidationIssue::body(
                "/verify_command",
                "required",
                "Must not be empty when provided.",
            ));
        }
        if let Some(settings) = &self.settings {
            issues.extend(validate_project_settings(settings));
        }
        let has_mutation = self.name.is_some()
            || self.slug.is_some()
            || self.description.is_some()
            || self.default_branch.is_some()
            || self.repository_url.is_some()
            || self.verify_command.is_some()
            || self.review_policy.is_some()
            || self.settings.is_some();
        if !has_mutation {
            issues.push(ValidationIssue::body(
                "",
                "required",
                "At least one mutable field must be provided.",
            ));
        }
        issues
    }
}

fn validate_project_config(
    issues: &mut Vec<ValidationIssue>,
    default_branch: Option<&str>,
    repository_url: Option<&str>,
    verify_command: Option<&str>,
) {
    if let Some(branch) = default_branch
        && !is_valid_branch_name(branch)
    {
        issues.push(ValidationIssue::body(
            "/default_branch",
            "invalid_format",
            "Must be a valid git branch name.",
        ));
    }
    if let Some(url) = repository_url
        && !is_valid_repository_url(url)
    {
        issues.push(ValidationIssue::body(
            "/repository_url",
            "invalid_format",
            "Must be a supported repository URL.",
        ));
    }
    if let Some(command) = verify_command
        && command.trim().is_empty()
    {
        issues.push(ValidationIssue::body(
            "/verify_command",
            "required",
            "Must not be empty when provided.",
        ));
    }
}

/// Optional project revision for archive, restore and soft delete.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArchiveProjectRequest {
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

/// Project list query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Optional status filter (`active` or `archived`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<ProjectStatus>,
    /// Optional text search.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
}

impl Validate for ProjectListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        push_optional_text(&mut issues, "/q", self.q.as_deref(), 200);
        issues
    }
}

/// Cursor page of projects.
pub type ProjectPage = CursorPage<ProjectView>;

/// Project membership read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MembershipView {
    /// Only this account may release new submissions to the queue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_approver_id: Option<AccountId>,
    /// Project id.
    pub project_id: ProjectId,
    /// Account id.
    pub account_id: AccountId,
    /// Project role.
    pub role: ProjectRole,
    /// Expanded account view when the response includes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<AccountView>,
    /// Account that granted the membership.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// `POST /api/v1/projects/{id}/memberships` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddMembershipRequest {
    /// Hold new submissions for the granting account to explicitly queue.
    #[serde(default)]
    pub require_task_approval: bool,
    /// Existing account id to add.
    pub account_id: AccountId,
    /// Project role to grant.
    pub role: ProjectRole,
}

/// `PATCH /api/v1/projects/{id}/memberships/{account_id}` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateMembershipRequest {
    /// True designates the caller; false disables the hold for future tasks. Omit to preserve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_task_approval: Option<bool>,
    /// New project role.
    pub role: ProjectRole,
}

/// Cursor page of memberships.
pub type MembershipPage = CursorPage<MembershipView>;

/// Project-scoped role definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RoleView {
    /// Role id.
    pub id: RoleId,
    /// Project id.
    pub project_id: ProjectId,
    /// Stable role key (`orchestrator`, `designer`, `programmer`, `reviewer`, `qa`, custom).
    pub key: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// True for seeded/system role definitions.
    pub is_system: bool,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// `POST /api/v1/projects/{id}/roles` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateRoleRequest {
    /// Role key (lowercase `snake_case`).
    pub key: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl Validate for CreateRoleRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let valid_key = !self.key.is_empty() && self.key.len() <= 64 && {
            let mut bytes = self.key.bytes();
            bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
                && bytes
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        };
        if !valid_key {
            issues.push(ValidationIssue::body(
                "/key",
                "invalid_format",
                "Must be lowercase snake_case starting with a letter.",
            ));
        }
        push_required_text(&mut issues, "/name", &self.name, MAX_PROJECT_NAME_CHARS);
        push_optional_text(
            &mut issues,
            "/description",
            self.description.as_deref(),
            MAX_PROJECT_DESCRIPTION_CHARS,
        );
        issues
    }
}

/// `PATCH /api/v1/projects/{id}/roles/{role_id}` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateRoleRequest {
    /// New display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// New description; `Some(None)` clears it with explicit `null`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub description: Option<Option<String>>,
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for UpdateRoleRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(name) = self.name.as_deref() {
            push_required_text(&mut issues, "/name", name, MAX_PROJECT_NAME_CHARS);
        }
        if let Some(Some(description)) = &self.description {
            push_optional_text(
                &mut issues,
                "/description",
                Some(description),
                MAX_PROJECT_DESCRIPTION_CHARS,
            );
        }
        if self.name.is_none() && self.description.is_none() {
            issues.push(ValidationIssue::body(
                "",
                "required",
                "At least one mutable field must be provided.",
            ));
        }
        issues
    }
}

/// Cursor page of project roles.
pub type RolePage = CursorPage<RoleView>;

/// Project-scoped agent instance read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentInstanceView {
    /// Agent instance id.
    pub id: AgentInstanceId,
    /// Project id.
    pub project_id: ProjectId,
    /// Referenced role id when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_id: Option<RoleId>,
    /// Referenced role key when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Agent instance name.
    pub name: String,
    /// Enabled/disabled status.
    pub status: AgentStatus,
    /// True for the seeded singleton system-managed Orchestrator agent.
    #[serde(default)]
    pub system_managed: bool,
    /// True when role/status/delete mutations are rejected as immutable.
    #[serde(default)]
    pub immutable: bool,
    /// Open configuration JSON.
    #[serde(default)]
    pub config: Metadata,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// `POST /api/v1/projects/{id}/agents` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateAgentRequest {
    /// Agent instance name.
    pub name: String,
    /// Referenced role id; provide `role_id` or `role_key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_id: Option<RoleId>,
    /// Referenced role key; provide `role_id` or `role_key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Optional config JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<Metadata>,
}

impl Validate for CreateAgentRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/name", &self.name, MAX_PROJECT_NAME_CHARS);
        if self.role_id.is_none() && self.role_key.is_none() {
            issues.push(ValidationIssue::body(
                "/role_id",
                "required",
                "Provide role_id or role_key.",
            ));
        }
        if let Some(key) = self.role_key.as_deref()
            && (key.is_empty() || key.len() > 64)
        {
            issues.push(ValidationIssue::body(
                "/role_key",
                "too_long",
                "Must be 1..=64 characters.",
            ));
        }
        issues
    }
}

/// `PATCH /api/v1/projects/{id}/agents/{agent_id}` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateAgentRequest {
    /// New name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// New role id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_id: Option<RoleId>,
    /// New role key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// New status (disable/enable). Disabling the system-managed Orchestrator is rejected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<AgentStatus>,
    /// Replacement config JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<Metadata>,
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for UpdateAgentRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(name) = self.name.as_deref() {
            push_required_text(&mut issues, "/name", name, MAX_PROJECT_NAME_CHARS);
        }
        if self.name.is_none()
            && self.role_id.is_none()
            && self.role_key.is_none()
            && self.status.is_none()
            && self.config.is_none()
        {
            issues.push(ValidationIssue::body(
                "",
                "required",
                "At least one mutable field must be provided.",
            ));
        }
        issues
    }
}

/// Cursor page of agent instances.
pub type AgentInstancePage = CursorPage<AgentInstanceView>;
