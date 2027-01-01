//! P7-03 contract tests: Ops action reason codes/requests/responses, backup manifest and
//! verify/restore-drill DTO round-trips, strict validation, schema generation and secret-free
//! fixture hygiene.

#![allow(clippy::too_many_lines)]

use atrium_contracts::ops_actions::*;
use atrium_contracts::scopes::is_known_scope_str;
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationLocation};
use serde_json::{Value, json};

fn ts(value: &str) -> Timestamp {
    Timestamp::parse(value).expect("timestamp")
}

fn hash_hex(hex: &str) -> atrium_contracts::ids::Sha256Hash {
    atrium_contracts::ids::Sha256Hash::parse(&format!("sha256:{hex}")).expect("hash")
}

fn storage_key(hex: &str) -> String {
    format!("sha256/{}/{}/{}", &hex[0..2], &hex[2..4], hex)
}

fn sample_summary() -> OpsBackupDatabaseSummary {
    OpsBackupDatabaseSummary {
        table_counts: OpsBackupTableCounts {
            accounts: 4,
            projects: 2,
            tasks: 7,
            runs: 9,
            workers: 1,
            artifacts: 3,
            audit_events: 21,
            events: 35,
        },
        total_artifacts: 3,
        active_artifacts: 2,
        soft_deleted_artifacts: 1,
        purged_artifacts: 0,
        total_metadata_bytes: 4096,
        metadata_digest: "0123456789abcdef0123456789abcdef".to_owned(),
        migration_version: 16,
    }
}

fn sample_manifest() -> OpsBackupManifest {
    let hex_a = "aa".to_owned() + &"b".repeat(62);
    let mut manifest = OpsBackupManifest {
        format_version: OPS_BACKUP_FORMAT_VERSION,
        created_at: ts("2026-12-16T10:00:00.000Z"),
        database: sample_summary(),
        dump: OpsBackupFileEntry {
            file: OPS_BACKUP_DUMP_FILE_NAME.to_owned(),
            sha256: hash_hex(&"c".repeat(64)),
            size_bytes: 2048,
        },
        artifacts: vec![
            OpsBackupArtifactEntry {
                storage_key: storage_key(&hex_a),
                sha256: hash_hex(&hex_a),
                size_bytes: 1024,
            },
            OpsBackupArtifactEntry {
                storage_key: storage_key(&"dd".repeat(32)),
                sha256: hash_hex(&"dd".repeat(32)),
                size_bytes: 3072,
            },
        ],
    };
    manifest
        .artifacts
        .sort_by(|left, right| left.storage_key.cmp(&right.storage_key));
    manifest
}

fn assert_roundtrip<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let json = serde_json::to_value(value).expect("serialize");
    let parsed: T = serde_json::from_value(json).expect("deserialize");
    assert_eq!(&parsed, value);
}

#[test]
fn reason_codes_cover_required_typed_catalog_and_ops_action_scope_known() {
    let expected = [
        "incident",
        "maintenance",
        "deploy",
        "stuck_lease",
        "worker_compromised",
        "token_leak",
        "session_risk",
        "backup_restore",
        "other",
    ];
    let actual: Vec<&str> = OpsActionReasonCode::ALL
        .iter()
        .map(|code| code.as_str())
        .collect();
    assert_eq!(actual, expected);
    for code in OpsActionReasonCode::ALL {
        assert_eq!(OpsActionReasonCode::parse(code.as_str()), Some(code));
        assert_roundtrip(&code);
    }
    assert_eq!(OpsActionReasonCode::parse("unknown"), None);
    assert!(is_known_scope_str("ops:action"));
    assert!(is_known_scope_str("ops:read"));
    assert!(is_known_scope_str("ops:admin"));
}

