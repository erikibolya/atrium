//! P1-04 pure authorization matrix tests.
//!
//! The expected capability sets below are the independent specification table: one explicit set
//! per project role plus global-role behavior, checked exhaustively for every capability and
//! every global role / project role / archive-state combination.

use std::collections::BTreeSet;

use atrium_contracts::auth::GlobalRole;
use atrium_contracts::projects::{ProjectRole, ProjectStatus};
use atrium_server::authz::{
    AccessPolicy, Capability, GlobalCapability, ProjectAccess, ProjectListScope,
};

const ALL_GLOBAL_ROLES: [GlobalRole; 3] =
    [GlobalRole::Owner, GlobalRole::Admin, GlobalRole::Member];
const ALL_PROJECT_ROLES: [ProjectRole; 4] = [
    ProjectRole::Manager,
    ProjectRole::Member,
    ProjectRole::Viewer,
    ProjectRole::Tester,
];

fn expected_viewer_tester_capabilities() -> BTreeSet<Capability> {
    use Capability::{
        AgentRead, ArtifactRead, CaptureRead, CaptureWrite, CommentWrite, DesignRead,
        EnvironmentRead, KnowledgeRead, MembershipRead, ProjectEventsRead, ProjectRead, RoleRead,
        RunRead, TaskRead,
    };
    [
        ProjectRead,
        MembershipRead,
        RoleRead,
        AgentRead,
        ProjectEventsRead,
        TaskRead,
        RunRead,
        ArtifactRead,
        CaptureRead,
        CaptureWrite,
        CommentWrite,
        DesignRead,
        EnvironmentRead,
        KnowledgeRead,
    ]
    .into_iter()
    .collect()
}

fn expected_member_capabilities() -> BTreeSet<Capability> {
    let mut set = expected_viewer_tester_capabilities();
    set.extend([
        Capability::TaskWrite,
        Capability::TaskQueue,
        Capability::TaskReview,
        Capability::RunAction,
        Capability::ArtifactWrite,
        Capability::DesignWrite,
        Capability::DesignDecide,
        Capability::KnowledgePropose,
        Capability::EnvironmentDeploy,
    ]);
    set
}

fn expected_manager_capabilities() -> BTreeSet<Capability> {
    let mut set = expected_member_capabilities();
    set.extend([
        Capability::ProjectUpdate,
        Capability::ProjectArchive,
        Capability::ProjectBudgetManage,
        Capability::ProjectLoopManage,
        Capability::MembershipManage,
        Capability::RoleManage,
        Capability::AgentManage,
        Capability::DesignRebuild,
        Capability::KnowledgeApprove,
        Capability::EnvironmentApprove,
        Capability::EnvironmentManage,
    ]);
    set
}

fn expected_role_capabilities(role: ProjectRole) -> BTreeSet<Capability> {
    match role {
        ProjectRole::Manager => expected_manager_capabilities(),
        ProjectRole::Member => expected_member_capabilities(),
        ProjectRole::Viewer | ProjectRole::Tester => expected_viewer_tester_capabilities(),
    }
}

fn expected_read_capabilities() -> BTreeSet<Capability> {
    Capability::ALL
        .iter()
        .copied()
        .filter(|capability| !capability.is_mutating())
        .collect()
}

#[test]
fn capability_catalog_is_complete_and_unique() {
    let names: BTreeSet<&str> = Capability::ALL
        .iter()
        .map(|capability| capability.as_str())
        .collect();
    assert_eq!(names.len(), Capability::ALL.len());
    let global_names: BTreeSet<&str> = GlobalCapability::ALL
        .iter()
        .map(|capability| capability.as_str())
        .collect();
    assert_eq!(global_names.len(), GlobalCapability::ALL.len());

    assert_eq!(
        expected_read_capabilities(),
        [
            Capability::ProjectRead,
            Capability::MembershipRead,
            Capability::RoleRead,
            Capability::AgentRead,
            Capability::ProjectEventsRead,
            Capability::TaskRead,
            Capability::RunRead,
            Capability::ArtifactRead,
            Capability::CaptureRead,
            Capability::DesignRead,
            Capability::EnvironmentRead,
            Capability::KnowledgeRead,
        ]
        .into_iter()
        .collect()
    );
}

#[test]
fn global_role_capability_matrix_is_exhaustive() {
    for global in ALL_GLOBAL_ROLES {
        assert_eq!(
            AccessPolicy::is_global_admin(global),
            matches!(global, GlobalRole::Owner | GlobalRole::Admin),
            "global admin classification for {global:?}"
        );
        for capability in GlobalCapability::ALL {
            let expected = matches!(*capability, GlobalCapability::CreateProject)
                || matches!(global, GlobalRole::Owner | GlobalRole::Admin);
            assert_eq!(
                AccessPolicy::allows_global(global, *capability),
                expected,
                "global {global:?} x {capability:?}"
            );
        }
    }
}

#[test]
fn project_role_matrix_is_exhaustive_for_every_global_role_and_capability() {
    for global in ALL_GLOBAL_ROLES {
        for project_role in std::iter::once(None).chain(ALL_PROJECT_ROLES.into_iter().map(Some)) {
            for capability in Capability::ALL {
                let expected = if matches!(global, GlobalRole::Owner | GlobalRole::Admin) {
                    true
                } else {
                    project_role
                        .is_some_and(|role| expected_role_capabilities(role).contains(capability))
                };
                assert_eq!(
                    AccessPolicy::can(global, project_role, *capability),
                    expected,
                    "can({global:?}, {project_role:?}, {capability:?})"
                );
            }
        }
    }
}

