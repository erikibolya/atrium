//! Shared authorization policy and project visibility helpers (P1-04).
//!
//! This module is the single authoritative capability/role matrix for Atrium server routes.
//! Project handlers, token authorization (P1-05) and later domain modules must call
//! [`AccessPolicy`] instead of duplicating role checks.
//!
//! # Role model
//!
//! Global account roles are `owner`, `admin` and `member`. Global `owner`/`admin` accounts are
//! implicit administrators of every project (visibility and all project capabilities) even
//! without a membership row. Global `member` accounts see and act on a project only through
//! their project membership role.
//!
//! Project roles are `manager`, `member`, `viewer` and `tester`:
//!
//! - `manager`: project settings/budget/loop, memberships, roles and agents, plus all `member`
//!   capabilities (including knowledge approval).
//! - `member` (developer): read access plus task/run/review actions, artifact writes, capture
//!   writes, design writes/decisions and knowledge proposals.
//! - `viewer` and `tester`: read access plus capture/comment writes. Both are read-only for
//!   tasks/runs/design decisions in the P1 baseline; `tester` is kept as a distinct membership
//!   role for later test-focused capabilities.
//!
//! # Visibility and status order
//!
//! Authorization is evaluated in a fixed order:
//!
//! 1. **Visibility:** if the principal cannot see the project (global `member` without a
//!    membership), every resource in it returns `404 not_found` (never `403`).
//! 2. **Capability:** a visible project where the principal lacks the role capability returns
//!    `403 forbidden`.
//! 3. **Archive state:** an archived project allows reads and rejects every mutating capability
//!    with `409 conflict`; this check happens after the role check so unauthorized roles still
//!    receive `403`.
//!
//! The pure [`ProjectAccess`] decision is mapped to HTTP errors by the projects module.

use atrium_contracts::auth::GlobalRole;
use atrium_contracts::projects::{ProjectRole, ProjectStatus};

/// Global (non-project-scoped) administrative capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GlobalCapability {
    /// Create a new project; every active authenticated account may create projects and becomes
    /// the creator/manager membership.
    CreateProject,
    /// List and inspect all projects regardless of membership.
    ViewAllProjects,
    /// Administrative account/invite management (owner/admin routes; owner-only rules are
    /// enforced by the accounts module).
    ManageAccounts,
    /// Read the redacted audit event log.
    ReadAudit,
    /// Read registered worker records (Ops administration).
    ViewWorkers,
}

impl GlobalCapability {
    /// Every global capability in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::CreateProject,
        Self::ViewAllProjects,
        Self::ManageAccounts,
        Self::ReadAudit,
        Self::ViewWorkers,
    ];

    /// Returns a stable `snake_case` capability name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CreateProject => "create_project",
            Self::ViewAllProjects => "view_all_projects",
            Self::ManageAccounts => "manage_accounts",
            Self::ReadAudit => "read_audit",
            Self::ViewWorkers => "view_workers",
        }
    }
}

/// Project-scoped capability checked against the role matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Capability {
    /// Read project metadata/settings.
    ProjectRead,
    /// Update project name/slug/description/settings/default branch/repo/verify command/review
    /// policy.
    ProjectUpdate,
    /// Soft-archive the project.
    ProjectArchive,
    /// Change project budget configuration.
    ProjectBudgetManage,
    /// Change the project supervisor loop state (pause/resume/drain).
    ProjectLoopManage,
    /// Read project memberships.
    MembershipRead,
    /// Add, change and remove project memberships.
    MembershipManage,
    /// Read project-scoped role definitions.
    RoleRead,
    /// Create and update project-scoped role definitions.
    RoleManage,
    /// Read project-scoped agent instances.
    AgentRead,
    /// Create, update and disable project-scoped agent instances.
    AgentManage,
    /// Read the project realtime event stream.
    ProjectEventsRead,
    /// Read tasks, goals and task history.
    TaskRead,
    /// Create and edit tasks.
    TaskWrite,
    /// Queue/cancel tasks for execution.
    TaskQueue,
    /// Submit human review decisions for tasks/runs.
    TaskReview,
    /// Read runs and evidence.
    RunRead,
    /// Perform run actions (cancel/retry/merge approval actions).
    RunAction,
    /// Read artifacts and previews.
    ArtifactRead,
    /// Upload/write artifacts.
    ArtifactWrite,
    /// Read visual captures, rounds and annotations.
    CaptureRead,
    /// Submit visual captures and proof rounds.
    CaptureWrite,
    /// Post comments/notes on captures and design studies.
    CommentWrite,
    /// Read Design Studio studies/briefs/variants.
    DesignRead,
    /// Create and edit Design Studio studies/briefs/variants/comments.
    DesignWrite,
    /// Submit human Design Studio decisions.
    DesignDecide,
    /// Rebuild published previews or run a project recovery scan.
    DesignRebuild,
    /// Read project/role knowledge documents.
    KnowledgeRead,
    /// Propose knowledge documents (proposals never activate automatically).
    KnowledgePropose,
    /// Approve/activate or reject proposed knowledge documents.
    KnowledgeApprove,
    /// Read project environments, deployments, candidates and task deployment projections.
    EnvironmentRead,
    /// Trigger/cancel/rollback non-production deployments and create/promote beta candidates.
    EnvironmentDeploy,
    /// Approve production deployments and perform protected rollbacks.
    EnvironmentApprove,
    /// Create, update and delete environment configuration/provider references.
    EnvironmentManage,
}

