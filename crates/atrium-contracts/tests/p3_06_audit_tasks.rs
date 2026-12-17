//! P3-06 contract tests: audit report DTO validation/caps/redaction, deterministic finding keys,
//! remediation planning/idempotent selection, event payload fixtures and worker result roundtrip.

#![allow(clippy::too_many_lines)]

use atrium_contracts::audit_tasks::{
    AUDIT_FINDING_DISMISSED_EVENT, AUDIT_FINDING_RESTORED_EVENT, AUDIT_REMEDIATION_CREATED_EVENT,
    AUDIT_REPORT_CREATED_EVENT, AUDIT_REPORT_PROMPT_CONTRACT, AUDIT_REPORT_SCHEMA_VERSION,
    AuditFinding, AuditFindingDismissedPayload, AuditFindingRestoredPayload, AuditFindingSeverity,
    AuditFindingStatus, AuditFindingView, AuditRedactionInfo, AuditRemediationCreatedPayload,
    AuditReportCreatedPayload, AuditReportId, AuditReportPayload, AuditScope,
    CreateRemediationTasksRequest, DismissFindingRequest, MAX_AUDIT_DISMISS_REASON_CHARS,
    MAX_AUDIT_FINDINGS, MAX_AUDIT_REPORT_BYTES, RemediationSelectionMode, RestoreFindingRequest,
    audit_report_bytes, derive_finding_key, is_safe_audit_reference, is_valid_finding_key,
    plan_remediation, redact_audit_report, validate_and_redact_audit_report,
};
use atrium_contracts::ids::{RunId, TaskId};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{CommandResultPayload, RunTaskResult};
use serde_json::json;
use uuid::Uuid;

const FAKE_SECRET: &str = "atr_pat_TEST_p306_contract_secret_0123456789abcdef";

fn uuid7(suffix: &str) -> Uuid {
    Uuid::parse_str(&format!("0193b7a2-5c1e-7f30-9a44-2b8f1c6d{suffix}")).expect("uuid7")
}

fn report_id() -> AuditReportId {
    AuditReportId::from_uuid(uuid7("9e01"))
}

fn finding(key: &str, severity: AuditFindingSeverity) -> AuditFinding {
    AuditFinding {
        finding_key: key.to_owned(),
        severity,
        title: Some(format!("Finding {key}")),
        description: format!("Description for {key}."),
        evidence_refs: vec!["src/lib.rs:10".to_owned(), "artifact:sha256:abc".to_owned()],
        recommended_remediation: format!("Fix {key}."),
    }
}

fn sample_report() -> AuditReportPayload {
    AuditReportPayload {
        schema_version: AUDIT_REPORT_SCHEMA_VERSION,
        summary: "Security audit found two actionable issues.".to_owned(),
        scope: AuditScope {
            description: "Repository source and auth handlers".to_owned(),
            paths: vec!["src/".to_owned(), "crates/".to_owned()],
        },
        findings: vec![
            finding("missing-auth-check", AuditFindingSeverity::High),
            finding("weak-error-redaction", AuditFindingSeverity::Medium),
        ],
    }
}

fn roundtrip<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let encoded = serde_json::to_value(value).expect("serialize");
    let decoded: T = serde_json::from_value(encoded).expect("deserialize");
    assert_eq!(&decoded, value);
}

