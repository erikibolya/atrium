//! PostgreSQL row models and queries for projects, memberships, roles and agent instances.
//!
//! All queries are scoped by `project_id` (or the caller's membership join for project lists) so
//! cross-project isolation is enforced in SQL as well as by [`crate::authz::AccessPolicy`].

use atrium_contracts::auth::{AccountStatus, AccountView, GlobalRole};
use atrium_contracts::common::Metadata;
use atrium_contracts::domain::MergePolicy;
use atrium_contracts::ids::{AccountId, AgentInstanceId, ProjectId, RoleId};
use atrium_contracts::projects::{
    AgentInstanceView, AgentStatus, MembershipView, ProjectRole, ProjectStatus, ProjectView,
    RoleView,
};
use atrium_core::roles::ORCHESTRATOR_ROLE_KEY;
use serde_json::Value;
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::projects::http::{BASELINE_REVISION, database_error, timestamp_from_datetime};

/// Project row columns used by all project queries (table alias `p`).
pub const PROJECT_COLUMNS: &str = concat!(
    "p.id, p.name, p.slug, p.description, p.status, p.archived_at, p.default_branch, ",
    "p.repository_url, p.verify_command, p.review_policy, p.settings, p.created_by, ",
    "p.created_at, p.updated_at, p.revision"
);

/// Generation and rebuild can be queued before a worker command exists.
/// The caller holds the project lock. Any active job prevents deletion.
pub(crate) async fn pending_preview_job(
    conn: &mut PgConnection,
    project: Uuid,
) -> ApiResult<Option<(Uuid, String)>> {
    sqlx::query_as(
        "SELECT id,source FROM (
            SELECT id,created_at,'design_generation' AS source FROM design_generation_jobs
              WHERE project_id=$1 AND state IN ('queued','running')
            UNION ALL
            SELECT id,created_at,'design_render' FROM design_render_jobs
              WHERE project_id=$1 AND state IN ('queued','running')
            UNION ALL
            SELECT id,created_at,'preview_rebuild' FROM preview_rebuild_jobs
              WHERE project_id=$1 AND state IN ('queued','running')
         ) AS pending ORDER BY created_at,id LIMIT 1",
    )
    .bind(project)
    .fetch_optional(conn)
    .await
    .map_err(|error| database_error(&error))
}

/// Active role columns used by all role queries (table alias `r`).
pub const ROLE_COLUMNS: &str = concat!(
    "r.id, r.project_id, r.key, r.name, r.description, r.system, r.status, ",
    "r.team_id, r.required_capabilities, r.agent_name, r.model, r.prompt, r.permissions, ",
    "r.created_at, r.updated_at"
);

/// Agent instance columns used by all agent queries (table alias `a`, with a LEFT JOIN to
/// `roles` aliased `r` on `r.id = a.role_id AND r.project_id = a.project_id`).
///
/// `resolved_role_key` preserves compatibility with legacy rows that only have `role_id` set.
pub const AGENT_COLUMNS: &str = concat!(
    "a.id, a.project_id, a.role_id, a.role_key, COALESCE(a.role_key, r.key) AS resolved_role_key, ",
    "a.team_id, a.name, a.status, a.desk_index, a.model, a.avatar, a.config, a.system_managed, ",
    "a.created_at, a.updated_at"
);

/// Errors returned by the projects store with fixed, secret-free messages.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// PostgreSQL rejected or failed the query.
    #[error("failed to access project data")]
    Database(#[source] sqlx::Error),
    /// A stored row contained an unexpected enum value or column shape.
    #[error("stored project data is malformed")]
    CorruptRow,
}

impl From<sqlx::Error> for StoreError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Database(error) => database_error(&error),
            StoreError::CorruptRow => {
                crate::projects::http::internal_error("stored project data is malformed", &error)
            }
        }
    }
}

