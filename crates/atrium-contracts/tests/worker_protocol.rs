//! Worker protocol v1 registration, command, result, event-batch and lease-loss tests.

#![allow(clippy::too_many_lines)]

mod common;

use atrium_contracts::Validate;
use atrium_contracts::common::TokenUsage;
use atrium_contracts::domain::ProtocolFailureClass;
use atrium_contracts::errors::{ApiErrorEnvelope, ErrorCode};
use atrium_contracts::renderer::{
    RenderLimits, RenderVariantRequest, RendererRegistration, Viewport,
};
use atrium_contracts::worker::*;
use common::*;
use serde_json::{Value, json};

fn roundtrip<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let json = serde_json::to_value(value).unwrap();
    let parsed: T = serde_json::from_value(json).unwrap();
    assert_eq!(&parsed, value);
}

fn sample_capabilities() -> WorkerCapabilities {
    WorkerCapabilities {
        disk: None,
        opencode_live: None,
        hardware: None,
        command_kinds: CommandKind::ALL.to_vec(),
        sandboxes: vec![
            SandboxMode::Bubblewrap,
            SandboxMode::Docker,
            SandboxMode::Process,
        ],
        toolchains: vec![ToolchainInfo {
            name: "node".to_owned(),
            version: "22.11.0".to_owned(),
            path_class: ToolchainPathClass::ProjectLocal,
        }],
        renderers: vec![RendererRegistration {
            name: atrium_contracts::renderer::RendererAdapter::StaticHtml,
            adapter_version: "0.1.0".to_owned(),
            protocol_versions: vec![1],
        }],
        opencode: OpencodeCapability {
            version: "0.15.2".to_owned(),
            models: None,
        },
        git: None,
        shell: None,
        labels: Vec::new(),
    }
}

fn sample_prompt() -> PromptPayload {
    let text = "Fixture prompt.";
    PromptPayload {
        text: text.to_owned(),
        sha256: hash(HASH),
        bytes: 15,
    }
}

fn sample_worktree() -> WorktreeSpec {
    WorktreeSpec {
        worktree_key: "project-1/task-1/run-1".to_owned(),
        branch: format!("atrium/task-{TASK_ID}"),
        base_ref: "dev".to_owned(),
    }
}

fn sample_opencode_payload() -> OpencodeCommandPayload {
    OpencodeCommandPayload {
        role: "programmer".to_owned(),
        prompt: sample_prompt(),
        worktree: sample_worktree(),
        opencode: OpencodeInvocation {
            agent: "builder".to_owned(),
            model: Some("fixture-model".to_owned()),
            session_id: None,
        },
        evidence_refs: vec![EvidenceRef {
            kind: EvidenceKind::Knowledge,
            id: "project-guidelines".to_owned(),
            artifact_id: None,
            citation: Some("[K1]".to_owned()),
            title: None,
        }],
        budget: CommandBudget {
            timeout_ms: 600_000,
            max_cost_micros: Some(1_000_000),
            max_tokens: None,
        },
        allowed_tools: vec!["read".to_owned(), "edit".to_owned()],
    }
}

fn sample_envelope(payload: CommandPayload, kind: CommandKind) -> CommandEnvelope {
    CommandEnvelope {
        protocol_version: WORKER_PROTOCOL_VERSION,
        command_id: id(COMMAND_ID),
        idempotency_key: format!("cmd:{COMMAND_ID}:attempt:1"),
        attempt: 1,
        kind,
        lease_id: id(LEASE_ID),
        lease_token: "TEST_lease_token_fixture".to_owned(),
        project_id: id(PROJECT_ID),
        task_id: Some(id(TASK_ID)),
        run_id: Some(id(RUN_ID)),
        issued_at: ts(ISSUED_AT),
        expires_at: ts(EXPIRES_AT),
        payload,
    }
}