#[test]
fn audit_report_fixture_roundtrip_caps_and_strict_validation() {
    let report = sample_report();
    assert!(report.validate().is_ok());
    roundtrip(&report);

    // Strict unknown fields are rejected on report, scope and finding payloads.
    let mut value = serde_json::to_value(&report).expect("json");
    value["extra"] = json!(true);
    assert!(serde_json::from_value::<AuditReportPayload>(value).is_err());
    let mut value = serde_json::to_value(&report).expect("json");
    value["findings"][0]["extra"] = json!(true);
    assert!(serde_json::from_value::<AuditReportPayload>(value).is_err());
    let mut value = serde_json::to_value(&report).expect("json");
    value["scope"]["extra"] = json!(true);
    assert!(serde_json::from_value::<AuditReportPayload>(value).is_err());

    // Severity allowlist is strict.
    for severity in AuditFindingSeverity::ALL {
        roundtrip(severity);
    }
    let mut bad_severity = serde_json::to_value(&report).expect("json");
    bad_severity["findings"][0]["severity"] = json!("blocker");
    assert!(serde_json::from_value::<AuditReportPayload>(bad_severity).is_err());

    // Schema version, empty summary/scope, key format/uniqueness, severity/title/text caps.
    let mut bad = report.clone();
    bad.schema_version = 2;
    assert!(
        bad.validate()
            .unwrap_err()
            .iter()
            .any(|i| i.path == "/schema_version")
    );
    let mut bad = report.clone();
    bad.summary = "   ".to_owned();
    assert!(
        bad.validate()
            .unwrap_err()
            .iter()
            .any(|i| i.path == "/summary")
    );
    let mut bad = report.clone();
    bad.scope.description = String::new();
    assert!(
        bad.validate()
            .unwrap_err()
            .iter()
            .any(|i| i.path == "/scope/description")
    );
    let mut bad = report.clone();
    bad.findings[0].finding_key = "Bad Key".to_owned();
    assert!(
        bad.validate()
            .unwrap_err()
            .iter()
            .any(|i| i.path == "/findings/0/finding_key")
    );
    let mut bad = report.clone();
    bad.findings[1].finding_key = bad.findings[0].finding_key.clone();
    assert!(
        bad.validate()
            .unwrap_err()
            .iter()
            .any(|i| i.path == "/findings/1/finding_key" && i.code == "duplicate")
    );
    let mut bad = report.clone();
    bad.findings[0].description = "x".repeat(4_001);
    assert!(
        bad.validate()
            .unwrap_err()
            .iter()
            .any(|i| i.path == "/findings/0/description")
    );
    let mut bad = report.clone();
    bad.findings[0].recommended_remediation = String::new();
    assert!(
        bad.validate()
            .unwrap_err()
            .iter()
            .any(|i| i.path == "/findings/0/recommended_remediation")
    );
    let mut bad = report.clone();
    bad.findings[0].evidence_refs = vec!["src/a.rs".to_owned(); 21];
    assert!(
        bad.validate()
            .unwrap_err()
            .iter()
            .any(|i| i.path == "/findings/0/evidence_refs")
    );
    let mut bad = report.clone();
    bad.findings = (0..=MAX_AUDIT_FINDINGS)
        .map(|index| finding(&format!("finding-{index}"), AuditFindingSeverity::Low))
        .collect();
    assert!(
        bad.validate()
            .unwrap_err()
            .iter()
            .any(|i| i.path == "/findings")
    );

    // Clean audit with zero findings is valid when summary/scope are present.
    let mut clean = report.clone();
    clean.findings.clear();
    assert!(clean.validate().is_ok());
    // Oversized serialized payload is rejected.
    let mut huge = report.clone();
    huge.findings = (0..MAX_AUDIT_FINDINGS)
        .map(|index| AuditFinding {
            finding_key: format!("finding-{index}"),
            severity: AuditFindingSeverity::Low,
            title: None,
            description: "d".repeat(4_000),
            evidence_refs: vec!["src/a.rs".to_owned(); 10],
            recommended_remediation: "r".repeat(4_000),
        })
        .collect();
    assert!(audit_report_bytes(&huge) > MAX_AUDIT_REPORT_BYTES);
    assert!(
        huge.validate()
            .unwrap_err()
            .iter()
            .any(|i| i.code == "too_long")
    );
}

#[test]
fn audit_report_rejects_unsafe_references_and_host_paths() {
    assert!(is_safe_audit_reference("src/lib.rs:12"));
    assert!(is_safe_audit_reference("artifact:sha256:abcdef"));
    assert!(!is_safe_audit_reference("/home/user/secret.txt"));
    assert!(!is_safe_audit_reference("C:\\Users\\owner\\secret.txt"));
    assert!(!is_safe_audit_reference("\\\\server\\share\\file"));
    assert!(!is_safe_audit_reference("~/secret"));
    assert!(!is_safe_audit_reference("file:///etc/passwd"));
    assert!(!is_safe_audit_reference("../outside/secret"));
    assert!(!is_safe_audit_reference("src/\0evil"));
    assert!(!is_safe_audit_reference(""));

    let mut report = sample_report();
    report.findings[0].evidence_refs = vec!["/home/erik/secret".to_owned()];
    let issues = report.validate().unwrap_err();
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/findings/0/evidence_refs/0"
                && issue.code == "invalid_format")
    );
    report.findings[0].evidence_refs = vec!["src/lib.rs".to_owned()];
    report.scope.paths = vec!["C:\\Users\\erik".to_owned()];
    assert!(
        report
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/scope/paths/0")
    );
}

