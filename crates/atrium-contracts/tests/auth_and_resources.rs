//! DTO round-trip and validation tests for auth, accounts, projects, tokens, tasks, runs and ops.

#![allow(clippy::too_many_lines)]

mod common;

use atrium_contracts::Validate;
use atrium_contracts::artifacts::ArtifactView;
use atrium_contracts::auth::*;
use atrium_contracts::common::{ActorRef, CursorPage, TokenUsage};
use atrium_contracts::design::{
    CreateDesignStudyRequest, DesignDecisionKind, DesignDecisionView, DesignStudyStatus,
    DesignStudyView, DesignVariantStatus, DesignVariantView,
};
use atrium_contracts::domain::{
    FailureClass, FailureReason, MergePolicy, ReviewFinding, ReviewFindingSeverity, ReviewVerdict,
    RunStatus, TaskKind, TaskStatus,
};
use atrium_contracts::ops::*;
use atrium_contracts::projects::*;
use atrium_contracts::reviews::*;
use atrium_contracts::runs::*;
use atrium_contracts::scopes::{Scope, is_known_scope_str, is_worker_scope};
use atrium_contracts::tasks::*;
use atrium_contracts::tokens::*;
use common::*;
use serde_json::{Map, json};

fn sample_account() -> AccountView {
    AccountView {
        id: id(ACCOUNT_ID),
        email: "user@example.test".to_owned(),
        display_name: "Fixture User".to_owned(),
        global_role: GlobalRole::Member,
        status: AccountStatus::Active,
        revision: 3,
        created_at: ts(CREATED_AT),
        updated_at: ts(UPDATED_AT),
    }
}

fn sample_project() -> ProjectView {
    ProjectView {
        id: id(PROJECT_ID),
        name: "Fixture Project".to_owned(),
        slug: "fixture-project".to_owned(),
        description: Some("Fixture description".to_owned()),
        status: ProjectStatus::Active,
        archived_at: None,
        default_branch: "dev".to_owned(),
        repository_url: Some("https://example.test/atrium/fixture.git".to_owned()),
        verify_command: Some("cargo test".to_owned()),
        review_policy: MergePolicy::HumanApproval,
        settings: Map::new(),
        created_by: id(ACCOUNT_ID),
        revision: 1,
        created_at: ts(CREATED_AT),
        updated_at: ts(UPDATED_AT),
    }
}

fn assert_roundtrip<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let json = serde_json::to_value(value).unwrap();
    let parsed: T = serde_json::from_value(json).unwrap();
    assert_eq!(&parsed, value);
}

#[test]
fn auth_session_and_login_roundtrip() {
    let account = sample_account();
    let session = AuthSessionView {
        account,
        principal: PrincipalView {
            kind: PrincipalKind::Session,
            account_id: Some(id(ACCOUNT_ID)),
            global_role: Some(GlobalRole::Member),
            scopes: Vec::new(),
            project_ids: Vec::new(),
            read_only: false,
            token_id: None,
            agent_token_id: None,
            worker_id: None,
        },
        csrf_token: Some("TEST_csrf_token_fixture".to_owned()),
        available_projects: vec![ProjectAccessView {
            id: id(PROJECT_ID),
            name: "Fixture Project".to_owned(),
            slug: "fixture-project".to_owned(),
            status: ProjectStatus::Active,
            role: Some(ProjectRole::Manager),
        }],
        session_id: None,
        expires_at: Some(ts(EXPIRES_AT)),
        server_time: ts(CREATED_AT),
    };
    assert_roundtrip(&session);
    let value = serde_json::to_value(&session).unwrap();
    assert_eq!(value["account"]["email"], "user@example.test");
    assert_eq!(value["csrf_token"], "TEST_csrf_token_fixture");
    assert!(value["principal"].get("token_id").is_none());
    let parsed: LoginResponse = serde_json::from_value(value).unwrap();
    assert_eq!(parsed, session);

    let login = LoginRequest {
        email: "user@example.test".to_owned(),
        password: "TEST password fixture".to_owned(),
    };
    assert_roundtrip(&login);
    assert!(login.validate().is_ok());

    let logout = LogoutRequest {};
    assert_roundtrip(&logout);
    let response = LogoutResponse { logged_out: true };
    assert_roundtrip(&response);

    let change = ChangePasswordRequest {
        current_password: "TEST old password".to_owned(),
        new_password: "TEST old password".to_owned(),
    };
    let issues = change.validate().unwrap_err();
    assert_eq!(issues[0].path, "/new_password");
    assert_eq!(issues[0].code, "conflict");
    assert!(serde_json::from_value::<LogoutRequest>(json!({"extra": 1})).is_err());
}