#[test]
fn action_requests_are_strict_typed_reason_and_bounded_note() {
    let loop_request: OpsLoopActionRequest = serde_json::from_value(json!({
        "reason_code": "deploy",
        "note": "rolling restart window",
        "expected_revision": 4
    }))
    .expect("loop request");
    assert!(loop_request.validate().is_ok());
    assert_roundtrip(&loop_request);
    assert!(
        serde_json::from_value::<OpsLoopActionRequest>(json!({
            "reason_code": "deploy",
            "unexpected": true
        }))
        .is_err()
    );
    assert!(
        serde_json::from_value::<OpsLoopActionRequest>(json!({"note": "missing reason"})).is_err()
    );
    assert!(
        serde_json::from_value::<OpsLoopActionRequest>(json!({"reason_code": "made_up"})).is_err()
    );

    let run_request = OpsRunActionRequest {
        reason_code: OpsActionReasonCode::StuckLease,
        note: Some("expired lease".to_owned()),
        expected_run_revision: Some(2),
        expected_task_revision: Some(5),
    };
    assert!(run_request.validate().is_ok());
    assert_roundtrip(&run_request);
    assert!(
        serde_json::from_value::<OpsRunActionRequest>(json!({
            "reason_code": "stuck_lease",
            "force": true
        }))
        .is_err()
    );

    let long_note = OpsReasonedActionRequest {
        reason_code: OpsActionReasonCode::Other,
        note: Some("x".repeat(OPS_ACTION_NOTE_MAX_CHARS + 1)),
    };
    let issues = long_note.validate().expect_err("note too long");
    assert_eq!(issues[0].location, ValidationLocation::Body);
    assert_eq!(issues[0].path, "/note");
    let control_note = OpsReasonedActionRequest {
        reason_code: OpsActionReasonCode::Other,
        note: Some("bad\nnote".to_owned()),
    };
    assert!(control_note.validate().is_err());
    assert!(validate_ops_action_note(Some(&"ok".repeat(10))).is_ok());
}