#[test]
fn audit_report_redaction_removes_secrets_and_records_metadata() {
    let mut report = sample_report();
    report.summary = format!("Leaked {FAKE_SECRET} in summary.");
    report.scope.description = "Authorization: Bearer TEST_BearerSecret123".to_owned();
    report.findings[0].description = "password=hunter2 appears here".to_owned();
    report.findings[0].evidence_refs = vec![format!("log:{FAKE_SECRET}")];
    report.findings[0].recommended_remediation =
        "Rotate atr_agt_TEST_agent_secret_value".to_owned();
    report.findings[1].title = Some("Connect postgres://u:TEST_DbPass@host/db".to_owned());

    let (redacted, info) = validate_and_redact_audit_report(&report).expect("redact");
    assert!(info.redacted);
    assert!(info.redacted_fields >= 5);
    let encoded = serde_json::to_string(&redacted).expect("json");
    for secret in [
        FAKE_SECRET,
        "TEST_BearerSecret123",
        "hunter2",
        "atr_agt_TEST_agent_secret_value",
        "TEST_DbPass",
    ] {
        assert!(!encoded.contains(secret), "secret leaked: {secret}");
    }
    assert!(encoded.contains("[REDACTED]"));
    assert!(redacted.validate().is_ok());
    // Redaction is idempotent and reports no further changes.
    let (again, info_again) = redact_audit_report(&redacted);
    assert_eq!(again, redacted);
    assert!(!info_again.redacted);
    assert_eq!(info_again.redacted_fields, 0);
    // A field "changed" count is deterministic.
    let (_, second) = redact_audit_report(&report);
    assert_eq!(info, second);
}

#[test]
fn finding_keys_are_deterministic_and_remediation_planning_is_stable_and_idempotent() {
    assert!(is_valid_finding_key("missing-auth-check"));
    assert!(is_valid_finding_key("a1-b2"));
    assert!(!is_valid_finding_key(""));
    assert!(!is_valid_finding_key("Upper-Case"));
    assert!(!is_valid_finding_key("-leading"));
    assert!(!is_valid_finding_key("trailing-"));
    assert!(!is_valid_finding_key("double--hyphen"));
    assert!(!is_valid_finding_key(&"a".repeat(65)));

    let first = derive_finding_key("Missing authentication check in handler!");
    let second = derive_finding_key("  Missing authentication check in handler!  ");
    assert_eq!(first, second);
    assert!(is_valid_finding_key(&first));
    assert!(first.len() <= 64);
    assert_ne!(first, derive_finding_key("Different issue"));
    assert!(is_valid_finding_key(&derive_finding_key("!!!")));

    let report = sample_report();
    let report_id = report_id();
    let all = CreateRemediationTasksRequest {
        mode: RemediationSelectionMode::All,
        finding_keys: Vec::new(),
        priority: Some(7),
        role_key: Some("programmer".to_owned()),
        parent_id: Some(TaskId::from_uuid(uuid7("9e03"))),
    };
    assert!(all.validate().is_ok());
    let drafts = plan_remediation(report_id, &report, &all).expect("plan all");
    assert_eq!(drafts.len(), 2);
    assert_eq!(drafts[0].finding_key, "missing-auth-check");
    assert_eq!(drafts[1].finding_key, "weak-error-redaction");
    // Deterministic across repeated planning calls.
    assert_eq!(drafts, plan_remediation(report_id, &report, &all).unwrap());
    for draft in &drafts {
        assert!(draft.title.chars().count() <= 200);
        assert!(draft.description.contains(&report_id.to_string()));
        assert!(draft.description.contains(&draft.finding_key));
        assert!(draft.acceptance_criteria.contains(&report_id.to_string()));
        assert!(draft.acceptance_criteria.contains(&draft.finding_key));
        assert_eq!(draft.priority, 7);
        assert_eq!(draft.role_key.as_deref(), Some("programmer"));
        assert_eq!(draft.parent_id, all.parent_id);
    }

    // Selected selection keeps report finding order and requires explicit existing keys.
    let selected = CreateRemediationTasksRequest {
        mode: RemediationSelectionMode::Selected,
        finding_keys: vec!["weak-error-redaction".to_owned()],
        priority: None,
        role_key: None,
        parent_id: None,
    };
    let drafts = plan_remediation(report_id, &report, &selected).expect("plan selected");
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].finding_key, "weak-error-redaction");
    assert_eq!(drafts[0].priority, 0);

    let reversed = CreateRemediationTasksRequest {
        mode: RemediationSelectionMode::Selected,
        finding_keys: vec![
            "weak-error-redaction".to_owned(),
            "missing-auth-check".to_owned(),
        ],
        ..all.clone()
    };
    let drafts = plan_remediation(report_id, &report, &reversed).expect("plan order");
    assert_eq!(drafts[0].finding_key, "missing-auth-check");
    assert_eq!(drafts[1].finding_key, "weak-error-redaction");

    // Validation: selected empty/duplicate/unknown, all with keys, no findings, caps.
    let mut issues = plan_remediation(
        report_id,
        &report,
        &CreateRemediationTasksRequest {
            mode: RemediationSelectionMode::Selected,
            finding_keys: Vec::new(),
            priority: None,
            role_key: None,
            parent_id: None,
        },
    )
    .unwrap_err();
    assert!(issues.iter().any(|i| i.path == "/finding_keys"));
    issues = plan_remediation(
        report_id,
        &report,
        &CreateRemediationTasksRequest {
            mode: RemediationSelectionMode::Selected,
            finding_keys: vec!["missing-key".to_owned()],
            priority: None,
            role_key: None,
            parent_id: None,
        },
    )
    .unwrap_err();
    assert!(issues.iter().any(|i| i.code == "invalid_reference"));
    assert!(
        plan_remediation(
            report_id,
            &report,
            &CreateRemediationTasksRequest {
                mode: RemediationSelectionMode::All,
                finding_keys: vec!["missing-auth-check".to_owned()],
                priority: None,
                role_key: None,
                parent_id: None,
            },
        )
        .is_err()
    );
    let mut clean = report.clone();
    clean.findings.clear();
    assert!(
        plan_remediation(report_id, &clean, &all)
            .unwrap_err()
            .iter()
            .any(|i| i.code == "empty")
    );
    // Planning redacts secrets in task text.
    let mut secret_report = sample_report();
    secret_report.findings[0].recommended_remediation = format!("Never leak {FAKE_SECRET}");
    let drafts = plan_remediation(report_id, &secret_report, &all).expect("plan secret");
    let text = serde_json::to_string(&drafts).expect("json");
    assert!(!text.contains(FAKE_SECRET));
    // Finding title with secret is scrubbed too.
    assert!(text.contains("[REDACTED]"));
}