#[test]
fn account_and_invite_validation_and_views() {
    let create = CreateAccountRequest {
        email: "new@example.test".to_owned(),
        display_name: "New User".to_owned(),
        password: "TEST password fixture".to_owned(),
        global_role: Some(GlobalRole::Member),
    };
    assert_roundtrip(&create);
    assert!(create.validate().is_ok());
    assert!(
        serde_json::from_value::<CreateAccountRequest>(json!({
            "email": "new@example.test",
            "display_name": "New User",
            "password": "TEST password fixture",
            "extra": true
        }))
        .is_err()
    );

    let update = UpdateAccountRequest {
        display_name: Some("Updated".to_owned()),
        global_role: None,
        status: Some(AccountStatus::Disabled),
        expected_revision: Some(3),
    };
    assert_roundtrip(&update);
    assert!(update.validate().is_ok());
    let empty = UpdateAccountRequest::default();
    assert!(empty.validate().is_err());
    let value = serde_json::to_value(&update).unwrap();
    assert!(value.get("global_role").is_none());
    assert_eq!(value["status"], "disabled");

    let query = AccountListQuery {
        limit: Some(50),
        cursor: None,
        status: Some(AccountStatus::Active),
        global_role: None,
        q: Some("fixture".to_owned()),
    };
    assert_roundtrip(&query);
    assert!(query.validate().is_ok());

    let invite = InviteCreateRequest {
        email: "invitee@example.test".to_owned(),
        global_role: None,
        expires_in_ms: Some(604_800_000),
    };
    assert_roundtrip(&invite);
    assert!(invite.validate().is_ok());
    let bad_invite = InviteCreateRequest {
        email: "not-an-email".to_owned(),
        global_role: Some(GlobalRole::Member),
        expires_in_ms: Some(0),
    };
    let issues = bad_invite.validate().unwrap_err();
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].path, "/email");
    assert_eq!(issues[1].path, "/expires_in_ms");

    let invite_view = InviteView {
        id: id(INVITE_ID),
        email: "invitee@example.test".to_owned(),
        global_role: GlobalRole::Member,
        status: InviteStatus::Pending,
        created_by: Some(id(ACCOUNT_ID)),
        expires_at: ts(EXPIRES_AT),
        accepted_at: None,
        accepted_by: None,
        revoked_at: None,
        created_at: ts(CREATED_AT),
        updated_at: ts(UPDATED_AT),
    };
    assert_roundtrip(&invite_view);
    let created = InviteCreatedResponse {
        invite: invite_view.clone(),
        token: "TEST_invite_token_fixture".to_owned(),
        accept_url: "https://atrium.example.test/invite/TEST_invite_token_fixture".to_owned(),
    };
    assert_roundtrip(&created);
    let page: InvitePage = CursorPage::new(vec![invite_view], None);
    assert_roundtrip(&page);

    let accept = InviteAcceptRequest {
        token: "TEST_invite_token_fixture".to_owned(),
        display_name: "Invitee".to_owned(),
        password: "TEST password fixture".to_owned(),
    };
    assert!(accept.validate().is_ok());
    assert_roundtrip(&accept);
    let accepted = InviteAcceptResponse {
        account: sample_account(),
    };
    assert_roundtrip(&accepted);
}

#[test]
fn password_reset_dtos() {
    let forgot = ForgotPasswordRequest {
        email: "user@example.test".to_owned(),
    };
    assert!(forgot.validate().is_ok());
    assert_roundtrip(&forgot);
    let accepted = AcceptedResponse { accepted: true };
    assert_roundtrip(&accepted);

    let create = PasswordResetCreateRequest {
        expires_in_ms: Some(1_800_000),
    };
    assert!(create.validate().is_ok());
    assert_roundtrip(&create);
    assert!(
        PasswordResetCreateRequest {
            expires_in_ms: Some(0)
        }
        .validate()
        .is_err()
    );

    let reset_view = PasswordResetView {
        id: id(RESET_ID),
        account_id: id(ACCOUNT_ID),
        status: PasswordResetStatus::Pending,
        created_by: Some(id(ACCOUNT_ID)),
        expires_at: ts(EXPIRES_AT),
        used_at: None,
        revoked_at: None,
        created_at: ts(CREATED_AT),
    };
    assert_roundtrip(&reset_view);
    let created = PasswordResetCreatedResponse {
        password_reset: reset_view,
        token: "TEST_reset_token_fixture".to_owned(),
        reset_url: "https://atrium.example.test/reset/TEST_reset_token_fixture".to_owned(),
    };
    assert_roundtrip(&created);

    let reset = PasswordResetRequest {
        token: "TEST_reset_token_fixture".to_owned(),
        new_password: "TEST new password fixture".to_owned(),
    };
    assert!(reset.validate().is_ok());
    assert_roundtrip(&reset);
    let complete = PasswordResetCompleteResponse { ok: true };
    assert_roundtrip(&complete);
}

#[test]
fn project_and_settings_dtos() {
    let project = sample_project();
    assert_roundtrip(&project);
    let value = serde_json::to_value(&project).unwrap();
    assert_eq!(value["review_policy"], "human_approval");
    assert_eq!(value["default_branch"], "dev");
    assert_eq!(value["revision"], 1);
    assert!(value.get("archived_at").is_none());

    let create = CreateProjectRequest {
        name: "New Project".to_owned(),
        slug: Some("new-project".to_owned()),
        description: None,
        default_branch: Some("dev".to_owned()),
        repository_url: Some("https://example.test/repo.git".to_owned()),
        verify_command: Some("cargo test".to_owned()),
        review_policy: Some(MergePolicy::FullAutonomy),
        settings: None,
    };
    assert!(create.validate().is_ok());
    assert_roundtrip(&create);
    let bad = CreateProjectRequest {
        name: String::new(),
        slug: Some("Bad Slug".to_owned()),
        description: None,
        default_branch: Some("main..bad".to_owned()),
        repository_url: Some("ftp://example.test/repo".to_owned()),
        verify_command: Some("   ".to_owned()),
        review_policy: None,
        settings: None,
    };
    let issues = bad.validate().unwrap_err();
    let paths: Vec<&str> = issues.iter().map(|issue| issue.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "/default_branch",
            "/name",
            "/repository_url",
            "/slug",
            "/verify_command"
        ]
    );

    let update = UpdateProjectRequest {
        name: Some("Renamed".to_owned()),
        description: Some(None),
        repository_url: Some(None),
        verify_command: Some(Some("cargo test --all".to_owned())),
        expected_revision: Some(1),
        ..UpdateProjectRequest::default()
    };
    assert_roundtrip(&update);
    assert!(update.validate().is_ok());
    let value = serde_json::to_value(&update).unwrap();
    assert_eq!(value["description"], serde_json::Value::Null);
    assert_eq!(value["repository_url"], serde_json::Value::Null);
    assert_eq!(value["verify_command"], "cargo test --all");
    assert!(value.get("review_policy").is_none());
    assert!(serde_json::from_value::<UpdateProjectRequest>(json!({"unknown": true})).is_err());
    assert!(UpdateProjectRequest::default().validate().is_err());

    let archive = ArchiveProjectRequest {
        expected_revision: Some(1),
    };
    assert_roundtrip(&archive);
    let query = ProjectListQuery {
        limit: Some(50),
        cursor: None,
        status: Some(ProjectStatus::Active),
        q: None,
    };
    assert!(query.validate().is_ok());
    assert_roundtrip(&query);
    assert!(
        ProjectListQuery {
            limit: Some(0),
            ..ProjectListQuery::default()
        }
        .validate()
        .is_err()
    );
    let page: ProjectPage = CursorPage::from_items(vec![project]);
    assert_roundtrip(&page);
}