#[test]
fn action_responses_roundtrip_without_secret_fields() {
    let loop_list = OpsLoopListView {
        server_time: ts("2026-12-16T10:00:00.000Z"),
        items: vec![OpsLoopItemView {
            project_id: atrium_contracts::ids::ProjectId::parse(
                "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
            )
            .expect("project"),
            project_name: "Fixture project".to_owned(),
            project_status: atrium_contracts::projects::ProjectStatus::Active,
            state: atrium_contracts::ops::ProjectLoopState::Paused,
            counts: atrium_contracts::ops::LoopCounts {
                queued: 1,
                ready: 2,
                running: 3,
                blocked: 0,
            },
            pause_reason: Some("provider_auth_required".to_owned()),
            pause_detail: Some("Reconnect the expired provider sign-in.".to_owned()),
            revision: 2,
            updated_by: Some(
                atrium_contracts::ids::AccountId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02")
                    .expect("account"),
            ),
            updated_at: ts("2026-12-16T09:59:00.000Z"),
            stop_reason: None,
            stop_detail: None,
            stopped_at: None,
            deadline_at: None,
        }],
        next_cursor: None,
        has_more: false,
    };
    assert_roundtrip(&loop_list);

    let loop_response = OpsLoopActionResponse {
        project_id: loop_list.items[0].project_id,
        action: OpsLoopActionKind::Pause,
        state: atrium_contracts::ops::ProjectLoopState::Paused,
        counts: loop_list.items[0].counts,
        revision: 2,
        updated_at: ts("2026-12-16T10:00:00.000Z"),
        replayed: false,
    };
    assert_roundtrip(&loop_response);

    let run_response = OpsRunActionResponse {
        run_id: atrium_contracts::ids::RunId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04")
            .expect("run"),
        task_id: atrium_contracts::ids::TaskId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03")
            .expect("task"),
        project_id: loop_list.items[0].project_id,
        action: OpsRunActionKind::Recover,
        run_status: atrium_contracts::domain::RunStatus::Failed,
        failure_reason: Some(atrium_contracts::domain::FailureReason::LeaseExpired),
        task_status: atrium_contracts::domain::TaskStatus::Ready,
        attempts_used: 1,
        infra_attempts: 1,
        new_command_id: Some(
            atrium_contracts::ids::CommandId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10")
                .expect("command"),
        ),
        replayed: false,
    };
    assert_roundtrip(&run_response);

    let worker = OpsWorkerRevokeResponse {
        worker_id: atrium_contracts::ids::WorkerId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e05")
            .expect("worker"),
        revoked_at: ts("2026-12-16T10:00:00.000Z"),
        status: "offline".to_owned(),
        revoked_agent_tokens: 1,
        active_leases: 0,
        replayed: false,
    };
    assert_roundtrip(&worker);

    let pat = OpsPatRevokeResponse {
        token_id: atrium_contracts::ids::PatId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e06")
            .expect("pat"),
        account_id: loop_list.items[0].updated_by.expect("account"),
        revoked_at: ts("2026-12-16T10:00:00.000Z"),
        replayed: false,
    };
    assert_roundtrip(&pat);
    let agent = OpsAgentTokenRevokeResponse {
        token_id: atrium_contracts::ids::AgentTokenId::parse(
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e07",
        )
        .expect("agent token"),
        worker_id: Some(worker.worker_id),
        revoked_at: ts("2026-12-16T10:00:00.000Z"),
        replayed: true,
    };
    assert_roundtrip(&agent);
    let session = OpsSessionRevokeResponse {
        session_id: atrium_contracts::ids::SessionId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e08")
            .expect("session"),
        account_id: pat.account_id,
        revoked_at: ts("2026-12-16T10:00:00.000Z"),
        revoked_current_session: true,
        replayed: false,
    };
    assert_roundtrip(&session);
    let account_sessions = OpsAccountSessionsRevokeResponse {
        account_id: pat.account_id,
        revoked_count: 3,
        includes_current_session: false,
        replayed: false,
    };
    assert_roundtrip(&account_sessions);

    let backup = OpsBackupVerifyResponse {
        verified_at: ts("2026-12-16T10:00:00.000Z"),
        healthy: true,
        metadata_digest: "abcdef0123456789".to_owned(),
        report: atrium_contracts::ops::OpsBackupVerificationView {
            verified_at: ts("2026-12-16T10:00:00.000Z"),
            healthy: true,
            total_artifacts: 3,
            active_artifacts: 2,
            soft_deleted_artifacts: 1,
            purged_artifacts: 0,
            total_metadata_bytes: 4096,
            referenced_blobs: 3,
            verified_blobs: 3,
            missing_blobs: 0,
            hash_mismatches: 0,
            size_mismatches: 0,
            unsafe_blobs: 0,
            stored_blobs: 3,
            stored_bytes: 4096,
            orphan_blobs: 0,
            orphan_bytes: 0,
            temp_files: 0,
        },
        replayed: false,
    };
    assert_roundtrip(&backup);

    let plan = OpsRestoreDrillPlanResponse {
        plan: OpsRestoreDrillPlanView {
            plan_version: 1,
            requires_owner_approval: true,
            uses_disposable_database_and_artifact_root: true,
            steps: vec!["Verify manifest".to_owned()],
            cli_command_template: "atrium-cli ops backup restore-drill --backup-dir <BACKUP_DIR> --admin-database-url-env <TEMP_DB_ADMIN_URL_ENV>".to_owned(),
            verification_checks: vec!["manifest_valid".to_owned()],
        },
        replayed: false,
    };
    assert_roundtrip(&plan);

    for value in [
        serde_json::to_value(&pat).unwrap(),
        serde_json::to_value(&agent).unwrap(),
        serde_json::to_value(&session).unwrap(),
        serde_json::to_value(&worker).unwrap(),
        serde_json::to_value(&backup).unwrap(),
    ] {
        let text = value.to_string();
        assert!(!text.contains("token_hash"));
        assert!(!text.contains("session_token"));
        assert!(!text.contains("csrf"));
        assert!(!text.contains("atr_pat_"));
        assert!(!text.contains("atr_agt_"));
    }
}