impl Capability {
    /// Every project capability in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::ProjectRead,
        Self::ProjectUpdate,
        Self::ProjectArchive,
        Self::ProjectBudgetManage,
        Self::ProjectLoopManage,
        Self::MembershipRead,
        Self::MembershipManage,
        Self::RoleRead,
        Self::RoleManage,
        Self::AgentRead,
        Self::AgentManage,
        Self::ProjectEventsRead,
        Self::TaskRead,
        Self::TaskWrite,
        Self::TaskQueue,
        Self::TaskReview,
        Self::RunRead,
        Self::RunAction,
        Self::ArtifactRead,
        Self::ArtifactWrite,
        Self::CaptureRead,
        Self::CaptureWrite,
        Self::CommentWrite,
        Self::DesignRead,
        Self::DesignWrite,
        Self::DesignDecide,
        Self::DesignRebuild,
        Self::KnowledgeRead,
        Self::KnowledgePropose,
        Self::KnowledgeApprove,
        Self::EnvironmentRead,
        Self::EnvironmentDeploy,
        Self::EnvironmentApprove,
        Self::EnvironmentManage,
    ];

    /// Returns a stable `snake_case` capability name for audit/log context.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProjectRead => "project_read",
            Self::ProjectUpdate => "project_update",
            Self::ProjectArchive => "project_archive",
            Self::ProjectBudgetManage => "project_budget_manage",
            Self::ProjectLoopManage => "project_loop_manage",
            Self::MembershipRead => "membership_read",
            Self::MembershipManage => "membership_manage",
            Self::RoleRead => "role_read",
            Self::RoleManage => "role_manage",
            Self::AgentRead => "agent_read",
            Self::AgentManage => "agent_manage",
            Self::ProjectEventsRead => "project_events_read",
            Self::TaskRead => "task_read",
            Self::TaskWrite => "task_write",
            Self::TaskQueue => "task_queue",
            Self::TaskReview => "task_review",
            Self::RunRead => "run_read",
            Self::RunAction => "run_action",
            Self::ArtifactRead => "artifact_read",
            Self::ArtifactWrite => "artifact_write",
            Self::CaptureRead => "capture_read",
            Self::CaptureWrite => "capture_write",
            Self::CommentWrite => "comment_write",
            Self::DesignRead => "design_read",
            Self::DesignWrite => "design_write",
            Self::DesignDecide => "design_decide",
            Self::DesignRebuild => "design_rebuild",
            Self::KnowledgeRead => "knowledge_read",
            Self::KnowledgePropose => "knowledge_propose",
            Self::KnowledgeApprove => "knowledge_approve",
            Self::EnvironmentRead => "environment_read",
            Self::EnvironmentDeploy => "environment_deploy",
            Self::EnvironmentApprove => "environment_approve",
            Self::EnvironmentManage => "environment_manage",
        }
    }

    /// Returns true for capabilities that mutate project state.
    ///
    /// Archived projects allow only non-mutating capabilities; every mutating capability returns
    /// the archived conflict decision after the role check.
    #[must_use]
    pub const fn is_mutating(self) -> bool {
        !matches!(
            self,
            Self::ProjectRead
                | Self::MembershipRead
                | Self::RoleRead
                | Self::AgentRead
                | Self::ProjectEventsRead
                | Self::TaskRead
                | Self::RunRead
                | Self::ArtifactRead
                | Self::CaptureRead
                | Self::DesignRead
                | Self::KnowledgeRead
                | Self::EnvironmentRead
        )
    }
}

/// Visibility scope for project list queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectListScope {
    /// Global owner/admin: every project is visible; no membership join filter.
    AllProjects,
    /// Regular account: only projects with a membership row are visible.
    MemberProjects,
}

/// Result of authorizing a capability against a project.
///
/// The variants map directly to the HTTP policy in `docs/CONTRACTS.md` §3.3:
/// `Allow` permits the request, `Hidden` becomes `404 not_found`, `Forbidden` becomes
/// `403 forbidden`, and `Archived` becomes `409 conflict`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectAccess {
    /// The principal may perform the capability.
    Allow,
    /// The project is not visible to the principal (`404 not_found`).
    Hidden,
    /// The project is visible but the principal lacks the role capability (`403 forbidden`).
    Forbidden,
    /// The project is visible and the role is allowed, but the project is archived and the
    /// capability mutates state (`409 conflict`).
    Archived,
}

/// Central authorization policy and capability/role matrix.
///
/// All methods are pure; the type is a zero-sized namespace so handlers and services can call it
/// without storing duplicate matrices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AccessPolicy;

