//! P3-05 additive knowledge contract tests: strict request validation, JSON round-trips,
//! core enum alignment and JSON Schema generation (no committed schema artifacts are touched).

#![allow(clippy::too_many_lines)]

mod common;

use atrium_contracts::common::{ActorRef, Metadata};
use atrium_contracts::knowledge::{
    KnowledgeActiveDocumentView, KnowledgeActiveSliceView, KnowledgeCitation,
    KnowledgeCitationKind, KnowledgeDecisionRequest, KnowledgeDocumentOrigin,
    KnowledgeDocumentStatus, KnowledgeDocumentView, KnowledgeHistoryAction,
    KnowledgeHistoryEntryView, KnowledgeHistoryView, KnowledgeListQuery, KnowledgePage,
    KnowledgeScope, ProposeKnowledgeRequest,
};
use atrium_contracts::validation::{Validate, ValidationLocation};
use atrium_core::knowledge as core_knowledge;
use common::*;
use schemars::schema_for;
use serde_json::json;

fn proposal_json() -> serde_json::Value {
    json!({
        "title": "Project style",
        "summary": "Short guidance",
        "body": "Use the shared error envelope and never log secrets.",
        "scope": "project",
        "stable_key": "code-style",
        "citations": [
            {"kind": "task", "reference": TASK_ID, "label": "Task"},
            {"kind": "url", "reference": "https://docs.example.test/guide/one"}
        ]
    })
}

#[test]
fn proposal_request_roundtrip_and_strict_unknown_fields() {
    let value = proposal_json();
    let request: ProposeKnowledgeRequest = serde_json::from_value(value.clone()).expect("parse");
    assert_eq!(request.scope, KnowledgeScope::Project);
    assert_eq!(request.stable_key.as_deref(), Some("code-style"));
    assert_eq!(request.citations.len(), 2);
    assert_eq!(request.citations[0].kind, KnowledgeCitationKind::Task);
    assert_eq!(serde_json::to_value(&request).expect("serialize"), value);
    assert!(request.validate().is_ok());

    let mut unknown = proposal_json();
    unknown["status"] = json!("active");
    assert!(serde_json::from_value::<ProposeKnowledgeRequest>(unknown).is_err());

    let mut no_scope = proposal_json();
    no_scope.as_object_mut().unwrap().remove("scope");
    assert!(serde_json::from_value::<ProposeKnowledgeRequest>(no_scope).is_err());
}

#[test]
fn proposal_validation_uses_core_caps_secrets_and_reserved_keys() {
    let mut request: ProposeKnowledgeRequest =
        serde_json::from_value(proposal_json()).expect("parse");
    request.title = "x".repeat(201);
    let issues = request.validate().expect_err("title too long");
    assert!(issues.iter().any(|issue| {
        issue.location == ValidationLocation::Body
            && issue.path == "/title"
            && issue.code == "too_long"
    }));

    let secret = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
    let mut secret_request: ProposeKnowledgeRequest =
        serde_json::from_value(proposal_json()).expect("parse");
    secret_request.body = format!("Never store {secret}");
    let issues = secret_request.validate().expect_err("secret rejected");
    assert!(
        issues
            .iter()
            .any(|issue| { issue.path == "/body" && issue.code == "secret_detected" })
    );
    for issue in &issues {
        assert!(!issue.message.contains(secret));
    }

    let mut reserved: ProposeKnowledgeRequest =
        serde_json::from_value(proposal_json()).expect("parse");
    reserved.stable_key = Some("project-guidelines".to_owned());
    let issues = reserved.validate().expect_err("reserved curator key");
    assert!(
        issues
            .iter()
            .any(|issue| { issue.path == "/stable_key" && issue.code == "reserved_key" })
    );

    let mut role_mismatch: ProposeKnowledgeRequest =
        serde_json::from_value(proposal_json()).expect("parse");
    role_mismatch.scope = KnowledgeScope::Role;
    role_mismatch.role_key = Some("tester".to_owned());
    let issues = role_mismatch.validate().expect_err("unknown role");
    assert!(
        issues
            .iter()
            .any(|issue| { issue.path == "/role_key" && issue.code == "invalid_enum" })
    );

    let mut bad_citation: ProposeKnowledgeRequest =
        serde_json::from_value(proposal_json()).expect("parse");
    bad_citation.citations = vec![KnowledgeCitation {
        kind: KnowledgeCitationKind::Url,
        reference: "http://example.test/a".to_owned(),
        label: None,
    }];
    let issues = bad_citation.validate().expect_err("bad citation url");
    assert!(
        issues.iter().any(|issue| {
            issue.path == "/citations/0/reference" && issue.code == "invalid_format"
        })
    );
}