#[test]
fn worker_registration_fixture_and_validation() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/worker_register_request.json")).unwrap();
    let request: RegisterRequest = serde_json::from_value(fixture.clone()).unwrap();
    assert_eq!(request.protocol_version, 1);
    assert!(request.worker_id.is_none());
    assert_eq!(request.name, "wsl-worker-1");
    assert_eq!(request.capabilities.command_kinds, CommandKind::ALL);
    assert_eq!(request.capacity.slots, 2);
    assert!(request.validate().is_ok());
    assert_eq!(serde_json::to_value(&request).unwrap(), fixture);
    roundtrip(&request);

    let mut wrong_protocol = request.clone();
    wrong_protocol.protocol_version = 2;
    let issues = wrong_protocol.validate().unwrap_err();
    assert_eq!(issues[0].path, "/protocol_version");

    let mut duplicate_kind = request.clone();
    duplicate_kind
        .capabilities
        .command_kinds
        .push(CommandKind::Opencode);
    assert!(
        duplicate_kind
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/capabilities/command_kinds/8")
    );

    let mut zero_slots = request.clone();
    zero_slots.capacity.slots = 0;
    assert!(
        zero_slots
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/capacity/slots")
    );

    let mut with_models = request.clone();
    with_models.capabilities.opencode.models = Some(vec![
        "deepseek/deepseek-flash".to_owned(),
        "openai/gpt-6.3-astra#high".to_owned(),
    ]);
    assert!(with_models.validate().is_ok());
    roundtrip(&with_models);
    let mut invalid_models = request.clone();
    invalid_models.capabilities.opencode.models = Some(vec![
        "deepseek/deepseek-flash".to_owned(),
        "not-a-model".to_owned(),
        "deepseek/deepseek-flash".to_owned(),
    ]);
    let issues = invalid_models.validate().unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/capabilities/opencode/models/1")
    );
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/capabilities/opencode/models/2")
    );

    let mut extra = fixture.clone();
    extra["unknown_field"] = json!(true);
    assert!(serde_json::from_value::<RegisterRequest>(extra).is_err());

    let mut capacity_with_recommendation = request.capacity.clone();
    capacity_with_recommendation.recommended_slots = Some(24);
    capacity_with_recommendation.build_capacity_slots = Some(4);
    assert!(capacity_with_recommendation.validate().is_ok());
    roundtrip(&capacity_with_recommendation);
    let mut bad_capacity = capacity_with_recommendation.clone();
    bad_capacity.build_capacity_slots = Some(13);
    assert!(bad_capacity.validate().is_err());
    let mut credential_model = request.clone();
    credential_model.capabilities.opencode.models = Some(vec![
        "openai/gpt-6.3-astra?api_key=TEST_ATS05_CREDENTIAL".to_owned(),
    ]);
    let issues = credential_model.validate().unwrap_err();
    let rendered = format!("{issues:?}");
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/capabilities/opencode/models/0")
    );
    assert!(!rendered.contains("TEST_ATS05_CREDENTIAL"));
    assert!(rendered.contains("credential-safe"));

    let mut malformed_model = request.clone();
    malformed_model.capabilities.opencode.models = Some(vec!["missing-provider".to_owned()]);
    assert!(
        malformed_model
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/capabilities/opencode/models/0")
    );

    let response = RegisterResponse {
        worker_id: id(WORKER_ID),
        protocol_version: 1,
        server_time: ts(CREATED_AT),
        heartbeat_interval_ms: 15_000,
        lease_ttl_ms: 120_000,
        claim_wait_max_ms: 25_000,
        desired_state: WorkerDesiredState::Run,
        stale_build: false,
        capacity_override: Some(2),
        build_capacity_override: None,
    };
    roundtrip(&response);
    assert_eq!(
        serde_json::to_value(WorkerDesiredState::Drain).unwrap(),
        "drain"
    );
}

#[test]
fn heartbeat_claim_lease_and_worker_view_dtos() {
    let heartbeat = HeartbeatRequest {
        disk: None,
        opencode_live: None,
        worker_id: id(WORKER_ID),
        status: WorkerRuntimeStatus::Busy,
        active_leases: vec![ActiveLease {
            command_id: id(COMMAND_ID),
            lease_id: id(LEASE_ID),
            progress: 0.4,
            started_at: ts(CREATED_AT),
        }],
        load: WorkerLoad {
            used_slots: 1,
            capacity_slots: 2,
            recommended_capacity_slots: Some(4),
            build_capacity_slots: Some(2),
        },
        version: "0.1.0".to_owned(),
        build_commit: "9f2c1ab".to_owned(),
        capabilities_digest: "sha256:fixture".to_owned(),
        capabilities: None,
    };
    assert!(heartbeat.validate().is_ok());
    roundtrip(&heartbeat);
    let mut refresh = heartbeat.clone();
    let mut catalog = sample_capabilities();
    catalog.opencode.models = Some(vec!["invalid".to_owned()]);
    refresh.capabilities = Some(catalog);
    assert!(
        refresh
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/capabilities/opencode/models/0")
    );

    let mut bad_heartbeat = heartbeat.clone();
    bad_heartbeat.active_leases[0].progress = 1.5;
    bad_heartbeat.load = WorkerLoad {
        used_slots: 3,
        capacity_slots: 2,
        recommended_capacity_slots: None,
        build_capacity_slots: Some(0),
    };
    let issues = bad_heartbeat.validate().unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/active_leases/0/progress")
    );
    // Used slots may exceed a lowered capacity while active runs finish.
    assert!(!issues.iter().any(|issue| issue.path == "/load/used_slots"));
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/load/build_capacity_slots")
    );
    let mut extra_heartbeat = serde_json::to_value(&heartbeat).unwrap();
    extra_heartbeat["extra"] = json!(1);
    assert!(serde_json::from_value::<HeartbeatRequest>(extra_heartbeat).is_err());

    let mut credential_refresh = heartbeat.clone();
    credential_refresh.capabilities = Some(sample_capabilities());
    credential_refresh
        .capabilities
        .as_mut()
        .expect("capabilities")
        .opencode
        .models = Some(vec![
        "openai/sk-1234567890abcdefghijklmnopqrstuv".to_owned(),
    ]);
    let issues = credential_refresh.validate().unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/capabilities/opencode/models/0")
    );
    let rendered = format!("{issues:?}");
    assert!(!rendered.contains("sk-1234567890"));

    let response = HeartbeatResponse {
        server_time: ts(CREATED_AT),
        desired_state: WorkerDesiredState::Update,
        lease_ttl_ms: 120_000,
        heartbeat_interval_ms: 15_000,
        claim_wait_max_ms: 25_000,
        cancel_requested: vec![id(COMMAND_ID)],
        protocol_version: 1,
        stale_build: true,
        revoked: false,
        capacity_override: None,
        build_capacity_override: Some(3),
    };
    roundtrip(&response);

    let claim = ClaimRequest {
        worker_id: id(WORKER_ID),
        available_slots: 1,
        supported_kinds: vec![CommandKind::Opencode, CommandKind::Git],
        wait_ms: 25_000,
    };
    assert!(claim.validate().is_ok());
    roundtrip(&claim);
    assert!(
        ClaimRequest {
            worker_id: id(WORKER_ID),
            available_slots: 0,
            supported_kinds: Vec::new(),
            wait_ms: 600_001,
        }
        .validate()
        .is_err()
    );

    let extend = LeaseExtendRequest {
        worker_id: id(WORKER_ID),
        lease_token: "TEST_lease_token_fixture".to_owned(),
        extend_ms: 60_000,
    };
    assert!(extend.validate().is_ok());
    roundtrip(&extend);
    assert!(
        LeaseExtendRequest {
            worker_id: id(WORKER_ID),
            lease_token: String::new(),
            extend_ms: 0,
        }
        .validate()
        .is_err()
    );
    roundtrip(&LeaseExtendResponse {
        lease_id: id(LEASE_ID),
        expires_at: ts(EXPIRES_AT),
    });

    let view = WorkerView {
        id: id(WORKER_ID),
        worker_key: Some("wsl-worker-1-fixture".to_owned()),
        name: "wsl-worker-1".to_owned(),
        version: "0.1.0".to_owned(),
        build_commit: "9f2c1ab".to_owned(),
        opencode_version: Some("0.15.2".to_owned()),
        os: Some("linux".to_owned()),
        arch: Some("x86_64".to_owned()),
        protocol_version: 1,
        capabilities: sample_capabilities(),
        capacity_slots: 2,
        status: WorkerViewStatus::Online,
        stale_build: false,
        last_heartbeat_at: Some(ts(UPDATED_AT)),
        registered_at: ts(CREATED_AT),
        updated_at: ts(UPDATED_AT),
        revoked_at: None,
    };
    roundtrip(&view);
}