#[test]
fn project_role_only_matrix_matches_specification_table() {
    for role in ALL_PROJECT_ROLES {
        let expected = expected_role_capabilities(role);
        for capability in Capability::ALL {
            assert_eq!(
                AccessPolicy::project_role_can(role, *capability),
                expected.contains(capability),
                "project_role_can({role:?}, {capability:?})"
            );
        }
    }
    // Manager is a superset of member; member is a superset of viewer/tester.
    assert!(expected_viewer_tester_capabilities().is_subset(&expected_member_capabilities()));
    assert!(expected_member_capabilities().is_subset(&expected_manager_capabilities()));
}

#[test]
fn visibility_policy_hides_invisible_projects_before_capability_checks() {
    for global in ALL_GLOBAL_ROLES {
        for capability in Capability::ALL {
            for status in [ProjectStatus::Active, ProjectStatus::Archived] {
                let visible = AccessPolicy::can_view_project(global, None);
                assert_eq!(
                    visible,
                    matches!(global, GlobalRole::Owner | GlobalRole::Admin),
                    "visibility for {global:?}"
                );
                let access = AccessPolicy::authorize(global, None, status, *capability);
                if matches!(global, GlobalRole::Owner | GlobalRole::Admin) {
                    let expected = if status == ProjectStatus::Archived && capability.is_mutating()
                    {
                        ProjectAccess::Archived
                    } else {
                        ProjectAccess::Allow
                    };
                    assert_eq!(access, expected);
                } else {
                    assert_eq!(
                        access,
                        ProjectAccess::Hidden,
                        "non-member must be hidden, never forbidden ({global:?}, {capability:?})"
                    );
                }
            }
        }
    }
}

#[test]
fn forbidden_takes_precedence_over_archived_conflict() {
    for role in ALL_PROJECT_ROLES {
        let expected = expected_role_capabilities(role);
        for capability in Capability::ALL {
            let allowed = expected.contains(capability);
            let active = AccessPolicy::authorize(
                GlobalRole::Member,
                Some(role),
                ProjectStatus::Active,
                *capability,
            );
            let archived = AccessPolicy::authorize(
                GlobalRole::Member,
                Some(role),
                ProjectStatus::Archived,
                *capability,
            );
            if !allowed {
                assert_eq!(active, ProjectAccess::Forbidden, "{role:?} {capability:?}");
                assert_eq!(
                    archived,
                    ProjectAccess::Forbidden,
                    "{role:?} {capability:?}"
                );
            } else if capability.is_mutating() {
                assert_eq!(active, ProjectAccess::Allow, "{role:?} {capability:?}");
                assert_eq!(archived, ProjectAccess::Archived, "{role:?} {capability:?}");
            } else {
                assert_eq!(active, ProjectAccess::Allow, "{role:?} {capability:?}");
                assert_eq!(archived, ProjectAccess::Allow, "{role:?} {capability:?}");
            }
        }
    }
}

#[test]
fn archived_projects_allow_all_reads_and_reject_all_mutations_for_authorized_roles() {
    let read_capabilities = expected_read_capabilities();
    for global in ALL_GLOBAL_ROLES {
        for role in ALL_PROJECT_ROLES {
            for capability in Capability::ALL {
                let allowed = AccessPolicy::can(global, Some(role), *capability);
                let access = AccessPolicy::authorize(
                    global,
                    Some(role),
                    ProjectStatus::Archived,
                    *capability,
                );
                let expected = if !allowed {
                    ProjectAccess::Forbidden
                } else if read_capabilities.contains(capability) {
                    ProjectAccess::Allow
                } else {
                    ProjectAccess::Archived
                };
                assert_eq!(
                    access, expected,
                    "archived {global:?}/{role:?}/{capability:?}"
                );
            }
        }
    }
}

#[test]
fn list_scope_filters_global_admins_and_regular_members() {
    assert_eq!(
        AccessPolicy::project_list_scope(GlobalRole::Owner),
        ProjectListScope::AllProjects
    );
    assert_eq!(
        AccessPolicy::project_list_scope(GlobalRole::Admin),
        ProjectListScope::AllProjects
    );
    assert_eq!(
        AccessPolicy::project_list_scope(GlobalRole::Member),
        ProjectListScope::MemberProjects
    );
    assert!(AccessPolicy::can_view_project(
        GlobalRole::Member,
        Some(ProjectRole::Viewer)
    ));
    assert!(!AccessPolicy::can_view_project(GlobalRole::Member, None));
}

#[test]
fn project_creation_allowed_for_every_active_global_role_and_manager_has_member_capabilities() {
    for global in ALL_GLOBAL_ROLES {
        assert!(AccessPolicy::allows_global(
            global,
            GlobalCapability::CreateProject
        ));
    }
    for capability in expected_member_capabilities() {
        assert!(AccessPolicy::project_role_can(
            ProjectRole::Manager,
            capability
        ));
    }
    assert!(AccessPolicy::project_role_can(
        ProjectRole::Manager,
        Capability::MembershipManage
    ));
    assert!(!AccessPolicy::project_role_can(
        ProjectRole::Member,
        Capability::MembershipManage
    ));
    assert!(!AccessPolicy::project_role_can(
        ProjectRole::Viewer,
        Capability::TaskWrite
    ));
    assert!(!AccessPolicy::project_role_can(
        ProjectRole::Tester,
        Capability::DesignDecide
    ));
    assert!(AccessPolicy::project_role_can(
        ProjectRole::Viewer,
        Capability::CaptureWrite
    ));
    assert!(AccessPolicy::project_role_can(
        ProjectRole::Tester,
        Capability::CommentWrite
    ));
}