#[test]
fn backup_manifest_fixture_deserializes_validates_and_generates_schema() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/ops_backup_manifest.json"))
        .expect("manifest fixture json");
    let manifest: OpsBackupManifest =
        serde_json::from_value(fixture.clone()).expect("manifest fixture");
    assert!(manifest.validate().is_ok());
    assert_eq!(manifest.format_version, OPS_BACKUP_FORMAT_VERSION);
    assert_eq!(manifest.artifacts.len(), 2);
    assert_eq!(
        serde_json::to_value(&manifest).expect("serialize fixture"),
        fixture
    );
    let schema = serde_json::to_value(schemars::schema_for!(OpsBackupManifest)).expect("schema");
    assert_eq!(schema["type"], "object");
    assert!(schema["properties"]["database"].is_object());
    assert!(
        !serde_json::to_string(&schema)
            .expect("schema text")
            .contains("token_hash")
    );
}

#[test]
fn backup_manifest_and_verification_dtos_roundtrip_and_validate() {
    let manifest = sample_manifest();
    assert!(manifest.validate().is_ok());
    assert_roundtrip(&manifest);
    let value = serde_json::to_value(&manifest).expect("manifest json");
    assert!(value.get("artifacts").and_then(Value::as_array).is_some());
    assert!(serde_json::from_value::<OpsBackupManifest>(json!({
        "format_version": 1,
        "created_at": "2026-12-16T10:00:00.000Z",
        "database": sample_summary(),
        "dump": {"file": "database.dump", "sha256": format!("sha256:{}", "c".repeat(64)), "size_bytes": 1},
        "artifacts": [],
        "host_path": "/srv/secret"
    }))
    .is_err());

    let mut bad = manifest.clone();
    bad.dump.file = "../outside.dump".to_owned();
    assert!(bad.validate().is_err());
    let mut bad = manifest.clone();
    bad.database.total_artifacts = 99;
    assert!(bad.validate().is_err());
    let mut bad = manifest.clone();
    bad.artifacts[0].storage_key = "sha256/aa/bb/not-hex".to_owned();
    assert!(bad.validate().is_err());
    let mut bad = manifest.clone();
    bad.format_version = OPS_BACKUP_FORMAT_VERSION + 1;
    assert!(bad.validate().is_err());

    let verify = OpsBackupVerifyResult {
        format_version: 1,
        verified_at: ts("2026-12-16T10:05:00.000Z"),
        valid: false,
        manifest_valid: true,
        dump: OpsBackupFileCheck {
            present: true,
            size_ok: true,
            sha256_ok: true,
        },
        artifacts: OpsBackupArtifactCheck {
            expected: 2,
            verified: 1,
            missing: 0,
            corrupt: 1,
            extra: 0,
            unsafe_entries: 0,
            total_bytes: 1024,
        },
        database: OpsBackupDatabaseCheck {
            checked: true,
            table_counts_match: true,
            metadata_digest_matches: true,
            artifacts_healthy: false,
            verification: None,
        },
        issues: vec!["artifact_corrupt".to_owned()],
    };
    assert_roundtrip(&verify);
    let create = OpsBackupCreateResult {
        format_version: 1,
        created_at: ts("2026-12-16T10:00:00.000Z"),
        manifest_sha256: hash_hex(&"e".repeat(64)),
        dump_sha256: manifest.dump.sha256.clone(),
        artifacts_copied: 2,
        artifact_bytes: 4096,
        database: sample_summary(),
    };
    assert_roundtrip(&create);
    let drill = OpsRestoreDrillResult {
        format_version: 1,
        verified_at: ts("2026-12-16T10:10:00.000Z"),
        completed: true,
        restored_clean_database: true,
        artifacts_copied: 2,
        artifact_bytes: 4096,
        table_counts_match: true,
        metadata_digest_matches: true,
        verification: Some(backup_verification_view()),
        cleanup_completed: true,
        issues: Vec::new(),
    };
    assert_roundtrip(&drill);
    let text = serde_json::to_value(&verify).unwrap().to_string();
    assert!(!text.contains("password"));
    assert!(!text.contains("postgres://"));
}