#[test]
fn membership_role_and_agent_dtos() {
    let membership = MembershipView {
        task_approver_id: None,
        project_id: id(PROJECT_ID),
        account_id: id(ACCOUNT_ID),
        role: ProjectRole::Manager,
        account: Some(sample_account()),
        created_by: Some(id(ACCOUNT_ID)),
        created_at: ts(CREATED_AT),
        updated_at: ts(UPDATED_AT),
    };
    assert_roundtrip(&membership);
    let add = AddMembershipRequest {
        require_task_approval: true,
        account_id: id(ACCOUNT2_ID),
        role: ProjectRole::Member,
    };
    assert_roundtrip(&add);
    let update = UpdateMembershipRequest {
        require_task_approval: None,
        role: ProjectRole::Viewer,
    };
    assert_roundtrip(&update);
    let page: MembershipPage = CursorPage::from_items(vec![membership]);
    assert_roundtrip(&page);

    let role = RoleView {
        id: id(ROLE_ID),
        project_id: id(PROJECT_ID),
        key: "programmer".to_owned(),
        name: "Programmer".to_owned(),
        description: Some("Builds tasks".to_owned()),
        is_system: true,
        revision: 2,
        created_at: ts(CREATED_AT),
        updated_at: ts(UPDATED_AT),
    };
    assert_roundtrip(&role);
    let create_role = CreateRoleRequest {
        key: "reviewer_custom".to_owned(),
        name: "Custom Reviewer".to_owned(),
        description: None,
    };
    assert!(create_role.validate().is_ok());
    assert_roundtrip(&create_role);
    assert!(
        CreateRoleRequest {
            key: "Bad Key".to_owned(),
            name: String::new(),
            description: None,
        }
        .validate()
        .is_err()
    );
    let update_role = UpdateRoleRequest {
        name: Some("Renamed".to_owned()),
        description: Some(None),
        expected_revision: Some(2),
    };
    assert!(update_role.validate().is_ok());
    assert_roundtrip(&update_role);
    assert_roundtrip(&RolePage::from_items(vec![role]));

    let agent = AgentInstanceView {
        id: id(AGENT_INSTANCE_ID),
        project_id: id(PROJECT_ID),
        role_id: Some(id(ROLE_ID)),
        role_key: Some("programmer".to_owned()),
        name: "Builder".to_owned(),
        status: AgentStatus::Active,
        system_managed: false,
        immutable: false,
        config: Map::new(),
        revision: 1,
        created_at: ts(CREATED_AT),
        updated_at: ts(UPDATED_AT),
    };
    assert_roundtrip(&agent);
    let create_agent = CreateAgentRequest {
        name: "Builder".to_owned(),
        role_id: Some(id(ROLE_ID)),
        role_key: None,
        config: None,
    };
    assert!(create_agent.validate().is_ok());
    assert_roundtrip(&create_agent);
    assert!(
        CreateAgentRequest {
            name: "Builder".to_owned(),
            role_id: None,
            role_key: None,
            config: None,
        }
        .validate()
        .is_err()
    );
    let update_agent = UpdateAgentRequest {
        status: Some(AgentStatus::Disabled),
        expected_revision: Some(1),
        ..UpdateAgentRequest::default()
    };
    assert!(update_agent.validate().is_ok());
    assert_roundtrip(&update_agent);
    assert_roundtrip(&AgentInstancePage::from_items(vec![agent]));
}

#[test]
fn scope_catalog_and_token_dtos_show_secret_once() {
    assert!(is_known_scope_str("project:read"));
    assert!(is_known_scope_str("project:*"));
    assert!(is_known_scope_str("acceptance:verify"));
    assert!(!is_known_scope_str("acceptance:*"));
    assert!(is_known_scope_str("worker:result"));
    assert!(!is_known_scope_str("project:destroy"));
    assert!(!is_known_scope_str("nonsense"));
    let scope = Scope::parse("task:write").unwrap();
    assert_eq!(scope.resource(), "task");
    assert_eq!(scope.action(), "write");
    assert!(scope.is_known());
    assert!(scope.is_mutating());
    assert!(!Scope::parse("task:read").unwrap().is_mutating());
    assert!(is_worker_scope(&Scope::parse("worker:claim").unwrap()));
    assert!(!is_worker_scope(&scope));
    assert!(Scope::parse("bad").is_err());
    assert!(Scope::parse("Upper:read").is_err());
    assert!(Scope::parse("task:READ").is_err());
    assert!(Scope::parse("task:write:extra").is_err());
    assert!(Scope::parse("worker:*").unwrap().is_worker());
}