#[test]
fn audit_finding_status_views_and_dismiss_contracts_are_additive_and_bounded() {
    for status in AuditFindingStatus::ALL {
        roundtrip(status);
        assert_eq!(AuditFindingStatus::parse(status.as_str()), Some(*status));
    }
    assert_eq!(AuditFindingStatus::default(), AuditFindingStatus::Open);
    assert_eq!(AuditFindingStatus::parse("unknown"), None);

    // Legacy finding JSON without status/dismiss fields deserializes as open through the view.
    let finding = finding("missing-auth-check", AuditFindingSeverity::High);
    let view = AuditFindingView::open(&finding);
    let mut value = serde_json::to_value(&view).expect("view json");
    assert_eq!(value["status"], json!("open"));
    assert!(value.get("dismiss_reason").is_none());
    value.as_object_mut().unwrap().remove("status");
    let legacy: AuditFindingView = serde_json::from_value(value).expect("legacy finding view");
    assert_eq!(legacy.status, AuditFindingStatus::Open);
    assert_eq!(legacy.finding_key, "missing-auth-check");
    let mut bad_status = serde_json::to_value(&view).expect("view json");
    bad_status["status"] = json!("archived");
    assert!(serde_json::from_value::<AuditFindingView>(bad_status).is_err());

    // Dismiss request is strict, optional-reason, bounded and redacts secrets on normalization.
    let absent: DismissFindingRequest =
        serde_json::from_value(json!({})).expect("empty dismiss request");
    assert!(absent.validate().is_ok());
    assert_eq!(absent.normalized_reason(), None);
    let blank: DismissFindingRequest =
        serde_json::from_value(json!({"reason": "   "})).expect("blank dismiss request");
    assert!(
        blank
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/reason" && issue.code == "required")
    );
    let too_long: DismissFindingRequest = serde_json::from_value(json!({
        "reason": "x".repeat(MAX_AUDIT_DISMISS_REASON_CHARS + 1)
    }))
    .expect("long dismiss request");
    assert!(
        too_long
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/reason" && issue.code == "too_long")
    );
    let control: DismissFindingRequest =
        serde_json::from_value(json!({"reason": "bad\u{0000}reason"})).expect("control reason");
    assert!(
        control
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/reason" && issue.code == "invalid_format")
    );
    assert!(serde_json::from_value::<DismissFindingRequest>(json!({"unknown": 1})).is_err());
    let redacted: DismissFindingRequest = serde_json::from_value(json!({
        "reason": format!("Accepted risk for {FAKE_SECRET} in tests")
    }))
    .expect("secret dismiss request");
    assert!(redacted.validate().is_ok());
    let normalized = redacted.normalized_reason().expect("normalized reason");
    assert!(normalized.contains("[REDACTED]"));
    assert!(!normalized.contains(FAKE_SECRET));
    let bounded: DismissFindingRequest = serde_json::from_value(json!({
        "reason": format!("  {}  ", "r".repeat(200))
    }))
    .expect("trimmed reason");
    assert_eq!(bounded.normalized_reason(), Some("r".repeat(200)));

    let restore: RestoreFindingRequest =
        serde_json::from_value(json!({})).expect("restore request");
    assert!(restore.validate().is_ok());
    assert!(serde_json::from_value::<RestoreFindingRequest>(json!({"reason": "x"})).is_err());

    assert_eq!(AUDIT_FINDING_DISMISSED_EVENT, "audit.finding_dismissed");
    assert_eq!(AUDIT_FINDING_RESTORED_EVENT, "audit.finding_restored");
    roundtrip(&AuditFindingDismissedPayload {
        report_id: report_id(),
        finding_key: "missing-auth-check".to_owned(),
        reason: Some("Accepted risk".to_owned()),
    });
    roundtrip(&AuditFindingRestoredPayload {
        report_id: report_id(),
        finding_key: "missing-auth-check".to_owned(),
        previous_reason: Some("Accepted risk".to_owned()),
    });
}