#[test]
fn document_view_fixture_roundtrip_and_core_enum_alignment() {
    let value = json!({
        "id": KNOWLEDGE_DOC_ID,
        "project_id": PROJECT_ID,
        "stable_key": "project-guidelines",
        "scope": "project",
        "status": "active",
        "origin": "curator",
        "title": "Project guidelines",
        "summary": "Project rules",
        "body": "Run the test suite before finishing.",
        "citations": [{"kind": "project", "reference": PROJECT_ID, "label": "Project"}],
        "content_bytes": 66,
        "version": 2,
        "supersedes_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e1b",
        "created_by": ACCOUNT_ID,
        "approved_by": null,
        "curation": {
            "actor": "orchestrator",
            "source": "auto_curator",
            "idempotency_key": "curator-1"
        },
        "revision": 3,
        "created_at": CREATED_AT,
        "updated_at": UPDATED_AT
    });
    // Null-valued optional fields are acceptable JSON; omit them in canonical serialization.
    let mut normalized = value.clone();
    if let Some(object) = normalized.as_object_mut() {
        object.remove("approved_by");
    }
    let view: KnowledgeDocumentView = serde_json::from_value(value).expect("parse view fixture");
    assert_eq!(view.id.to_string(), KNOWLEDGE_DOC_ID);
    assert_eq!(view.scope, KnowledgeScope::Project);
    assert_eq!(view.status, KnowledgeDocumentStatus::Active);
    assert_eq!(view.origin, KnowledgeDocumentOrigin::Curator);
    assert_eq!(view.version, 2);
    assert_eq!(view.revision, 3);
    assert_eq!(view.citations[0].kind, KnowledgeCitationKind::Project);
    assert_eq!(
        serde_json::to_value(&view).expect("serialize view"),
        normalized
    );

    for status in KnowledgeDocumentStatus::ALL {
        let core_status: core_knowledge::DocumentStatus = (*status).into();
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            serde_json::to_value(core_status).unwrap()
        );
    }
    for kind in KnowledgeCitationKind::ALL {
        let core_kind: core_knowledge::CitationKind = (*kind).into();
        assert_eq!(
            serde_json::to_value(kind).unwrap(),
            serde_json::to_value(core_kind).unwrap()
        );
    }
    for scope in [KnowledgeScope::Project, KnowledgeScope::Role] {
        let core_scope: core_knowledge::KnowledgeScope = scope.into();
        assert_eq!(
            serde_json::to_value(scope).unwrap(),
            serde_json::to_value(core_scope).unwrap()
        );
    }
}