#[test]
fn pat_and_agent_token_requests_validate() {
    let create = CreateTokenRequest {
        name: "CLI Fixture".to_owned(),
        scopes: vec![
            Scope::parse("project:read").unwrap(),
            Scope::parse("task:write").unwrap(),
        ],
        project_ids: vec![id(PROJECT_ID)],
        team_ids: vec![],
        read_only: Some(false),
        expires_at: Some(ts(EXPIRES_AT)),
    };
    assert!(create.validate().is_ok());
    assert_roundtrip(&create);

    let bad = CreateTokenRequest {
        name: String::new(),
        scopes: vec![Scope::parse("worker:claim").unwrap()],
        project_ids: vec![id(PROJECT_ID), id(PROJECT_ID)],
        team_ids: vec![],
        read_only: None,
        expires_at: None,
    };
    let issues = bad.validate().unwrap_err();
    assert!(issues.iter().any(|issue| issue.path == "/name"));
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/scopes/0" && issue.code == "invalid_enum")
    );
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/project_ids/1" && issue.code == "duplicate")
    );
    let empty_allowlist = CreateTokenRequest {
        name: "No Projects".to_owned(),
        scopes: vec![Scope::parse("project:read").unwrap()],
        project_ids: Vec::new(),
        team_ids: vec![],
        read_only: None,
        expires_at: None,
    };
    assert!(
        empty_allowlist
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/project_ids" && issue.code == "required")
    );

    let agent_create = CreateAgentTokenRequest {
        name: "Worker Token".to_owned(),
        scopes: vec![
            Scope::parse("worker:register").unwrap(),
            Scope::parse("worker:claim").unwrap(),
        ],
        project_ids: vec![id(PROJECT_ID)],
        team_ids: vec![],
        worker_id: Some(id(WORKER_ID)),
        expires_at: Some(ts(EXPIRES_AT)),
    };
    assert!(agent_create.validate().is_ok());
    assert_roundtrip(&agent_create);
    let bad_agent = CreateAgentTokenRequest {
        name: "Bad Worker Token".to_owned(),
        scopes: vec![Scope::parse("project:read").unwrap()],
        project_ids: vec![id(PROJECT_ID)],
        team_ids: vec![],
        worker_id: None,
        expires_at: None,
    };
    assert!(bad_agent.validate().is_err());

    let rotate = RotateTokenRequest {};
    assert_roundtrip(&rotate);
    assert!(serde_json::from_value::<RotateTokenRequest>(json!({"x": 1})).is_err());
    let query = PatListQuery {
        limit: Some(100),
        cursor: None,
        include_revoked: Some(true),
    };
    assert!(query.validate().is_ok());
    assert!(
        PatListQuery {
            limit: Some(201),
            ..PatListQuery::default()
        }
        .validate()
        .is_err()
    );
    assert!(
        AgentTokenListQuery {
            limit: Some(0),
            ..AgentTokenListQuery::default()
        }
        .validate()
        .is_err()
    );

    let pat = PersonalAccessTokenView {
        id: id(PAT_ID),
        account_id: id(ACCOUNT_ID),
        name: "CLI Fixture".to_owned(),
        token_prefix: "atr_pat_TEST".to_owned(),
        scopes: vec![Scope::parse("project:read").unwrap()],
        project_ids: vec![id(PROJECT_ID)],
        team_ids: vec![],
        read_only: true,
        expires_at: Some(ts(EXPIRES_AT)),
        last_used_at: None,
        revoked_at: None,
        created_at: ts(CREATED_AT),
        updated_at: ts(UPDATED_AT),
    };
    assert_roundtrip(&pat);
    let pat_view_json = serde_json::to_string(&pat).unwrap();
    assert!(!pat_view_json.contains(FAKE_PAT_TOKEN));
    assert!(!pat_view_json.contains("token_hash"));
    let pat_created = PatCreateResponse {
        token: FAKE_PAT_TOKEN.to_owned(),
        pat,
    };
    assert_roundtrip(&pat_created);
    let pat_created_json = serde_json::to_string(&pat_created).unwrap();
    assert!(pat_created_json.contains(FAKE_PAT_TOKEN));
    assert_roundtrip(&PatRevokeResponse {
        pat: pat_created.pat,
    });
    assert_roundtrip(&PatPage::from_items(Vec::new()));

    let agent_token = AgentTokenView {
        id: id(AGENT_TOKEN_ID),
        name: "Worker Token".to_owned(),
        token_prefix: "atr_agt_TEST".to_owned(),
        scopes: vec![Scope::parse("worker:claim").unwrap()],
        project_ids: vec![id(PROJECT_ID)],
        team_ids: vec![],
        worker_id: Some(id(WORKER_ID)),
        expires_at: Some(ts(EXPIRES_AT)),
        last_used_at: None,
        revoked_at: None,
        created_by: id(ACCOUNT_ID),
        created_at: ts(CREATED_AT),
        updated_at: ts(UPDATED_AT),
    };
    assert_roundtrip(&agent_token);
    let agent_view_json = serde_json::to_string(&agent_token).unwrap();
    assert!(!agent_view_json.contains(FAKE_AGENT_TOKEN));
    assert!(!agent_view_json.contains("token_hash"));
    let agent_created = AgentTokenCreateResponse {
        token: FAKE_AGENT_TOKEN.to_owned(),
        agent_token,
    };
    assert_roundtrip(&agent_created);
    assert!(
        serde_json::to_string(&agent_created)
            .unwrap()
            .contains(FAKE_AGENT_TOKEN)
    );
    assert_roundtrip(&AgentTokenRevokeResponse {
        agent_token: agent_created.agent_token,
    });
    assert_roundtrip(&AgentTokenPage::from_items(Vec::new()));
}