#[test]
fn command_envelope_opencode_golden_fixture() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/worker_command_opencode.json")).unwrap();
    let envelope: CommandEnvelope = serde_json::from_value(fixture.clone()).unwrap();
    assert_eq!(envelope.kind, CommandKind::Opencode);
    assert_eq!(envelope.kind.as_str(), "opencode");
    assert_eq!(envelope.attempt, 1);
    assert_eq!(envelope.lease_id.to_string(), LEASE_ID);
    assert!(envelope.validate().is_ok());
    assert_eq!(serde_json::to_value(&envelope).unwrap(), fixture);

    let payload_json = &fixture["payload"];
    assert!(
        payload_json.get("run_id").is_none(),
        "envelope fields are not duplicated"
    );
    assert_eq!(payload_json["prompt"]["bytes"], 15);

    let mut extra = fixture.clone();
    extra["payload"]["extra"] = json!(true);
    assert!(serde_json::from_value::<CommandEnvelope>(extra).is_err());

    let mut extra_envelope = fixture;
    extra_envelope["unknown"] = json!(true);
    assert!(serde_json::from_value::<CommandEnvelope>(extra_envelope).is_err());
}

#[test]
fn command_envelope_all_kinds_roundtrip_and_strictness() {
    let opencode = sample_envelope(
        CommandPayload::Opencode(sample_opencode_payload()),
        CommandKind::Opencode,
    );
    assert!(opencode.validate().is_ok());
    roundtrip(&opencode);

    let command = sample_envelope(
        CommandPayload::Command(CommandCommandPayload {
            argv: vec!["cargo".to_owned(), "test".to_owned()],
            cwd: ".".to_owned(),
            timeout_ms: 120_000,
            max_output_bytes: 1_048_576,
            env: [("RUST_LOG".to_owned(), "info".to_owned())]
                .into_iter()
                .collect(),
            sandbox_profile: "bubblewrap".to_owned(),
        }),
        CommandKind::Command,
    );
    assert!(command.validate().is_ok());
    roundtrip(&command);
    assert_eq!(
        serde_json::to_value(CommandKind::Command).unwrap(),
        "command"
    );

    let git = sample_envelope(
        CommandPayload::Git(GitCommandPayload {
            action: GitAction::WorktreeEnsure,
            repo_url: "https://example.test/repo.git".to_owned(),
            worktree_key: "project-1/task-1/run-1".to_owned(),
            branch: format!("atrium/task-{TASK_ID}"),
            base_ref: "dev".to_owned(),
            commit_message: None,
            expected_head: Some("9f2c1ab".to_owned()),
        }),
        CommandKind::Git,
    );
    assert!(git.validate().is_ok());
    roundtrip(&git);
    assert_eq!(serde_json::to_value(CommandKind::Git).unwrap(), "git");

    let design_render = sample_envelope(
        CommandPayload::DesignRender(DesignRenderCommandPayload {
            request_id: None,
            adapter: atrium_contracts::renderer::RendererAdapter::StaticHtml,
            source_commit: Some("9f2c1ab".to_owned()),
            source_ref: None,
            adapter_config: serde_json::Map::new(),
            variants: vec![RenderVariantRequest {
                id: "desktop".to_owned(),
                name: "Desktop".to_owned(),
                viewport: Viewport {
                    width: 1440,
                    height: 900,
                    device_scale_factor: 1.0,
                },
                route: Some("/".to_owned()),
                theme: None,
            }],
            limits: RenderLimits::default(),
            output_prefix: "out/design".to_owned(),
        }),
        CommandKind::DesignRender,
    );
    assert!(design_render.validate().is_ok());
    roundtrip(&design_render);
    assert_eq!(
        serde_json::to_value(CommandKind::DesignRender).unwrap(),
        "design.render"
    );
    assert_eq!(
        serde_json::to_value(design_render.payload)
            .unwrap()
            .get("adapter"),
        Some(&json!("static-html"))
    );

    let update = sample_envelope(
        CommandPayload::WorkerUpdate(WorkerUpdateCommandPayload {
            target_version: "0.2.0".to_owned(),
            expected_commit: "abcdef1234567890".to_owned(),
            artifact_url: "https://example.test/updates/0.2.0.tar.gz".to_owned(),
            sha256: hash(HASH),
            signature: "TEST_signature_fixture".to_owned(),
            restart_policy: WorkerRestartPolicy::DrainThenRestart,
            drain_timeout_ms: 60_000,
        }),
        CommandKind::WorkerUpdate,
    );
    assert!(update.validate().is_ok());
    roundtrip(&update);
    assert_eq!(
        serde_json::to_value(CommandKind::WorkerUpdate).unwrap(),
        "worker.update"
    );

    let mismatch = CommandEnvelope {
        kind: CommandKind::Git,
        ..opencode
    };
    let issues = mismatch.validate().unwrap_err();
    assert!(issues.iter().any(|issue| issue.path == "/payload"));
}