/// Stored project row.
#[derive(Debug, Clone)]
pub struct ProjectRow {
    pub id: Uuid,
    pub revision: u64,
    pub name: String,
    pub slug: String,
    pub description: String,
    pub status: ProjectStatus,
    pub archived_at: Option<OffsetDateTime>,
    pub default_branch: String,
    pub repository_url: Option<String>,
    pub verify_command: Option<String>,
    pub review_policy: MergePolicy,
    pub settings: Metadata,
    pub created_by: Uuid,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl ProjectRow {
    /// Converts the row into the wire project read model.
    pub fn to_view(&self) -> ApiResult<ProjectView> {
        let description = (!self.description.is_empty()).then(|| self.description.clone());
        let archived_at = self.archived_at.map(timestamp_from_datetime).transpose()?;
        Ok(ProjectView {
            id: ProjectId::from_uuid(self.id),
            name: self.name.clone(),
            slug: self.slug.clone(),
            description,
            status: self.status,
            archived_at,
            default_branch: self.default_branch.clone(),
            repository_url: self
                .repository_url
                .as_deref()
                .filter(|url| atrium_contracts::validation::is_valid_repository_url(url))
                .map(str::to_owned),
            verify_command: self.verify_command.clone(),
            review_policy: self.review_policy,
            settings: self.settings.clone(),
            created_by: AccountId::from_uuid(self.created_by),
            revision: self.revision,
            created_at: timestamp_from_datetime(self.created_at)?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
        })
    }
}

/// Stored account row used for expanded membership views.
#[derive(Debug, Clone)]
pub struct AccountRow {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub global_role: GlobalRole,
    pub status: AccountStatus,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl AccountRow {
    pub fn to_view(&self) -> ApiResult<AccountView> {
        Ok(AccountView {
            id: AccountId::from_uuid(self.id),
            email: self.email.clone(),
            display_name: self.display_name.clone(),
            global_role: self.global_role,
            status: self.status,
            revision: BASELINE_REVISION,
            created_at: timestamp_from_datetime(self.created_at)?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
        })
    }
}

/// Stored membership row optionally joined with the account record.
#[derive(Debug, Clone)]
pub struct MembershipRow {
    pub task_approver_id: Option<Uuid>,
    pub project_id: Uuid,
    pub account_id: Uuid,
    pub role: ProjectRole,
    pub created_by: Uuid,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub account: Option<AccountRow>,
}

impl MembershipRow {
    pub fn to_view(&self) -> ApiResult<MembershipView> {
        Ok(MembershipView {
            task_approver_id: self.task_approver_id.map(AccountId::from_uuid),
            project_id: ProjectId::from_uuid(self.project_id),
            account_id: AccountId::from_uuid(self.account_id),
            role: self.role,
            account: self.account.as_ref().map(AccountRow::to_view).transpose()?,
            created_by: Some(AccountId::from_uuid(self.created_by)),
            created_at: timestamp_from_datetime(self.created_at)?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
        })
    }
}

/// Stored project role definition row.
#[derive(Debug, Clone)]
pub struct RoleRow {
    pub id: Uuid,
    pub project_id: Uuid,
    pub key: String,
    pub name: String,
    pub description: String,
    pub system: bool,
    pub status: String,
    pub team_id: Option<Uuid>,
    pub required_capabilities: Vec<String>,
    pub agent_name: String,
    pub model: Option<String>,
    pub prompt: String,
    pub permissions: Metadata,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl RoleRow {
    pub fn to_view(&self) -> ApiResult<RoleView> {
        Ok(RoleView {
            id: RoleId::from_uuid(self.id),
            project_id: ProjectId::from_uuid(self.project_id),
            key: self.key.clone(),
            name: self.name.clone(),
            description: (!self.description.is_empty()).then(|| self.description.clone()),
            is_system: self.system,
            revision: BASELINE_REVISION,
            created_at: timestamp_from_datetime(self.created_at)?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
        })
    }
}

/// Stored agent instance row.
#[derive(Debug, Clone)]
pub struct AgentRow {
    pub id: Uuid,
    pub project_id: Uuid,
    pub role_id: Option<Uuid>,
    pub role_key: Option<String>,
    /// Role key resolved from `role_id` when a legacy row has no stored `role_key`.
    pub resolved_role_key: Option<String>,
    pub team_id: Option<Uuid>,
    pub name: String,
    pub status: AgentStatus,
    pub desk_index: Option<i32>,
    pub model: Option<String>,
    pub avatar: Option<String>,
    pub config: Metadata,
    pub system_managed: bool,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl AgentRow {
    /// Returns the effective role key, resolving legacy role_id-only rows through the role join.
    pub fn effective_role_key(&self) -> Option<&str> {
        self.role_key
            .as_deref()
            .or(self.resolved_role_key.as_deref())
    }

    pub fn is_immutable_orchestrator(&self) -> bool {
        self.system_managed && self.effective_role_key() == Some(ORCHESTRATOR_ROLE_KEY)
    }

    pub fn to_view(&self) -> ApiResult<AgentInstanceView> {
        Ok(AgentInstanceView {
            id: AgentInstanceId::from_uuid(self.id),
            project_id: ProjectId::from_uuid(self.project_id),
            role_id: self.role_id.map(RoleId::from_uuid),
            role_key: self.effective_role_key().map(str::to_owned),
            name: self.name.clone(),
            status: self.status,
            system_managed: self.system_managed,
            immutable: self.is_immutable_orchestrator(),
            config: self.config.clone(),
            revision: BASELINE_REVISION,
            created_at: timestamp_from_datetime(self.created_at)?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
        })
    }
}

pub fn parse_project_status(value: &str) -> Option<ProjectStatus> {
    match value {
        "active" => Some(ProjectStatus::Active),
        "archived" => Some(ProjectStatus::Archived),
        _ => None,
    }
}

pub fn parse_review_policy(value: &str) -> Option<MergePolicy> {
    match value {
        "human_approval" => Some(MergePolicy::HumanApproval),
        "full_autonomy" => Some(MergePolicy::FullAutonomy),
        _ => None,
    }
}

pub fn parse_project_role(value: &str) -> Option<ProjectRole> {
    match value {
        "manager" => Some(ProjectRole::Manager),
        "member" => Some(ProjectRole::Member),
        "viewer" => Some(ProjectRole::Viewer),
        "tester" => Some(ProjectRole::Tester),
        _ => None,
    }
}

pub fn parse_global_role(value: &str) -> Option<GlobalRole> {
    match value {
        "owner" => Some(GlobalRole::Owner),
        "admin" => Some(GlobalRole::Admin),
        "member" => Some(GlobalRole::Member),
        _ => None,
    }
}

pub fn parse_account_status(value: &str) -> Option<AccountStatus> {
    match value {
        "active" => Some(AccountStatus::Active),
        "disabled" => Some(AccountStatus::Disabled),
        _ => None,
    }
}

pub fn parse_agent_status(value: &str) -> Option<AgentStatus> {
    match value {
        "active" => Some(AgentStatus::Active),
        "disabled" => Some(AgentStatus::Disabled),
        _ => None,
    }
}

fn metadata_from_json(value: Json<Value>) -> Result<Metadata, StoreError> {
    match value.0 {
        Value::Object(map) => Ok(map),
        _ => Err(StoreError::CorruptRow),
    }
}

pub fn project_from_row(row: &PgRow) -> Result<ProjectRow, StoreError> {
    let status_raw: String = row.try_get("status")?;
    let status = parse_project_status(&status_raw).ok_or(StoreError::CorruptRow)?;
    let review_policy_raw: String = row.try_get("review_policy")?;
    let review_policy = parse_review_policy(&review_policy_raw).ok_or(StoreError::CorruptRow)?;
    let settings: Json<Value> = row.try_get("settings")?;
    Ok(ProjectRow {
        id: row.try_get("id")?,
        revision: u64::try_from(row.try_get::<i64, _>("revision")?)
            .map_err(|_| StoreError::CorruptRow)?,
        name: row.try_get("name")?,
        slug: row.try_get("slug")?,
        description: row.try_get("description")?,
        status,
        archived_at: row.try_get("archived_at")?,
        default_branch: row.try_get("default_branch")?,
        repository_url: row.try_get("repository_url")?,
        verify_command: row.try_get("verify_command")?,
        review_policy,
        settings: metadata_from_json(settings)?,
        created_by: row.try_get("created_by")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

pub fn account_from_row(row: &PgRow, id_column: Option<&str>) -> Result<AccountRow, StoreError> {
    let global_role_raw: String = row.try_get("global_role")?;
    let global_role = parse_global_role(&global_role_raw).ok_or(StoreError::CorruptRow)?;
    let status_raw: String = row.try_get("status")?;
    let status = parse_account_status(&status_raw).ok_or(StoreError::CorruptRow)?;
    let id = match id_column {
        Some(column) => row.try_get(column)?,
        None => row.try_get("id")?,
    };
    Ok(AccountRow {
        id,
        email: row.try_get("email")?,
        display_name: row.try_get("display_name")?,
        global_role,
        status,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

fn account_from_membership_row(row: &PgRow) -> Result<AccountRow, StoreError> {
    let global_role_raw: String = row.try_get("global_role")?;
    let global_role = parse_global_role(&global_role_raw).ok_or(StoreError::CorruptRow)?;
    let status_raw: String = row.try_get("account_status")?;
    let status = parse_account_status(&status_raw).ok_or(StoreError::CorruptRow)?;
    Ok(AccountRow {
        id: row.try_get("account_id")?,
        email: row.try_get("email")?,
        display_name: row.try_get("display_name")?,
        global_role,
        status,
        created_at: row.try_get("account_created_at")?,
        updated_at: row.try_get("account_updated_at")?,
    })
}

pub fn membership_from_joined_row(row: &PgRow) -> Result<MembershipRow, StoreError> {
    let role_raw: String = row.try_get("role")?;
    let role = parse_project_role(&role_raw).ok_or(StoreError::CorruptRow)?;
    Ok(MembershipRow {
        task_approver_id: row.try_get("task_approver_id")?,
        project_id: row.try_get("project_id")?,
        account_id: row.try_get("account_id")?,
        role,
        created_by: row.try_get("created_by")?,
        created_at: row.try_get("membership_created_at")?,
        updated_at: row.try_get("membership_updated_at")?,
        account: Some(account_from_membership_row(row)?),
    })
}

pub fn role_from_row(row: &PgRow) -> Result<RoleRow, StoreError> {
    let permissions: Json<Value> = row.try_get("permissions")?;
    Ok(RoleRow {
        id: row.try_get("id")?,
        project_id: row.try_get("project_id")?,
        key: row.try_get("key")?,
        name: row.try_get("name")?,
        description: row.try_get("description")?,
        system: row.try_get("system")?,
        status: row.try_get("status")?,
        team_id: row.try_get("team_id")?,
        required_capabilities: row.try_get("required_capabilities")?,
        agent_name: row.try_get("agent_name")?,
        model: row.try_get("model")?,
        prompt: row.try_get("prompt")?,
        permissions: metadata_from_json(permissions)?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

pub fn agent_from_row(row: &PgRow) -> Result<AgentRow, StoreError> {
    let status_raw: String = row.try_get("status")?;
    let status = parse_agent_status(&status_raw).ok_or(StoreError::CorruptRow)?;
    let config: Json<Value> = row.try_get("config")?;
    Ok(AgentRow {
        id: row.try_get("id")?,
        project_id: row.try_get("project_id")?,
        role_id: row.try_get("role_id")?,
        role_key: row.try_get("role_key")?,
        resolved_role_key: row.try_get("resolved_role_key")?,
        team_id: row.try_get("team_id")?,
        name: row.try_get("name")?,
        status,
        desk_index: row.try_get("desk_index")?,
        model: row.try_get("model")?,
        avatar: row.try_get("avatar")?,
        config: metadata_from_json(config)?,
        system_managed: row.try_get("system_managed")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

/// Loads a project and the caller's membership role using a LEFT JOIN (membership may be absent).
pub async fn fetch_project_with_role(
    connection: &mut PgConnection,
    project_id: Uuid,
    account_id: Uuid,
) -> Result<Option<(ProjectRow, Option<ProjectRole>)>, StoreError> {
    let sql = format!(
        "SELECT {PROJECT_COLUMNS}, m.role AS membership_role \
         FROM projects p \
         LEFT JOIN project_memberships m ON m.project_id = p.id AND m.account_id = $2 \
         WHERE p.id = $1 AND p.deleted_at IS NULL"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(account_id)
        .fetch_optional(connection)
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let project = project_from_row(&row)?;
    let membership_raw: Option<String> = row.try_get("membership_role")?;
    let project_role = match membership_raw {
        Some(raw) => Some(parse_project_role(&raw).ok_or(StoreError::CorruptRow)?),
        None => None,
    };
    Ok(Some((project, project_role)))
}

/// Locks a project row for a mutation transaction and returns its current state.
pub async fn lock_project(
    connection: &mut PgConnection,
    project_id: Uuid,
) -> Result<Option<ProjectRow>, StoreError> {
    let sql = format!(
        "SELECT {PROJECT_COLUMNS} FROM projects p \
         WHERE p.id = $1 AND p.deleted_at IS NULL FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_optional(connection)
        .await?;
    row.as_ref().map(project_from_row).transpose()
}

/// Fetches one account row by id.
pub async fn fetch_account(
    connection: &mut PgConnection,
    account_id: Uuid,
) -> Result<Option<AccountRow>, StoreError> {
    let row = sqlx::query(
        "SELECT id, email, display_name, global_role, status, created_at, updated_at \
         FROM accounts WHERE id = $1",
    )
    .bind(account_id)
    .fetch_optional(connection)
    .await?;
    row.as_ref()
        .map(|row| account_from_row(row, None))
        .transpose()
}

/// Fetches the caller's membership role inside a transaction after locking the project.
pub async fn fetch_membership_role(
    connection: &mut PgConnection,
    project_id: Uuid,
    account_id: Uuid,
) -> Result<Option<ProjectRole>, StoreError> {
    let row = sqlx::query(
        "SELECT role FROM project_memberships WHERE project_id = $1 AND account_id = $2",
    )
    .bind(project_id)
    .bind(account_id)
    .fetch_optional(connection)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let raw: String = row.try_get("role")?;
    Ok(Some(
        parse_project_role(&raw).ok_or(StoreError::CorruptRow)?,
    ))
}

pub const MEMBERSHIP_JOINED_COLUMNS: &str = concat!(
    "m.project_id, m.account_id, m.role, m.created_by, m.task_approver_id, ",
    "m.created_at AS membership_created_at, m.updated_at AS membership_updated_at, ",
    "a.email, a.display_name, a.global_role, a.status AS account_status, ",
    "a.created_at AS account_created_at, a.updated_at AS account_updated_at"
);

/// Fetches one membership joined with its expanded account view.
pub async fn fetch_membership_with_account(
    connection: &mut PgConnection,
    project_id: Uuid,
    account_id: Uuid,
) -> Result<Option<MembershipRow>, StoreError> {
    let sql = format!(
        "SELECT {MEMBERSHIP_JOINED_COLUMNS} \
         FROM project_memberships m JOIN accounts a ON a.id = m.account_id \
         WHERE m.project_id = $1 AND m.account_id = $2"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(account_id)
        .fetch_optional(connection)
        .await?;
    row.as_ref().map(membership_from_joined_row).transpose()
}

/// Fetches one active role definition scoped to the project.
pub async fn fetch_role(
    connection: &mut PgConnection,
    project_id: Uuid,
    role_id: Uuid,
) -> Result<Option<RoleRow>, StoreError> {
    let sql = format!(
        "SELECT {ROLE_COLUMNS} FROM roles r \
         WHERE r.project_id = $1 AND r.id = $2 AND r.status = 'active'"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(role_id)
        .fetch_optional(connection)
        .await?;
    row.as_ref().map(role_from_row).transpose()
}

/// Fetches one active role definition by key scoped to the project.
pub async fn fetch_role_by_key(
    connection: &mut PgConnection,
    project_id: Uuid,
    key: &str,
) -> Result<Option<RoleRow>, StoreError> {
    let sql = format!(
        "SELECT {ROLE_COLUMNS} FROM roles r \
         WHERE r.project_id = $1 AND r.key = $2 AND r.status = 'active' \
         ORDER BY (r.team_id IS NOT NULL), r.created_at ASC, r.id ASC LIMIT 1"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(key)
        .fetch_optional(connection)
        .await?;
    row.as_ref().map(role_from_row).transpose()
}

/// Fetches one active role definition by key, preferring the role scoped to `team_id`, then the
/// shared project role, and finally a role scoped to another team so callers can still report the
/// team mismatch explicitly instead of silently binding the wrong team's role.
pub async fn fetch_role_by_key_for_team(
    connection: &mut PgConnection,
    project_id: Uuid,
    key: &str,
    team_id: Option<Uuid>,
) -> Result<Option<RoleRow>, StoreError> {
    let sql = format!(
        "SELECT {ROLE_COLUMNS} FROM roles r \
         WHERE r.project_id = $1 AND r.key = $2 AND r.status = 'active' \
         ORDER BY CASE \
            WHEN r.team_id IS NOT NULL AND r.team_id = $3 THEN 0 \
            WHEN r.team_id IS NULL THEN 1 \
            ELSE 2 \
         END, r.created_at ASC, r.id ASC LIMIT 1"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(key)
        .bind(team_id)
        .fetch_optional(connection)
        .await?;
    row.as_ref().map(role_from_row).transpose()
}

/// Fetches one agent instance scoped to the project.
pub async fn fetch_agent(
    connection: &mut PgConnection,
    project_id: Uuid,
    agent_id: Uuid,
) -> Result<Option<AgentRow>, StoreError> {
    let sql = format!(
        "SELECT {AGENT_COLUMNS} FROM agent_instances a \
         LEFT JOIN roles r ON r.id = a.role_id AND r.project_id = a.project_id \
         WHERE a.project_id = $1 AND a.id = $2"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(agent_id)
        .fetch_optional(connection)
        .await?;
    row.as_ref().map(agent_from_row).transpose()
}

/// Counts project managers, optionally excluding one account.
pub async fn count_managers(
    connection: &mut PgConnection,
    project_id: Uuid,
    exclude_account_id: Option<Uuid>,
) -> Result<i64, StoreError> {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM project_memberships \
         WHERE project_id = $1 AND role = 'manager' \
           AND ($2::uuid IS NULL OR account_id <> $2)",
    )
    .bind(project_id)
    .bind(exclude_account_id)
    .fetch_one(connection)
    .await?;
    Ok(count)
}