#[test]
fn decision_history_active_slice_and_list_query_contracts() {
    let decision: KnowledgeDecisionRequest =
        serde_json::from_value(json!({"expected_revision": 2, "note": "Looks good"}))
            .expect("decision");
    assert!(decision.validate().is_ok());
    let secret = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
    let bad_decision: KnowledgeDecisionRequest = serde_json::from_value(json!({
        "note": format!("token {secret}")
    }))
    .expect("decision");
    let issues = bad_decision.validate().expect_err("secret note");
    assert_eq!(issues[0].path, "/note");
    assert_eq!(issues[0].code, "secret_detected");
    assert!(!issues[0].message.contains(secret));
    assert!(
        serde_json::from_value::<KnowledgeDecisionRequest>(json!({"unexpected": true})).is_err()
    );

    let history_entry = KnowledgeHistoryEntryView {
        action: KnowledgeHistoryAction::Approved,
        status_after: KnowledgeDocumentStatus::Active,
        version: 1,
        actor: ActorRef::user(ACCOUNT_ID),
        provenance: Some(Metadata::from_iter([(
            "path".to_owned(),
            json!("human_approval"),
        )])),
        supersedes_id: None,
        superseded_by: None,
        note: Some("Approved".to_owned()),
        created_at: ts(UPDATED_AT),
    };
    let history = KnowledgeHistoryView {
        document_id: id(KNOWLEDGE_DOC_ID),
        project_id: id(PROJECT_ID),
        stable_key: Some("code-style".to_owned()),
        scope: KnowledgeScope::Project,
        role_key: None,
        versions: Vec::new(),
        history: vec![history_entry],
    };
    let encoded = serde_json::to_value(&history).expect("history json");
    let decoded: KnowledgeHistoryView =
        serde_json::from_value(encoded.clone()).expect("history roundtrip");
    assert_eq!(decoded, history);
    assert_eq!(encoded["history"][0]["action"], json!("approved"));

    let slice = KnowledgeActiveSliceView {
        project_id: id(PROJECT_ID),
        role_key: Some("programmer".to_owned()),
        team_id: None,
        documents: vec![KnowledgeActiveDocumentView {
            document_id: id(KNOWLEDGE_DOC_ID),
            stable_key: Some("role-guidelines-programmer".to_owned()),
            scope: KnowledgeScope::Role,
            role_key: Some("programmer".to_owned()),
            team_id: None,
            title: "Programmer guidelines".to_owned(),
            summary: None,
            body: "Keep changes small.".to_owned(),
            citations: vec![KnowledgeCitation {
                kind: KnowledgeCitationKind::Task,
                reference: TASK_ID.to_owned(),
                label: Some("Task".to_owned()),
            }],
            content_bytes: 18,
            revision: 1,
        }],
        total_bytes: 18,
        truncated: false,
    };
    let encoded = serde_json::to_value(&slice).expect("slice json");
    let decoded: KnowledgeActiveSliceView =
        serde_json::from_value(encoded).expect("slice roundtrip");
    assert_eq!(decoded, slice);

    let query: KnowledgeListQuery = serde_json::from_value(json!({
        "limit": 25,
        "status": ["active"],
        "scope": "role",
        "role_key": "reviewer",
        "stable_key": "role-guidelines-reviewer"
    }))
    .expect("query");
    assert!(query.validate().is_ok());
    let invalid_query = KnowledgeListQuery {
        limit: Some(201),
        role_key: Some("tester".to_owned()),
        ..KnowledgeListQuery::default()
    };
    let issues = invalid_query.validate().expect_err("invalid query");
    assert!(issues.iter().any(|issue| issue.path == "/limit"));
    assert!(issues.iter().any(|issue| issue.path == "/role_key"));
}

#[test]
fn knowledge_dtos_generate_deterministic_json_schemas() {
    let request_schema = schema_for!(ProposeKnowledgeRequest);
    let value = serde_json::to_value(&request_schema).expect("request schema");
    assert_eq!(value["type"], json!("object"));
    let required: Vec<&str> = value["required"]
        .as_array()
        .expect("required fields")
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    assert!(required.contains(&"title"));
    assert!(required.contains(&"body"));
    assert!(required.contains(&"scope"));
    assert!(!required.contains(&"citations"));
    assert_eq!(value["additionalProperties"], json!(false));

    let view_schema =
        serde_json::to_value(schema_for!(KnowledgeDocumentView)).expect("view schema");
    assert_eq!(view_schema["type"], json!("object"));
    assert!(view_schema["properties"]["status"].is_object());
    assert!(view_schema["properties"]["origin"].is_object());

    let history_schema =
        serde_json::to_value(schema_for!(KnowledgeHistoryView)).expect("history schema");
    assert!(history_schema["properties"]["versions"].is_object());
    let page_schema = serde_json::to_value(schema_for!(KnowledgePage)).expect("page schema");
    assert!(page_schema["type"].is_string() || page_schema["$ref"].is_string());

    let _ = schema_for!(KnowledgeActiveSliceView);
    let _ = schema_for!(KnowledgeDecisionRequest);
    let _ = schema_for!(KnowledgeListQuery);
}