#[test]
fn audit_event_payloads_and_worker_result_roundtrip_with_optional_report() {
    assert_eq!(AUDIT_REPORT_CREATED_EVENT, "audit.report_created");
    assert_eq!(AUDIT_REMEDIATION_CREATED_EVENT, "audit.remediation_created");
    assert!(AUDIT_REPORT_PROMPT_CONTRACT.contains("=== AUDIT REPORT CONTRACT ==="));
    assert!(AUDIT_REPORT_PROMPT_CONTRACT.contains("schema_version"));
    assert!(AUDIT_REPORT_PROMPT_CONTRACT.contains("read-only audit"));

    let id = report_id();
    let created = AuditReportCreatedPayload {
        report_id: id,
        task_id: TaskId::from_uuid(uuid7("9e03")),
        run_id: RunId::from_uuid(uuid7("9e02")),
        findings_count: 2,
        content_bytes: 512,
        redacted: false,
    };
    roundtrip(&created);
    assert_eq!(
        serde_json::to_value(&created).unwrap()["report_id"],
        json!(id.to_string())
    );
    let created_json = serde_json::to_value(&created).unwrap();
    let created_str = serde_json::to_string(&created_json).unwrap();
    assert!(!created_str.contains(FAKE_SECRET));

    let remediation = AuditRemediationCreatedPayload {
        report_id: id,
        finding_keys: vec!["missing-auth-check".to_owned()],
        remediation_task_ids: vec![TaskId::from_uuid(uuid7("9e03"))],
        created_count: 1,
    };
    roundtrip(&remediation);
    assert!(
        serde_json::to_string(&remediation)
            .unwrap()
            .contains("missing-auth-check")
    );

    assert_eq!(
        AuditRedactionInfo::default(),
        AuditRedactionInfo {
            redacted: false,
            redacted_fields: 0,
        }
    );
    let report_id_value = AuditReportId::parse(&id.to_string()).expect("parse report id");
    assert_eq!(report_id_value, id);

    // RunTaskResult optional audit_report round-trips and validates; absent field defaults None.
    let mut result = RunTaskResult {
        branch_name: None,
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base".to_owned()),
        head_commit: Some("base".to_owned()),
        commits: Vec::new(),
        changed_files: Vec::new(),
        diff_stat: None,
        diff_summary: None,
        verify: None,
        agent: None,
        reviewer: None,
        failure: None,
        dirty_tree: false,
        summary: Some("Audit clean".to_owned()),
        audit_report: Some(sample_report()),
        orchestrator_plan: None,
        artifacts: Vec::new(),
    };
    assert!(result.validate().is_ok());
    roundtrip(&result);
    let mut raw = serde_json::to_value(&result).unwrap();
    raw.as_object_mut().unwrap().remove("audit_report");
    let without: RunTaskResult = serde_json::from_value(raw).expect("without report");
    assert!(without.audit_report.is_none());
    assert!(without.validate().is_ok());
    let payload = CommandResultPayload::RunTask(result.clone());
    roundtrip(&payload);
    result.audit_report = Some(AuditReportPayload {
        schema_version: 1,
        summary: " ".to_owned(),
        scope: sample_report().scope,
        findings: Vec::new(),
    });
    assert!(
        result
            .validate()
            .unwrap_err()
            .iter()
            .any(|issue| issue.path == "/audit_report/summary")
    );
}