#[test]
fn run_task_and_merge_run_command_fixtures_roundtrip_strictly() {
    let run_fixture: Value =
        serde_json::from_str(include_str!("fixtures/worker_command_run_task.json")).unwrap();
    let run_envelope: CommandEnvelope = serde_json::from_value(run_fixture.clone()).unwrap();
    assert_eq!(run_envelope.kind, CommandKind::RunTask);
    assert_eq!(run_envelope.kind.as_str(), "run_task");
    assert!(matches!(run_envelope.payload, CommandPayload::RunTask(_)));
    assert!(run_envelope.validate().is_ok());
    assert_eq!(serde_json::to_value(&run_envelope).unwrap(), run_fixture);
    roundtrip(&run_envelope);
    let mut bad_target = run_fixture.clone();
    bad_target["payload"]["project"]["default_branch"] = json!("main");
    let parsed: CommandEnvelope = serde_json::from_value(bad_target).unwrap();
    assert!(
        parsed
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/payload/project/default_branch")
    );

    let merge_fixture: Value =
        serde_json::from_str(include_str!("fixtures/worker_command_merge_run.json")).unwrap();
    let merge_envelope: CommandEnvelope = serde_json::from_value(merge_fixture.clone()).unwrap();
    assert_eq!(merge_envelope.kind, CommandKind::MergeRun);
    assert_eq!(merge_envelope.kind.as_str(), "merge_run");
    assert!(matches!(
        merge_envelope.payload,
        CommandPayload::MergeRun(_)
    ));
    assert!(merge_envelope.validate().is_ok());
    assert_eq!(
        serde_json::to_value(&merge_envelope).unwrap(),
        merge_fixture
    );
    roundtrip(&merge_envelope);

    let mut main_target = merge_fixture.clone();
    main_target["payload"]["target_branch"] = json!("main");
    let parsed: CommandEnvelope = serde_json::from_value(main_target).unwrap();
    assert!(
        parsed
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/payload/target_branch")
    );
    let mut mismatched_target = merge_fixture;
    mismatched_target["payload"]["target_branch"] = json!("release");
    let parsed: CommandEnvelope = serde_json::from_value(mismatched_target).unwrap();
    assert!(
        parsed
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/payload/target_branch")
    );
}