#[test]
fn task_dtos_and_goal_summary() {
    let task = TaskView {
        id: id(TASK_ID),
        project_id: id(PROJECT_ID),
        parent_id: None,
        team_id: None,
        required_capabilities: vec![],
        depends_on_task_ids: vec![],
        title: "Implement contracts".to_owned(),
        description: Some("Fixture task".to_owned()),
        kind: TaskKind::Implementation,
        status: TaskStatus::Ready,
        priority: 10,
        role_key: Some("programmer".to_owned()),
        acceptance_criteria: Some("Tests pass".to_owned()),
        retry_guidance: None,
        attempts_used: 1,
        max_attempts: 3,
        infrastructure_attempts: 0,
        last_feedback_signature: None,
        same_signature_streak: 0,
        needs_attention_reason: None,
        branch_name: Some("atrium/task-fixture".to_owned()),
        autonomy_session_id: None,
        autonomy_proposal_id: None,
        autonomy_scope: None,
        created_by: Some(id(ACCOUNT_ID)),
        created_by_name: None,
        pending_approver_id: None,
        updated_by: Some(id(ACCOUNT_ID)),
        revision: 4,
        created_at: ts(CREATED_AT),
        updated_at: ts(UPDATED_AT),
    };
    assert_roundtrip(&task);

    let create = CreateTaskRequest {
        title: "New task".to_owned(),
        description: None,
        kind: Some(TaskKind::VisualTask),
        priority: Some(5),
        parent_id: None,
        team_id: None,
        required_capabilities: vec![],
        acceptance_criteria: Some("Visible proof".to_owned()),
        retry_guidance: None,
        role_key: Some("programmer".to_owned()),
        depends_on_task_ids: vec![],
    };
    assert!(create.validate().is_ok());
    assert_roundtrip(&create);
    assert!(
        serde_json::from_value::<CreateTaskRequest>(json!({
            "title": "x",
            "extra": 1
        }))
        .is_err()
    );
    let bad_create = CreateTaskRequest {
        title: String::new(),
        description: Some("x".repeat(16_001)),
        kind: None,
        priority: Some(2_000_000),
        parent_id: None,
        team_id: None,
        required_capabilities: vec![],
        acceptance_criteria: None,
        retry_guidance: None,
        role_key: Some("x".repeat(65)),
        depends_on_task_ids: vec![],
    };
    let issues = bad_create.validate().unwrap_err();
    assert!(issues.iter().any(|issue| issue.path == "/title"));
    assert!(issues.iter().any(|issue| issue.path == "/description"));
    assert!(issues.iter().any(|issue| issue.path == "/priority"));

    let dependency = id(TASK_ID);
    let mut with_dependency = create.clone();
    with_dependency.depends_on_task_ids = vec![dependency];
    assert!(with_dependency.validate().is_ok());
    let roundtripped: CreateTaskRequest =
        serde_json::from_value(serde_json::to_value(&with_dependency).unwrap()).unwrap();
    assert_eq!(roundtripped.depends_on_task_ids, vec![dependency]);
    let missing_default: CreateTaskRequest =
        serde_json::from_value(json!({"title": "No deps"})).unwrap();
    assert_eq!(
        missing_default.depends_on_task_ids,
        [] as [atrium_contracts::TaskId; 0]
    );
    let duplicate_dependencies = CreateTaskRequest {
        depends_on_task_ids: vec![dependency, dependency],
        ..create.clone()
    };
    let issues = duplicate_dependencies.validate().unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/depends_on_task_ids/1" && issue.code == "duplicate")
    );
    let too_many_dependencies = CreateTaskRequest {
        depends_on_task_ids: (0..=atrium_contracts::tasks::MAX_TASK_DEPENDENCIES)
            .map(|_| dependency)
            .collect(),
        ..create.clone()
    };
    assert!(too_many_dependencies.validate().is_err());

    let update = UpdateTaskRequest {
        title: Some("Renamed".to_owned()),
        description: Some(None),
        priority: Some(7),
        parent_id: None,
        team_id: None,
        required_capabilities: None,
        acceptance_criteria: None,
        retry_guidance: None,
        role_key: Some(None),
        depends_on_task_ids: None,
        expected_revision: Some(4),
    };
    assert!(update.validate().is_ok());
    assert_roundtrip(&update);
    let value = serde_json::to_value(&update).unwrap();
    assert_eq!(value["description"], serde_json::Value::Null);
    assert!(value.get("parent_id").is_none());
    assert!(value.get("depends_on_task_ids").is_none());
    assert!(UpdateTaskRequest::default().validate().is_err());
    let clear_dependencies: UpdateTaskRequest =
        serde_json::from_value(json!({"depends_on_task_ids": null})).unwrap();
    assert_eq!(clear_dependencies.depends_on_task_ids, Some(None));
    assert!(clear_dependencies.validate().is_ok());
    let set_dependencies: UpdateTaskRequest =
        serde_json::from_value(json!({"depends_on_task_ids": [dependency]})).unwrap();
    assert_eq!(
        set_dependencies.depends_on_task_ids,
        Some(Some(vec![dependency]))
    );
    assert!(set_dependencies.validate().is_ok());
    let duplicate_update = UpdateTaskRequest {
        depends_on_task_ids: Some(Some(vec![dependency, dependency])),
        ..UpdateTaskRequest::default()
    };
    assert!(duplicate_update.validate().is_err());

    let query = TaskListQuery {
        limit: Some(50),
        cursor: Some("abc".to_owned()),
        status: vec![TaskStatus::Ready, TaskStatus::Running],
        kind: vec![TaskKind::Implementation],
        parent_id: Some(id(TASK_ID)),
        team_id: None,
        priority: Some(10),
        q: Some("contracts".to_owned()),
        sort: Some("created_at:desc".to_owned()),
        created_after: Some(ts(CREATED_AT)),
        created_before: Some(ts(UPDATED_AT)),
    };
    assert!(query.validate().is_ok());
    assert_roundtrip(&query);
    let value = serde_json::to_value(&query).unwrap();
    assert_eq!(value["status"], json!(["ready", "running"]));
    assert!(
        TaskListQuery {
            limit: Some(201),
            ..TaskListQuery::default()
        }
        .validate()
        .is_err()
    );

    assert_roundtrip(&TaskPage::from_items(vec![task]));
    let goal = GoalSummaryView {
        task_id: id(TASK_ID),
        project_id: id(PROJECT_ID),
        status: TaskStatus::Ready,
        derived_status: TaskStatus::Backlog,
        child_count: 3,
        open_child_count: 2,
        closed_child_count: 1,
    };
    assert_roundtrip(&goal);

    let queue = TaskQueueRequest {
        expected_revision: Some(4),
    };
    assert_roundtrip(&queue);
    let cancel = TaskCancelRequest {
        reason: Some("Duplicate".to_owned()),
        expected_revision: Some(4),
    };
    assert!(cancel.validate().is_ok());
    assert_roundtrip(&cancel);
    let queue_response = TaskQueueResponse {
        task: TaskView {
            status: TaskStatus::Ready,
            ..TaskView::clone_from_fixture()
        },
    };
    assert_roundtrip(&queue_response);
    let cancel_response = TaskCancelResponse {
        task: queue_response.task,
    };
    assert_roundtrip(&cancel_response);
}

trait TaskFixture {
    fn clone_from_fixture() -> Self;
}

impl TaskFixture for TaskView {
    fn clone_from_fixture() -> Self {
        TaskView {
            id: id(TASK_ID),
            project_id: id(PROJECT_ID),
            parent_id: None,
            team_id: None,
            required_capabilities: vec![],
            depends_on_task_ids: vec![],
            title: "Implement contracts".to_owned(),
            description: None,
            kind: TaskKind::Implementation,
            status: TaskStatus::Backlog,
            priority: 0,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            attempts_used: 0,
            max_attempts: 3,
            infrastructure_attempts: 0,
            last_feedback_signature: None,
            same_signature_streak: 0,
            needs_attention_reason: None,
            branch_name: None,
            autonomy_session_id: None,
            autonomy_proposal_id: None,
            autonomy_scope: None,
            created_by: None,
            created_by_name: None,
            pending_approver_id: None,
            updated_by: None,
            revision: 1,
            created_at: ts(CREATED_AT),
            updated_at: ts(CREATED_AT),
        }
    }
}