fn backup_verification_view() -> atrium_contracts::ops::OpsBackupVerificationView {
    atrium_contracts::ops::OpsBackupVerificationView {
        verified_at: ts("2026-12-16T10:10:00.000Z"),
        healthy: true,
        total_artifacts: 3,
        active_artifacts: 2,
        soft_deleted_artifacts: 1,
        purged_artifacts: 0,
        total_metadata_bytes: 4096,
        referenced_blobs: 3,
        verified_blobs: 3,
        missing_blobs: 0,
        hash_mismatches: 0,
        size_mismatches: 0,
        unsafe_blobs: 0,
        stored_blobs: 3,
        stored_bytes: 4096,
        orphan_blobs: 0,
        orphan_bytes: 0,
        temp_files: 0,
    }
}

#[test]
fn table_counts_mismatch_helpers_report_stable_fields() {
    let base = sample_summary().table_counts;
    assert!(base.matches(&base));
    assert_eq!(base.mismatched_fields(&base), Vec::<&str>::new());
    let mut other = base;
    other.runs += 1;
    other.events += 2;
    assert!(!base.matches(&other));
    assert_eq!(base.mismatched_fields(&other), vec!["runs", "events"]);
}

#[test]
fn worker_capacity_override_contract_is_three_state_strict_and_bounded() {
    let set: OpsWorkerCapacityRequest = serde_json::from_value(json!({
        "reason_code": "maintenance",
        "capacity_override": 2,
        "build_capacity_override": 4
    }))
    .expect("capacity set request");
    assert_eq!(set.capacity_override, Some(Some(2)));
    assert_eq!(set.build_capacity_override, Some(Some(4)));
    assert!(set.validate().is_ok());
    assert_roundtrip(&set);

    let clear: OpsWorkerCapacityRequest = serde_json::from_value(json!({
        "reason_code": "other",
        "capacity_override": null,
        "build_capacity_override": null
    }))
    .expect("capacity clear request");
    assert_eq!(clear.capacity_override, Some(None));
    assert_eq!(clear.build_capacity_override, Some(None));
    assert!(clear.validate().is_ok());
    assert_roundtrip(&clear);

    let unchanged_build: OpsWorkerCapacityRequest = serde_json::from_value(json!({
        "reason_code": "maintenance",
        "capacity_override": 3
    }))
    .expect("partial update");
    assert_eq!(unchanged_build.capacity_override, Some(Some(3)));
    assert_eq!(unchanged_build.build_capacity_override, None);
    assert!(unchanged_build.validate().is_ok());

    for invalid in [
        json!({ "reason_code": "maintenance" }),
        json!({ "reason_code": "maintenance", "capacity_override": 0 }),
        json!({ "reason_code": "maintenance", "capacity_override": 65 }),
        json!({ "reason_code": "maintenance", "build_capacity_override": 0 }),
        json!({ "reason_code": "maintenance", "build_capacity_override": 13 }),
    ] {
        let request: OpsWorkerCapacityRequest =
            serde_json::from_value(invalid.clone()).expect("valid request shape");
        assert!(
            request.validate().is_err(),
            "expected semantic rejection: {invalid}"
        );
    }
    assert!(
        serde_json::from_value::<OpsWorkerCapacityRequest>(json!({
            "reason_code": "maintenance",
            "capacity_override": "2"
        }))
        .is_err()
    );
    assert!(
        serde_json::from_value::<OpsWorkerCapacityRequest>(json!({
            "reason_code": "maintenance",
            "capacity_override": 2,
            "unexpected": true
        }))
        .is_err()
    );

    let response = OpsWorkerCapacityResponse {
        worker_id: atrium_contracts::ids::WorkerId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10")
            .expect("worker"),
        capacity_slots: 2,
        recommended_capacity_slots: 4,
        build_capacity_slots: 3,
        capacity_override: Some(2),
        build_capacity_override: Some(3),
        changed: true,
        updated_at: ts("2026-12-16T10:00:00.000Z"),
        replayed: false,
    };
    assert_roundtrip(&response);
}