#[test]
fn run_task_and_merge_run_result_roundtrip_and_validation() {
    use atrium_contracts::domain::{
        FailureReason as WireFailureReason, ReviewFinding, ReviewFindingSeverity, ReviewVerdict,
    };
    let run_result = RunTaskResult {
        branch_name: Some(format!("atrium/task-{TASK_ID}")),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("0123456789abcdef".to_owned()),
        head_commit: Some("abcdef0123456789".to_owned()),
        commits: vec![CommitSummary {
            sha: "abcdef0123456789".to_owned(),
            subject: "Fix checkout layout".to_owned(),
        }],
        changed_files: vec!["src/footer.rs".to_owned()],
        diff_stat: Some("1 file changed, 2 insertions(+)".to_owned()),
        diff_summary: Some("Footer padding corrected.".to_owned()),
        verify: Some(VerifyEvidence {
            command: "cargo test".to_owned(),
            exit_code: Some(0),
            timed_out: false,
            duration_ms: 1200,
            output: "test result: ok".to_owned(),
            output_truncated: false,
        }),
        agent: Some(AgentRunStats {
            session_id: Some("session-fixture".to_owned()),
            model: Some("fixture-model".to_owned()),
            duration_ms: Some(1500),
            usage: TokenUsage {
                input_tokens: 100,
                output_tokens: 50,
                cost_micros: 2500,
            },
            stats: serde_json::Map::new(),
        }),
        reviewer: Some(ReviewerOutcome {
            verdict: Some(ReviewVerdict::Approve),
            findings: vec![ReviewFinding {
                file: "src/footer.rs".to_owned(),
                line: Some(10),
                severity: ReviewFindingSeverity::Minor,
                message: "Spacing looks fine.".to_owned(),
            }],
            feedback: Some("Looks good.".to_owned()),
            summary: Some("Approved".to_owned()),
            failure: None,
            session_id: Some("review-session".to_owned()),
            model: None,
        }),
        failure: None,
        dirty_tree: false,
        summary: Some("Completed fixture task.".to_owned()),
        artifacts: Vec::new(),
        audit_report: None,
        orchestrator_plan: None,
    };
    let request = sample_result_request(CommandResultPayload::RunTask(run_result));
    assert!(request.validate().is_ok());
    roundtrip(&request);

    let failed_request = CommandResultRequest {
        status: CommandResultStatus::Failed,
        result: Some(CommandResultPayload::RunTask(RunTaskResult {
            branch_name: Some(format!("atrium/task-{TASK_ID}")),
            base_branch: Some("dev".to_owned()),
            base_commit: None,
            head_commit: None,
            commits: Vec::new(),
            changed_files: Vec::new(),
            diff_stat: None,
            diff_summary: None,
            verify: None,
            agent: None,
            reviewer: Some(ReviewerOutcome {
                verdict: None,
                findings: Vec::new(),
                feedback: None,
                summary: None,
                failure: Some(CommandError::new(
                    "reviewer_config_failed",
                    ProtocolFailureClass::Infrastructure,
                    false,
                    "Reviewer output was malformed.",
                )),
                session_id: None,
                model: None,
            }),
            failure: Some(RunTaskFailure {
                reason: WireFailureReason::ReviewerConfigFailed,
                classification: ProtocolFailureClass::Infrastructure,
                message: "Reviewer output was malformed.".to_owned(),
                diagnostics: serde_json::Map::new(),
                retryable: false,
            }),
            dirty_tree: true,
            summary: None,
            artifacts: Vec::new(),
            audit_report: None,
            orchestrator_plan: None,
        })),
        error: Some(CommandError::new(
            "reviewer_config_failed",
            ProtocolFailureClass::Infrastructure,
            false,
            "Reviewer output was malformed.",
        )),
        ..request.clone()
    };
    assert!(failed_request.validate().is_ok());
    roundtrip(&failed_request);

    let mut empty_reviewer = failed_request;
    if let Some(CommandResultPayload::RunTask(result)) = empty_reviewer.result.as_mut() {
        result.reviewer = Some(ReviewerOutcome {
            verdict: None,
            findings: Vec::new(),
            feedback: None,
            summary: None,
            failure: None,
            session_id: None,
            model: None,
        });
    }
    assert!(
        empty_reviewer
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/result/reviewer/verdict")
    );

    let merge_result = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(format!("atrium/task-{TASK_ID}")),
        merge_commit: Some("fedcba9876543210".to_owned()),
        target_head: Some("fedcba9876543210".to_owned()),
        merged: true,
        conflict: None,
        failure_reason: None,
        failure: None,
        post_merge_status: Some("merged".to_owned()),
    };
    let merge_request = sample_result_request(CommandResultPayload::MergeRun(merge_result));
    assert!(merge_request.validate().is_ok());
    roundtrip(&merge_request);

    let mut conflict_result = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(format!("atrium/task-{TASK_ID}")),
        merge_commit: None,
        target_head: Some("1111111111111111".to_owned()),
        merged: false,
        conflict: Some(GitConflictInfo {
            paths: vec!["src/footer.rs".to_owned()],
            message: Some("Merge conflict; target left unchanged.".to_owned()),
        }),
        failure_reason: Some("worktree_conflict".to_owned()),
        failure: Some(CommandError::new(
            "worktree_conflict",
            ProtocolFailureClass::Infrastructure,
            false,
            "Merge conflicted and was aborted.",
        )),
        post_merge_status: Some("target_unchanged".to_owned()),
    };
    let conflict_request =
        sample_result_request(CommandResultPayload::MergeRun(conflict_result.clone()));
    assert!(conflict_request.validate().is_ok());
    roundtrip(&conflict_request);
    conflict_result.merged = true;
    let bad_merged = sample_result_request(CommandResultPayload::MergeRun(conflict_result));
    assert!(
        bad_merged
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/result/merge_commit")
    );
}

#[test]
fn command_payload_validation_blocks_secrets_and_traversal() {
    let bad_command = CommandCommandPayload {
        argv: vec!["sh".to_owned(), "-c".to_owned(), "echo".to_owned()],
        cwd: "../outside".to_owned(),
        timeout_ms: 0,
        max_output_bytes: 0,
        env: [
            ("ATRIUM_TOKEN".to_owned(), "TEST_should_not_pass".to_owned()),
            ("DATABASE_URL".to_owned(), "TEST_should_not_pass".to_owned()),
        ]
        .into_iter()
        .collect(),
        sandbox_profile: String::new(),
    };
    let issues = bad_command.validate().unwrap_err();
    let paths: Vec<&str> = issues.iter().map(|issue| issue.path.as_str()).collect();
    assert!(paths.contains(&"/cwd"));
    assert!(paths.contains(&"/timeout_ms"));
    assert!(paths.contains(&"/max_output_bytes"));
    assert!(paths.contains(&"/sandbox_profile"));
    assert!(paths.iter().any(|path| path.ends_with("/ATRIUM_TOKEN")));
    assert!(paths.iter().any(|path| path.ends_with("/DATABASE_URL")));

    let bad_git = GitCommandPayload {
        action: GitAction::Commit,
        repo_url: String::new(),
        worktree_key: String::new(),
        branch: "main..bad".to_owned(),
        base_ref: String::new(),
        commit_message: None,
        expected_head: None,
    };
    assert!(
        bad_git
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/branch")
    );

    let bad_render = DesignRenderCommandPayload {
        request_id: None,
        adapter: atrium_contracts::renderer::RendererAdapter::PlaywrightWeb,
        source_commit: None,
        source_ref: None,
        adapter_config: serde_json::Map::new(),
        variants: vec![RenderVariantRequest {
            id: "bad id".to_owned(),
            name: String::new(),
            viewport: Viewport {
                width: 100,
                height: 900,
                device_scale_factor: 9.0,
            },
            route: Some("no-slash".to_owned()),
            theme: None,
        }],
        limits: RenderLimits {
            max_artifacts: 0,
            ..RenderLimits::default()
        },
        output_prefix: "../escape".to_owned(),
    };
    let issues = bad_render.validate().unwrap_err();
    let paths: Vec<&str> = issues.iter().map(|issue| issue.path.as_str()).collect();
    assert!(paths.contains(&"/source_commit"));
    assert!(paths.contains(&"/variants/0/id"));
    assert!(paths.contains(&"/variants/0/viewport/width"));
    assert!(paths.contains(&"/variants/0/viewport/device_scale_factor"));
    assert!(paths.contains(&"/limits/max_artifacts"));
    assert!(paths.contains(&"/output_prefix"));

    let bad_update = WorkerUpdateCommandPayload {
        target_version: String::new(),
        expected_commit: String::new(),
        artifact_url: "http://insecure.example.test/update".to_owned(),
        sha256: hash(HASH),
        signature: String::new(),
        restart_policy: WorkerRestartPolicy::DrainThenRestart,
        drain_timeout_ms: 0,
    };
    let paths: Vec<String> = bad_update
        .validate()
        .unwrap_err()
        .into_iter()
        .map(|issue| issue.path)
        .collect();
    assert!(paths.contains(&"/target_version".to_owned()));
    assert!(paths.contains(&"/artifact_url".to_owned()));
    assert!(paths.contains(&"/signature".to_owned()));
    assert!(paths.contains(&"/drain_timeout_ms".to_owned()));
}