impl AccessPolicy {
    /// Returns true when the global role is an implicit project administrator (`owner`/`admin`).
    #[must_use]
    pub const fn is_global_admin(role: GlobalRole) -> bool {
        matches!(role, GlobalRole::Owner | GlobalRole::Admin)
    }

    /// Returns true when the global role may perform a global capability.
    #[must_use]
    pub const fn allows_global(role: GlobalRole, capability: GlobalCapability) -> bool {
        match capability {
            GlobalCapability::CreateProject => true,
            GlobalCapability::ViewAllProjects
            | GlobalCapability::ManageAccounts
            | GlobalCapability::ReadAudit
            | GlobalCapability::ViewWorkers => Self::is_global_admin(role),
        }
    }

    /// Returns true when a project membership role grants a capability, ignoring global roles.
    #[must_use]
    pub const fn project_role_can(role: ProjectRole, capability: Capability) -> bool {
        match role {
            ProjectRole::Manager => {
                Self::member_can(capability) || Self::manager_only_can(capability)
            }
            ProjectRole::Member => Self::member_can(capability),
            ProjectRole::Viewer | ProjectRole::Tester => Self::viewer_tester_can(capability),
        }
    }

    /// Returns true when the principal has the capability on a project it can see.
    ///
    /// This method does not encode visibility; callers that do not already know the project is
    /// visible should use [`Self::authorize`] instead.
    #[must_use]
    pub const fn can(
        global_role: GlobalRole,
        project_role: Option<ProjectRole>,
        capability: Capability,
    ) -> bool {
        if Self::is_global_admin(global_role) {
            return true;
        }
        match project_role {
            Some(role) => Self::project_role_can(role, capability),
            None => false,
        }
    }

    /// Returns true when the project is visible to the principal.
    ///
    /// Global `owner`/`admin` see every project; global `member` accounts see only projects where
    /// they hold a membership role, including archived projects.
    #[must_use]
    pub const fn can_view_project(
        global_role: GlobalRole,
        project_role: Option<ProjectRole>,
    ) -> bool {
        Self::is_global_admin(global_role) || project_role.is_some()
    }

    /// Returns the SQL visibility scope for a project list query.
    #[must_use]
    pub const fn project_list_scope(global_role: GlobalRole) -> ProjectListScope {
        if Self::is_global_admin(global_role) {
            ProjectListScope::AllProjects
        } else {
            ProjectListScope::MemberProjects
        }
    }

    /// Evaluates visibility, capability and archive state in binding order.
    ///
    /// Order:
    /// 1. invisible project -> [`ProjectAccess::Hidden`] (`404`);
    /// 2. missing role capability -> [`ProjectAccess::Forbidden`] (`403`);
    /// 3. archived project with a mutating capability -> [`ProjectAccess::Archived`] (`409`);
    /// 4. otherwise [`ProjectAccess::Allow`].
    #[must_use]
    pub const fn authorize(
        global_role: GlobalRole,
        project_role: Option<ProjectRole>,
        status: ProjectStatus,
        capability: Capability,
    ) -> ProjectAccess {
        if !Self::can_view_project(global_role, project_role) {
            return ProjectAccess::Hidden;
        }
        if !Self::can(global_role, project_role, capability) {
            return ProjectAccess::Forbidden;
        }
        if matches!(status, ProjectStatus::Archived) && capability.is_mutating() {
            return ProjectAccess::Archived;
        }
        ProjectAccess::Allow
    }

    const fn manager_only_can(capability: Capability) -> bool {
        matches!(
            capability,
            Capability::ProjectUpdate
                | Capability::ProjectArchive
                | Capability::ProjectBudgetManage
                | Capability::ProjectLoopManage
                | Capability::MembershipManage
                | Capability::RoleManage
                | Capability::AgentManage
                | Capability::DesignRebuild
                | Capability::KnowledgeApprove
                | Capability::EnvironmentApprove
                | Capability::EnvironmentManage
        )
    }

    const fn viewer_tester_can(capability: Capability) -> bool {
        matches!(
            capability,
            Capability::ProjectRead
                | Capability::MembershipRead
                | Capability::RoleRead
                | Capability::AgentRead
                | Capability::ProjectEventsRead
                | Capability::TaskRead
                | Capability::RunRead
                | Capability::ArtifactRead
                | Capability::CaptureRead
                | Capability::CaptureWrite
                | Capability::CommentWrite
                | Capability::DesignRead
                | Capability::KnowledgeRead
                | Capability::EnvironmentRead
        )
    }

    const fn member_can(capability: Capability) -> bool {
        Self::viewer_tester_can(capability)
            || matches!(
                capability,
                Capability::TaskWrite
                    | Capability::TaskQueue
                    | Capability::TaskReview
                    | Capability::RunAction
                    | Capability::ArtifactWrite
                    | Capability::DesignWrite
                    | Capability::DesignDecide
                    | Capability::KnowledgePropose
                    | Capability::EnvironmentDeploy
            )
    }
}