#[test]
fn run_review_artifact_loop_audit_health_dtos() {
    let run = RunView {
        agent_model: Some("deepseek/deepseek-flash".to_owned()),
        agent_model_source: Some("global_default".to_owned()),
        agent_team_id: Some(TEAM_ID.to_owned()),
        reviewer_model: Some("openai/gpt-6.3-astra#high".to_owned()),
        reviewer_model_source: Some("global_default".to_owned()),
        reviewer_agent_id: Some(AGENT_INSTANCE_ID.to_owned()),
        reviewer_team_id: Some(TEAM_ID.to_owned()),

        id: id(RUN_ID),
        task_id: id(TASK_ID),
        project_id: id(PROJECT_ID),
        attempt_number: 1,
        worker_id: Some(id(WORKER_ID)),
        agent_id: None,
        temporary_agent_id: None,
        status: RunStatus::Running,
        failure_class: None,
        failure_reason: None,
        branch_name: Some("atrium/task-fixture".to_owned()),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("9f2c1ab".to_owned()),
        head_commit: None,
        merge_commit: None,
        merge_evidence_held_at: None,
        agent_released_at: None,
        verify_command: Some("cargo test".to_owned()),
        verify_exit_code: None,
        verify_output: None,
        verify_timed_out: Some(true),
        verify_duration_ms: Some(0),
        verify_output_truncated: Some(false),
        usage: Some(TokenUsage {
            input_tokens: 100,
            output_tokens: 50,
            cost_micros: 1200,
        }),
        usage_status: Some(RunUsageStatus {
            input_tokens: UsageCompleteness::Known,
            output_tokens: UsageCompleteness::Partial,
            cost_micros: UsageCompleteness::Partial,
        }),
        escalation: Some(RunEscalationView {
            reason: "new_hypothesis_after_substantive_failure".to_owned(),
            failure_reason: Some(FailureReason::VerifyFailed),
            hypothesis: "verify: parser test".to_owned(),
            model: "anthropic/claude-opus-4".to_owned(),
            estimated_cost_micros: 500_000,
            trigger_run_id: Some(id(RUN_ID)),
        }),
        started_at: Some(ts(CREATED_AT)),
        finished_at: None,
        created_at: ts(CREATED_AT),
        updated_at: ts(UPDATED_AT),
        revision: 2,
    };
    assert_roundtrip(&run);
    let mut legacy = serde_json::to_value(&run).unwrap();
    assert_eq!(legacy["usage_status"]["output_tokens"], "partial");
    for field in [
        "usage_status",
        "verify_timed_out",
        "verify_duration_ms",
        "verify_output_truncated",
    ] {
        legacy.as_object_mut().unwrap().remove(field);
    }
    let restored: RunView = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(serde_json::to_value(restored).unwrap(), legacy);

    let decision = ReviewDecisionView {
        id: id(REVIEW_DECISION_ID),
        run_id: id(RUN_ID),
        task_id: id(TASK_ID),
        source: ReviewDecisionSource::ReviewerAgent,
        actor_account_id: None,
        verdict: ReviewDecisionVerdict::Reject,
        feedback: Some("Fix the failing test".to_owned()),
        feedback_signature: Some("a".repeat(64)),
        findings: vec![ReviewFinding {
            file: "src/lib.rs".to_owned(),
            line: Some(12),
            severity: ReviewFindingSeverity::Blocker,
            message: "Tests fail".to_owned(),
        }],
        policy_snapshot: Map::new(),
        created_at: ts(CREATED_AT),
    };
    assert_roundtrip(&decision);
    let summary = ReviewSummaryView {
        awaiting_human: false,
        latest_decision: Some(decision.clone()),
        reviewer_verdict: Some(ReviewVerdict::Reject),
        reviewer_findings: decision.findings.clone(),
        reviewer_feedback: decision.feedback.clone(),
        feedback_signature: decision.feedback_signature.clone(),
    };
    assert_roundtrip(&summary);

    let evidence = RunEvidenceView {
        run_id: id(RUN_ID),
        task_id: id(TASK_ID),
        project_id: id(PROJECT_ID),
        branch_name: run.branch_name.clone(),
        base_branch: run.base_branch.clone(),
        base_commit: run.base_commit.clone(),
        head_commit: Some("abcdef1".to_owned()),
        merge_commit: None,
        changed_files: vec!["src/lib.rs".to_owned()],
        diff_stat: Some("1 file changed".to_owned()),
        summary: Some("Implemented the feature.".to_owned()),
        reviewer_summary: Some("Looks good.".to_owned()),
        prompt: Some(RunPromptEvidenceView {
            agent_prompt_sha256: Some(format!("sha256:{}", "a".repeat(64))),
            agent_prompt_excerpt: Some("Prompt excerpt".to_owned()),
            agent_citations: vec![RunPromptCitationView {
                marker: "[K1]".to_owned(),
                document_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00".to_owned(),
                scope: atrium_contracts::events::KnowledgeScope::Project,
                title: "Guidelines".to_owned(),
            }],
            reviewer_prompt_sha256: None,
            reviewer_prompt_excerpt: None,
            reviewer_citations: Vec::new(),
        }),
        verify: Some(VerifyResultView {
            command: Some("cargo test".to_owned()),
            exit_code: Some(0),
            output: Some("ok".to_owned()),
            passed: true,
            timed_out: Some(false),
            duration_ms: Some(1234),
            output_truncated: Some(false),
        }),
        review: Some(summary),
        agent_model: Some("fixture/agent-model".to_owned()),
        reviewer_model: Some("fixture/reviewer-model".to_owned()),
        usage: run.usage,
        usage_status: run.usage_status,
        failure: Some(FailureSummaryView {
            class: FailureClass::TaskAttributable,
            reason: FailureReason::VerifyFailed,
            message: Some("verify failed".to_owned()),
            provider_auth_required: false,
            merge_reconciliation_required: false,
        }),
        artifacts: Vec::new(),
    };
    assert_roundtrip(&evidence);
    let legacy_verify: VerifyResultView =
        serde_json::from_value(serde_json::json!({"passed": true, "exit_code": 0})).unwrap();
    assert_eq!(legacy_verify.timed_out, None);
    assert_eq!(legacy_verify.duration_ms, None);
    assert_eq!(legacy_verify.output_truncated, None);
    assert_eq!(
        serde_json::to_value(&legacy_verify).unwrap(),
        serde_json::json!({"passed": true, "exit_code": 0})
    );
    let mut legacy = serde_json::to_value(&evidence).unwrap();
    legacy.as_object_mut().unwrap().remove("usage_status");
    let restored: RunEvidenceView = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(restored.usage_status, None);
    assert_eq!(serde_json::to_value(restored).unwrap(), legacy);
    legacy["failure"]
        .as_object_mut()
        .unwrap()
        .remove("merge_reconciliation_required");
    assert_eq!(
        serde_json::from_value::<RunEvidenceView>(legacy).unwrap(),
        RunEvidenceView {
            usage_status: None,
            ..evidence.clone()
        }
    );
    let detail = RunDetailView { run, evidence };
    assert_roundtrip(&detail);

    let submit = ReviewSubmitRequest {
        decision: ReviewDecisionVerdict::Reject,
        feedback: None,
        findings: Vec::new(),
    };
    assert!(
        submit
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/feedback" && issue.code == "required")
    );
    let approve = ReviewSubmitRequest {
        decision: ReviewDecisionVerdict::Approve,
        feedback: None,
        findings: Vec::new(),
    };
    assert!(approve.validate().is_ok());
    assert_roundtrip(&approve);
    let submit_response = ReviewSubmitResponse {
        decision,
        run_status: RunStatus::Failed,
        task_status: TaskStatus::Ready,
    };
    assert_roundtrip(&submit_response);
    let cancel = RunCancelRequest {
        reason: Some("Superseded".to_owned()),
    };
    assert!(cancel.validate().is_ok());
    assert_roundtrip(&cancel);
    assert_roundtrip(&RunCancelResponse {
        run: detail.run.clone(),
    });
    assert_roundtrip(&RunEventView {
        id: id(EVENT_ID),
        seq: 1042,
        project_id: id(PROJECT_ID),
        task_id: Some(id(TASK_ID)),
        run_id: Some(id(RUN_ID)),
        worker_id: Some(id(WORKER_ID)),
        event_type: atrium_contracts::EventType::parse("run.log").unwrap(),
        version: 1,
        occurred_at: ts(CREATED_AT),
        actor: ActorRef::worker(WORKER_ID),
        payload: json!({"message": "bounded summary"}),
    });
    assert_roundtrip(&RunPage::from_items(vec![detail.run]));

    let artifact = ArtifactView {
        id: id(ARTIFACT_ID),
        project_id: id(PROJECT_ID),
        task_id: Some(id(TASK_ID)),
        run_id: Some(id(RUN_ID)),
        uploaded_by: Some(id(ACCOUNT_ID)),
        filename: "proof.png".to_owned(),
        mime: "image/png".to_owned(),
        size_bytes: 48213,
        sha256: hash(HASH),
        kind: Some("screenshot".to_owned()),
        created_at: ts(CREATED_AT),
    };
    assert_roundtrip(&artifact);

    let loop_view = ProjectLoopView {
        project_id: id(PROJECT_ID),
        only_task_id: Some(id(TASK_ID)),
        only_generation_job_id: None,
        state: ProjectLoopState::Active,
        counts: LoopCounts {
            queued: 1,
            ready: 2,
            running: 1,
            blocked: 0,
        },
        pause_reason: None,
        pause_detail: None,
        updated_by: Some(id(ACCOUNT_ID)),
        updated_at: ts(UPDATED_AT),
        revision: 1,
        stop_reason: None,
        stop_detail: None,
        stopped_at: None,
        stopped_by: None,
        deadline_at: None,
    };
    assert_roundtrip(&loop_view);
    let stopped_loop_view = ProjectLoopView {
        only_task_id: None,
        only_generation_job_id: Some(id(TASK_ID)),
        pause_detail: None,
        pause_reason: None,
        project_id: id(PROJECT_ID),
        state: ProjectLoopState::Stopped,
        counts: loop_view.counts,
        updated_by: Some(id(ACCOUNT_ID)),
        updated_at: ts(UPDATED_AT),
        revision: 2,
        stop_reason: Some(ProjectLoopStopReason::RepeatedFailure),
        stop_detail: Some("The last 3 task-attributable runs failed.".to_owned()),
        stopped_at: Some(ts(UPDATED_AT)),
        stopped_by: None,
        deadline_at: Some(ts("2026-12-15T20:00:00.000Z")),
    };
    assert_roundtrip(&stopped_loop_view);
    assert_roundtrip(&LoopActionRequest {
        only_task_id: Some(id(TASK_ID)),
        only_generation: None,
        verify_existing: Some(atrium_contracts::tasks::VerifyExistingRequest {
            expected_revision: 3,
            commit_sha: "b".repeat(64),
            evidence_ref: "ticket:17".to_owned(),
        }),
        resume_all_tasks: false,
        expected_revision: Some(1),
        deadline_at: Some(ts("2026-12-15T20:00:00.000Z")),
    });
    assert_roundtrip(&LoopActionRequest {
        only_generation: Some(atrium_contracts::ops::GenerationSelection {
            job_id: id(TASK_ID),
            study_revision: 3,
        }),
        expected_revision: Some(5),
        deadline_at: Some(ts("2026-12-15T20:00:00.000Z")),
        ..LoopActionRequest::default()
    });
    assert!(serde_json::from_str::<LoopActionRequest>(r#"{"only_generation":null}"#).is_err());
    let stop_request = LoopStopRequest {
        expected_revision: Some(2),
        reason: Some(ProjectLoopStopReason::StoppedByHuman),
        detail: Some("Maintenance window".to_owned()),
    };
    assert_roundtrip(&stop_request);
    let parsed_stop: LoopStopRequest = serde_json::from_value(json!({
        "stop_reason": "deadline",
        "stop_detail": "expired"
    }))
    .expect("stop aliases");
    assert_eq!(parsed_stop.reason, Some(ProjectLoopStopReason::Deadline));
    assert_eq!(parsed_stop.detail.as_deref(), Some("expired"));
    let parsed_action: LoopActionRequest = serde_json::from_value(json!({
        "deadline": "2026-12-15T20:00:00.000Z"
    }))
    .expect("deadline alias");
    assert!(parsed_action.verify_existing.is_none());
    assert!(serde_json::from_value::<LoopActionRequest>(json!({"verify_existing":null})).is_err());
    assert_eq!(
        parsed_action.deadline_at,
        Some(ts("2026-12-15T20:00:00.000Z"))
    );
    let too_long_stop = LoopStopRequest {
        expected_revision: None,
        reason: None,
        detail: Some("x".repeat(atrium_contracts::ops::MAX_LOOP_STOP_DETAIL_CHARS + 1)),
    };
    assert!(too_long_stop.validate().is_err());

    let audit = AuditEventView {
        id: id(AUDIT_ID),
        seq: 12,
        actor: ActorRef::user(ACCOUNT_ID),
        account_id: Some(id(ACCOUNT_ID)),
        actor_token_id: None,
        project_id: Some(id(PROJECT_ID)),
        action: "project.created".to_owned(),
        target: Some(AuditTarget {
            kind: "project".to_owned(),
            id: PROJECT_ID.to_owned(),
        }),
        outcome: AuditOutcome::Success,
        metadata: Map::new(),
        ip_hash: Some("TEST_ip_hash".to_owned()),
        user_agent_hash: None,
        request_id: id(REQUEST_ID),
        created_at: ts(CREATED_AT),
    };
    assert_roundtrip(&audit);
    let audit_query = AuditEventListQuery {
        limit: Some(50),
        cursor: None,
        project_id: Some(id(PROJECT_ID)),
        action: Some("project.created".to_owned()),
        created_after: Some(ts(CREATED_AT)),
        created_before: Some(ts(UPDATED_AT)),
    };
    assert!(audit_query.validate().is_ok());
    assert_roundtrip(&audit_query);
    assert_roundtrip(&AuditEventPage::from_items(vec![audit]));

    let live = HealthLiveResponse {
        status: LivenessStatus::Ok,
        version: "0.1.0".to_owned(),
        build_commit: Some("9f2c1ab".to_owned()),
        server_time: ts(CREATED_AT),
    };
    assert_roundtrip(&live);
    let ready = HealthReadyResponse {
        status: ReadinessStatus::Ready,
        checks: HealthChecks {
            database: ComponentStatus::Ok,
            migrations: ComponentStatus::Ok,
            artifact_store: ComponentStatus::Ok,
        },
        server_time: ts(CREATED_AT),
    };
    assert_roundtrip(&ready);
}

#[test]
fn design_study_stub_dtos() {
    let study = DesignStudyView {
        id: id(DESIGN_STUDY_ID),
        project_id: id(PROJECT_ID),
        task_id: Some(id(TASK_ID)),
        title: "Checkout refinement".to_owned(),
        brief: Some("Make the checkout cleaner".to_owned()),
        status: DesignStudyStatus::AwaitingDecision,
        selected_variant_id: None,
        created_by: id(ACCOUNT_ID),
        revision: 2,
        created_at: ts(CREATED_AT),
        updated_at: ts(UPDATED_AT),
    };
    assert_roundtrip(&study);
    let variant = DesignVariantView {
        id: id(DESIGN_VARIANT_ID),
        study_id: id(DESIGN_STUDY_ID),
        name: "Desktop".to_owned(),
        status: DesignVariantStatus::Ready,
        manifest_artifact_id: Some(id(ARTIFACT_ID)),
        preview_artifact_id: Some(id(ARTIFACT_ID)),
        metadata: Map::new(),
        created_at: ts(CREATED_AT),
    };
    assert_roundtrip(&variant);
    let decision = DesignDecisionView {
        id: id(DESIGN_DECISION_ID),
        study_id: id(DESIGN_STUDY_ID),
        variant_id: Some(id(DESIGN_VARIANT_ID)),
        decision: DesignDecisionKind::ApproveVariant,
        decided_by: id(ACCOUNT_ID),
        feedback: Some("Looks good".to_owned()),
        implementation_task_id: Some(id(TASK_ID)),
        created_at: ts(CREATED_AT),
    };
    assert_roundtrip(&decision);
    let create = CreateDesignStudyRequest {
        source_capture: None,
        title: "New study".to_owned(),
        brief: "Brief".to_owned(),
    };
    let source_id = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30";
    for source in [
        json!({"capture_id": source_id}),
        json!({"round_id": source_id}),
        json!({"capture_id": source_id, "round_id": source_id, "artifact_id": source_id}),
    ] {
        assert!(
            serde_json::from_value::<CreateDesignStudyRequest>(json!({
                "title": "Screenshot study", "brief": "Improve layout", "source_capture": source
            }))
            .is_err()
        );
    }
    assert!(create.validate().is_ok());
    assert!(
        CreateDesignStudyRequest {
            source_capture: None,
            title: "New study".to_owned(),
            brief: String::new(),
        }
        .validate()
        .is_err()
    );
    assert!(
        serde_json::from_value::<CreateDesignStudyRequest>(json!({"title": "x"})).is_err(),
        "brief is required and non-null"
    );
    assert!(
        serde_json::from_value::<CreateDesignStudyRequest>(json!({"title": "x", "brief": null}))
            .is_err(),
        "brief must not be null"
    );
    let schema =
        serde_json::to_value(schemars::schema_for!(CreateDesignStudyRequest)).expect("schema");
    assert_eq!(schema["properties"]["brief"]["type"], "string");
    let mut required: Vec<&str> = schema["required"]
        .as_array()
        .expect("required")
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    required.sort_unstable();
    assert_eq!(required, vec!["brief", "title"]);
    assert_roundtrip(&create);
    assert!(
        serde_json::from_value::<CreateDesignStudyRequest>(json!({"title": "x", "extra": true}))
            .is_err()
    );
}