fn sample_result_request(result: CommandResultPayload) -> CommandResultRequest {
    CommandResultRequest {
        worker_id: id(WORKER_ID),
        lease_id: id(LEASE_ID),
        lease_token: "TEST_lease_token_fixture".to_owned(),
        idempotency_key: format!("cmd:{COMMAND_ID}:attempt:1"),
        status: CommandResultStatus::Succeeded,
        started_at: ts(ISSUED_AT),
        finished_at: ts(EXPIRES_AT),
        result: Some(result),
        usage: Some(TokenUsage {
            input_tokens: 100,
            output_tokens: 50,
            cost_micros: 2500,
        }),
        artifacts: vec![WorkerArtifactRef {
            kind: "screenshot".to_owned(),
            path: "artifacts/proof.png".to_owned(),
            sha256: hash(HASH),
            size_bytes: 1234,
            mime: "image/png".to_owned(),
        }],
        error: None,
    }
}

#[test]
fn command_result_protocol_roundtrip_and_validation() {
    let opencode = sample_result_request(CommandResultPayload::Opencode(OpencodeResult {
        session_id: Some("session-fixture".to_owned()),
        summary: "Completed fixture task".to_owned(),
        changed_files: vec!["src/lib.rs".to_owned()],
        commit_sha: Some("abcdef1".to_owned()),
        usage: TokenUsage {
            input_tokens: 100,
            output_tokens: 50,
            cost_micros: 2500,
        },
        artifacts: Vec::new(),
    }));
    assert!(opencode.validate().is_ok());
    roundtrip(&opencode);
    assert!(
        serde_json::to_value(&opencode).unwrap()["result"]
            .get("exit_code")
            .is_none()
    );

    let command = sample_result_request(CommandResultPayload::Command(CommandResult {
        exit_code: 0,
        stdout_ref: Some(CommandOutputRef {
            artifact_id: None,
            sha256: None,
            inline: Some("ok".to_owned()),
            bytes: 2,
            truncated: false,
        }),
        stderr_ref: None,
        duration_ms: 12,
        timed_out: false,
    }));
    assert!(command.validate().is_ok());
    roundtrip(&command);

    let git = sample_result_request(CommandResultPayload::Git(GitResult {
        branch: format!("atrium/task-{TASK_ID}"),
        head_sha: "abcdef1".to_owned(),
        commit_sha: Some("abcdef1".to_owned()),
        changed_files: Some(vec!["src/lib.rs".to_owned()]),
        diff_stat: Some("1 file changed".to_owned()),
        conflict: None,
    }));
    assert!(git.validate().is_ok());
    roundtrip(&git);

    let manifest_fixture: Value =
        serde_json::from_str(include_str!("fixtures/render_manifest.json")).unwrap();
    let manifest: atrium_contracts::renderer::RenderManifest =
        serde_json::from_value(manifest_fixture).unwrap();
    let design_render =
        sample_result_request(CommandResultPayload::DesignRender(DesignRenderResult {
            manifest,
            artifacts: vec![WorkerArtifactRef {
                kind: "preview_html".to_owned(),
                path: "variants/desktop/index.html".to_owned(),
                sha256: hash(HASH2),
                size_bytes: 2048,
                mime: "text/html".to_owned(),
            }],
            adapter_versions: vec![AdapterVersionInfo {
                name: atrium_contracts::renderer::RendererAdapter::StaticHtml,
                adapter_version: "0.1.0".to_owned(),
                protocol_version: 1,
            }],
            warnings: Vec::new(),
        }));
    assert!(design_render.validate().is_ok());
    roundtrip(&design_render);

    let update = sample_result_request(CommandResultPayload::WorkerUpdate(WorkerUpdateResult {
        installed_version: "0.2.0".to_owned(),
        restart_scheduled: true,
        drained: true,
    }));
    assert!(update.validate().is_ok());
    roundtrip(&update);

    let failed = CommandResultRequest {
        status: CommandResultStatus::Failed,
        result: None,
        error: Some(CommandError::new(
            "sandbox_unavailable",
            ProtocolFailureClass::Infrastructure,
            true,
            "Sandbox failed to start.",
        )),
        ..opencode.clone()
    };
    assert!(failed.validate().is_ok());
    roundtrip(&failed);
    assert_eq!(
        serde_json::to_value(failed.error.as_ref().unwrap()).unwrap()["classification"],
        "infrastructure"
    );

    let missing_result = CommandResultRequest {
        result: None,
        ..opencode.clone()
    };
    assert!(
        missing_result
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/result" && issue.code == "required")
    );
    let missing_error = CommandResultRequest {
        status: CommandResultStatus::Failed,
        result: None,
        error: None,
        ..opencode.clone()
    };
    assert!(
        missing_error
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/error")
    );
    let backwards = CommandResultRequest {
        finished_at: ts(ISSUED_AT),
        started_at: ts(EXPIRES_AT),
        ..opencode.clone()
    };
    assert!(
        backwards
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/finished_at")
    );

    let mut extra = serde_json::to_value(&opencode).unwrap();
    extra["unknown"] = json!(true);
    assert!(serde_json::from_value::<CommandResultRequest>(extra).is_err());

    let mut extra_payload = serde_json::to_value(&opencode).unwrap();
    extra_payload["result"]["nested"] = json!(true);
    assert!(serde_json::from_value::<CommandResultRequest>(extra_payload).is_err());

    let response = CommandResultResponse {
        command_id: id(COMMAND_ID),
        status: CommandResultStatus::Succeeded,
        recorded_at: ts(CREATED_AT),
    };
    roundtrip(&response);
}