#[test]
fn worker_project_allow_contract_requires_reason_and_exact_name_confirmations() {
    let request: OpsWorkerProjectAllowRequest = serde_json::from_value(json!({
        "reason_code": "maintenance",
        "note": "add second trusted project",
        "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
        "confirm_project_name": "Second Project",
        "confirm_worker_name": "wsl-worker-1"
    }))
    .expect("worker project allow request");
    assert!(request.validate().is_ok());
    assert_roundtrip(&request);

    assert!(
        serde_json::from_value::<OpsWorkerProjectAllowRequest>(json!({
            "reason_code": "maintenance",
            "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
            "confirm_project_name": "Second Project"
        }))
        .is_err()
    );
    for invalid in [
        json!({
            "reason_code": "maintenance",
            "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
            "confirm_project_name": "   ",
            "confirm_worker_name": "wsl-worker-1"
        }),
        json!({
            "reason_code": "maintenance",
            "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
            "confirm_project_name": "x".repeat(OPS_WORKER_PROJECT_CONFIRM_MAX_CHARS + 1),
            "confirm_worker_name": "wsl-worker-1"
        }),
        json!({
            "reason_code": "maintenance",
            "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
            "confirm_project_name": "bad\nname",
            "confirm_worker_name": "wsl-worker-1"
        }),
    ] {
        let parsed: OpsWorkerProjectAllowRequest =
            serde_json::from_value(invalid.clone()).expect("valid shape");
        assert!(
            parsed.validate().is_err(),
            "expected semantic rejection: {invalid}"
        );
    }
    assert!(
        serde_json::from_value::<OpsWorkerProjectAllowRequest>(json!({
            "reason_code": "maintenance",
            "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
            "confirm_project_name": "Second Project",
            "confirm_worker_name": "wsl-worker-1",
            "unexpected": true
        }))
        .is_err()
    );
    assert!(
        serde_json::from_value::<OpsWorkerProjectAllowRequest>(json!({
            "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20",
            "confirm_project_name": "Second Project",
            "confirm_worker_name": "wsl-worker-1"
        }))
        .is_err()
    );

    let response = OpsWorkerProjectAllowResponse {
        worker_id: atrium_contracts::ids::WorkerId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10")
            .expect("worker"),
        project_id: request.project_id,
        project_name: "Second Project".to_owned(),
        added: true,
        allowlist_count: 2,
        replayed: false,
    };
    assert_roundtrip(&response);
    let text = serde_json::to_value(&response).unwrap().to_string();
    assert!(!text.contains("token_hash"));
    assert!(!text.contains("token_prefix"));
    assert!(!text.contains("atr_agt_"));
}

#[test]
fn ops_action_and_backup_dtos_generate_json_schemas() {
    let schemas = [
        serde_json::to_value(schemars::schema_for!(OpsLoopActionRequest)).unwrap(),
        serde_json::to_value(schemars::schema_for!(OpsRunActionRequest)).unwrap(),
        serde_json::to_value(schemars::schema_for!(OpsReasonedActionRequest)).unwrap(),
        serde_json::to_value(schemars::schema_for!(OpsWorkerCapacityRequest)).unwrap(),
        serde_json::to_value(schemars::schema_for!(OpsWorkerCapacityResponse)).unwrap(),
        serde_json::to_value(schemars::schema_for!(OpsWorkerProjectAllowRequest)).unwrap(),
        serde_json::to_value(schemars::schema_for!(OpsWorkerProjectAllowResponse)).unwrap(),
        serde_json::to_value(schemars::schema_for!(OpsBackupManifest)).unwrap(),
        serde_json::to_value(schemars::schema_for!(OpsBackupVerifyResult)).unwrap(),
        serde_json::to_value(schemars::schema_for!(OpsRestoreDrillPlanView)).unwrap(),
        serde_json::to_value(schemars::schema_for!(OpsRestoreDrillResult)).unwrap(),
    ];
    for schema in schemas {
        assert_eq!(schema["type"], "object");
        assert!(schema.get("properties").is_some());
    }
    let schema_text = serde_json::to_string(&schemars::schema_for!(OpsBackupManifest)).unwrap();
    assert!(!schema_text.contains("token_hash"));
    assert!(!schema_text.contains("password"));
}