#[test]
fn error_object_and_lease_lost_semantics() {
    let error = CommandError::new(
        "lease_lost",
        ProtocolFailureClass::Task,
        false,
        "Lease no longer active.",
    );
    assert_eq!(
        error.validation_issues(),
        [] as [atrium_contracts::ValidationIssue; 0]
    );
    let value = serde_json::to_value(&error).unwrap();
    assert_eq!(value["classification"], "task");
    assert_eq!(value["code"], "lease_lost");
    assert_eq!(
        serde_json::from_value::<CommandError>(value).unwrap(),
        error
    );
    assert!(
        CommandError::new("", ProtocolFailureClass::Infrastructure, true, "")
            .validation_issues()
            .len()
            >= 2
    );

    let envelope = lease_lost_envelope(id(REQUEST_ID), "Lease was lost.");
    assert_eq!(lease_lost_status(), 409);
    assert_eq!(envelope.http_status(), 409);
    assert_eq!(envelope.error.code, ErrorCode::LeaseLost);
    assert!(!envelope.error.retryable);
    let roundtripped: ApiErrorEnvelope =
        serde_json::from_str(&serde_json::to_string(&envelope).unwrap()).unwrap();
    assert_eq!(roundtripped, envelope);
}

#[test]
fn worker_event_batch_validation_and_roundtrip() {
    let batch = WorkerEventBatchRequest {
        worker_id: id(WORKER_ID),
        lease_id: id(LEASE_ID),
        lease_token: "TEST_lease_token_fixture".to_owned(),
        events: vec![
            WorkerRunEvent {
                worker_seq: 1,
                event_type: WorkerRunEventType::RunStarted,
                occurred_at: ts(CREATED_AT),
                payload: json!({}),
            },
            WorkerRunEvent {
                worker_seq: 2,
                event_type: WorkerRunEventType::RunLog,
                occurred_at: ts(UPDATED_AT),
                payload: json!({"level": "info", "message": "bounded log line"}),
            },
            WorkerRunEvent {
                worker_seq: 4,
                event_type: WorkerRunEventType::RunArtifactDeclared,
                occurred_at: ts(UPDATED_AT),
                payload: json!({"kind": "screenshot", "path": "artifacts/proof.png"}),
            },
        ],
    };
    assert!(batch.validate().is_ok());
    roundtrip(&batch);
    let value = serde_json::to_value(&batch).unwrap();
    assert_eq!(value["events"][0]["type"], "run.started");
    assert_eq!(value["events"][1]["type"], "run.log");
    assert_eq!(value["events"][2]["type"], "run.artifact_declared");
    for (wire, variant) in [
        ("run.started", WorkerRunEventType::RunStarted),
        ("run.progress", WorkerRunEventType::RunProgress),
        ("run.log", WorkerRunEventType::RunLog),
        (
            "run.artifact_declared",
            WorkerRunEventType::RunArtifactDeclared,
        ),
        ("run.phase_changed", WorkerRunEventType::RunPhaseChanged),
        ("run.heartbeat", WorkerRunEventType::RunHeartbeat),
    ] {
        assert_eq!(serde_json::to_value(variant).unwrap(), wire);
    }

    let mut non_monotonic = batch.clone();
    non_monotonic.events[2].worker_seq = 2;
    let issues = non_monotonic.validate().unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/events/2/worker_seq")
    );

    let mut zero_seq = batch.clone();
    zero_seq.events[0].worker_seq = 0;
    zero_seq.events[1].worker_seq = 1;
    zero_seq.events[2].worker_seq = 2;
    assert!(
        zero_seq
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/events/0/worker_seq")
    );

    let mut bad_payload = batch.clone();
    bad_payload.events[0].payload = json!("not-an-object");
    assert!(
        bad_payload
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/events/0/payload")
    );

    let mut extra = serde_json::to_value(&batch).unwrap();
    extra["events"][0]["extra"] = json!(true);
    assert!(serde_json::from_value::<WorkerEventBatchRequest>(extra).is_err());

    let response = WorkerEventBatchResponse { accepted_up_to: 12 };
    roundtrip(&response);
}

#[test]
fn worker_hardware_profile_is_additive_and_bounded() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/worker_register_request.json")).unwrap();
    // Legacy registrations without hardware stay valid and round-trip without inventing fields.
    let legacy: RegisterRequest = serde_json::from_value(fixture.clone()).unwrap();
    assert!(legacy.capabilities.hardware.is_none());
    assert!(legacy.validate().is_ok());
    assert_eq!(serde_json::to_value(&legacy).unwrap(), fixture);

    let mut request: RegisterRequest = serde_json::from_value(fixture).unwrap();
    request.capabilities.hardware = Some(WorkerHardwareProfile {
        logical_cores: 8,
        physical_cores: Some(4),
        total_ram_bytes: 16 * 1024 * 1024 * 1024,
    });
    assert!(request.validate().is_ok());
    let encoded = serde_json::to_value(&request).unwrap();
    assert_eq!(encoded["capabilities"]["hardware"]["logical_cores"], 8);
    assert_eq!(encoded["capabilities"]["hardware"]["physical_cores"], 4);
    assert_eq!(
        encoded["capabilities"]["hardware"]["total_ram_bytes"],
        16_u64 * 1024 * 1024 * 1024
    );
    roundtrip(&request);

    let mut invalid = request.clone();
    invalid.capabilities.hardware = Some(WorkerHardwareProfile {
        logical_cores: 0,
        physical_cores: Some(0),
        total_ram_bytes: 1_099_511_627_777,
    });
    let paths: Vec<String> = invalid
        .validate()
        .unwrap_err()
        .into_iter()
        .map(|issue| issue.path)
        .collect();
    assert!(paths.contains(&"/capabilities/hardware/logical_cores".to_owned()));
    assert!(paths.contains(&"/capabilities/hardware/physical_cores".to_owned()));
    assert!(paths.contains(&"/capabilities/hardware/total_ram_bytes".to_owned()));
}

#[test]
fn worker_reports_reject_ambiguous_or_unbounded_renderer_capabilities() {
    let fixture: RegisterRequest =
        serde_json::from_str(include_str!("fixtures/worker_register_request.json")).unwrap();
    let mut heartbeat: HeartbeatRequest = serde_json::from_value(json!({
        "worker_id": WORKER_ID, "status": "idle", "active_leases": [],
        "load": { "used_slots": 0, "capacity_slots": 2 },
        "version": "0.1.0", "build_commit": "abc1234",
        "capabilities_digest": "sha256:fixture"
    }))
    .unwrap();
    for (version, protocols, duplicate) in [
        ("0.1.0", vec![1], true),
        ("unknown", vec![1], false),
        ("0.1.0", vec![1, 0], false),
        ("0.1.0", vec![1, 1], false),
        ("0.1.0", (1..=200).collect(), false),
    ] {
        let mut bad = fixture.clone();
        let renderers = &mut bad.capabilities.renderers;
        if duplicate {
            renderers[1].name = renderers[0].name;
        }
        renderers[1].adapter_version = version.to_owned();
        renderers[1].protocol_versions = protocols;
        heartbeat.capabilities = Some(bad.capabilities.clone());
        for result in [bad.validate(), heartbeat.validate()] {
            assert!(
                result
                    .unwrap_err()
                    .iter()
                    .any(|issue| issue.path.starts_with("/capabilities/renderers/1"))
            );
        }
    }
}

#[test]
fn worker_opencode_live_probe_is_additive_and_bounded() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/worker_register_request.json")).unwrap();
    let legacy: RegisterRequest = serde_json::from_value(fixture.clone()).unwrap();
    assert!(legacy.capabilities.opencode_live.is_none());
    assert_eq!(serde_json::to_value(&legacy).unwrap(), fixture);

    let live = WorkerOpenCodeLive {
        online: true,
        version: Some("0.15.2".to_owned()),
        message: "OpenCode API reachable.".to_owned(),
        sessions: vec![WorkerOpenCodeLiveSession {
            session_id: "ses_live_1".to_owned(),
            status: Some("busy".to_owned()),
            title: Some("Builder session".to_owned()),
        }],
        probed_at: ts(CREATED_AT),
    };
    assert!(live.clone().validate().is_ok());
    roundtrip(&live);

    let mut heartbeat: HeartbeatRequest = serde_json::from_value(json!({
        "worker_id": WORKER_ID,
        "status": "idle",
        "active_leases": [],
        "load": { "used_slots": 0, "capacity_slots": 2 },
        "version": "0.1.0",
        "build_commit": "abc1234",
        "capabilities_digest": "sha256:fixture"
    }))
    .expect("legacy heartbeat");
    assert!(heartbeat.opencode_live.is_none());
    heartbeat.opencode_live = Some(live.clone());
    assert!(heartbeat.validate().is_ok());
    let encoded = serde_json::to_value(&heartbeat).unwrap();
    assert_eq!(
        encoded["opencode_live"]["sessions"][0]["session_id"],
        "ses_live_1"
    );
    roundtrip(&heartbeat);

    let mut too_many = live.clone();
    too_many.sessions = (0..17)
        .map(|index| WorkerOpenCodeLiveSession {
            session_id: format!("ses_{index}"),
            status: None,
            title: None,
        })
        .collect();
    assert!(
        too_many
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/sessions")
    );
    let mut blank_message = live;
    blank_message.message = "   ".to_owned();
    assert!(
        blank_message
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/message")
    );
}
