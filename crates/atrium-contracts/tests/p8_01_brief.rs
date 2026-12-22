//! P8-01/P8-02 contract tests: strict DTO fixtures round-trip, validation delegation, conversion
//! drafts, links/review DTOs and additive open event names.

use atrium_contracts::brief::{
    BriefContentView, BriefDocumentView, BriefEdgeView, BriefGraphView, BriefNodeKind,
    BriefNodeView, BriefStatus, ConversionCommitRequest, ConversionDraftView, CreateBriefRequest,
    UpdateBriefRequest, brief_events,
};
use atrium_contracts::brief_links::{
    BriefLinkKindView, BriefReviewActionView, BriefReviewDecisionRequest, CreateBriefLinkRequest,
};
use atrium_contracts::validation::Validate;
use serde_json::json;

#[test]
fn brief_document_fixture_round_trips_and_requests_are_strict() {
    let fixture = json!({
        "id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10",
        "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
        "title": "Checkout brief",
        "description": "## Goal\n- keep markup as text",
        "schema_version": 1,
        "revision": 3,
        "status": "draft",
        "graph": {
            "nodes": [
                {"id":"a","kind":"goal","title":"Goal","text":"","x":0.2,"y":0.3,"acceptance_criteria":["done"],"dependencies":[]},
                {"id":"b","kind":"task","title":"Task","text":"","x":0.4,"y":0.5,"acceptance_criteria":[],"dependencies":["a"],"parent_node_id":"a"}
            ],
            "edges": [{"id":"e1","from":"b","to":"a","kind":"dependency","label":""}]
        },
        "sketches": [{"id":"s","title":"Proposal","canvas_width":640,"canvas_height":480,"shapes":[{"id":"x","kind":"rectangle","x":0.1,"y":0.1,"width":0.2,"height":0.2,"label":"Button"}]}],
        "created_at": "2026-12-15T10:00:00.000Z",
        "updated_at": "2026-12-15T10:05:00.000Z"
    });
    let view: BriefDocumentView = serde_json::from_value(fixture.clone()).expect("fixture parses");
    assert_eq!(view.status, BriefStatus::Draft);
    assert!(!view.is_primary && !view.is_reference);
    assert_eq!(view.graph.nodes[0].kind, BriefNodeKind::Goal);
    let encoded = serde_json::to_value(&view).expect("serializes");
    let decoded: BriefDocumentView = serde_json::from_value(encoded).expect("round-trip");
    assert_eq!(decoded, view);

    // Strict requests reject unknown fields.
    for field in ["is_reference", "is_primary"] {
        let body = json!({"title":"x", (field):true});
        assert!(serde_json::from_value::<CreateBriefRequest>(body.clone()).is_err());
        assert!(serde_json::from_value::<UpdateBriefRequest>(body).is_err());
    }
    assert!(
        serde_json::from_value::<atrium_contracts::brief::ClassifyBriefRequest>(
            json!({"is_primary":true, "is_reference":false})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<CreateBriefRequest>(json!({"title":"x","unknown":1})).is_err()
    );
    assert!(serde_json::from_value::<UpdateBriefRequest>(json!({"title":"x","extra":2})).is_err());
    assert!(
        serde_json::from_value::<CreateBriefLinkRequest>(
            json!({"kind":"capture","target_id":"0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00","extra":1})
        )
        .is_err()
    );

    // Content validation delegates to core: raw HTML and dependency cycles are rejected.
    let bad = BriefContentView {
        title: "Bad".to_owned(),
        description: "<script>alert(1)</script>".to_owned(),
        graph: BriefGraphView::default(),
        sketches: vec![],
        workspace: atrium_contracts::brief::empty_brief_workspace(),
    };
    assert!(bad.validate().is_err());
    let cyclic = BriefContentView {
        title: "Cycle".to_owned(),
        description: String::new(),
        workspace: atrium_contracts::brief::empty_brief_workspace(),
        graph: BriefGraphView {
            nodes: vec![
                BriefNodeView {
                    id: "a".to_owned(),
                    kind: BriefNodeKind::Dependency,
                    title: "A".to_owned(),
                    text: String::new(),
                    x: 0.1,
                    y: 0.1,
                    acceptance_criteria: vec![],
                    dependencies: vec!["b".to_owned()],
                    parent_node_id: None,
                    sketch_id: None,
                },
                BriefNodeView {
                    id: "b".to_owned(),
                    kind: BriefNodeKind::Dependency,
                    title: "B".to_owned(),
                    text: String::new(),
                    x: 0.2,
                    y: 0.2,
                    acceptance_criteria: vec![],
                    dependencies: vec!["a".to_owned()],
                    parent_node_id: None,
                    sketch_id: None,
                },
            ],
            edges: vec![BriefEdgeView {
                id: "e1".to_owned(),
                from: "a".to_owned(),
                to: "b".to_owned(),
                kind: atrium_contracts::brief::BriefEdgeKind::Dependency,
                label: String::new(),
            }],
        },
        sketches: vec![],
    };
    assert!(cyclic.validate().is_err());
}

#[test]
fn conversion_and_review_dtos_validate_and_events_are_open_strings() {
    let draft = ConversionDraftView {
        node_id: "task".to_owned(),
        title: "Task".to_owned(),
        description: "Desc".to_owned(),
        kind: atrium_contracts::domain::TaskKind::Implementation,
        priority: 0,
        role_key: Some("programmer".to_owned()),
        acceptance_criteria: vec!["works".to_owned()],
        dependency_node_ids: vec![],
        parent_node_id: None,
        is_goal: false,
    };
    let commit = ConversionCommitRequest {
        drafts: vec![draft.clone()],
        expected_revision: Some(1),
    };
    assert!(commit.validate().is_ok());
    let bad = ConversionCommitRequest {
        drafts: vec![ConversionDraftView {
            title: String::new(),
            ..draft
        }],
        expected_revision: None,
    };
    assert!(bad.validate().is_err());

    let decision = BriefReviewDecisionRequest {
        expected_revision: Some(2),
        feedback: Some("x".repeat(4001)),
    };
    assert!(decision.validate().is_err());
    assert_eq!(
        BriefLinkKindView::parse("knowledge_document"),
        Some(BriefLinkKindView::KnowledgeDocument)
    );
    assert_eq!(
        BriefReviewActionView::parse("changes_requested"),
        Some(BriefReviewActionView::ChangesRequested)
    );
    for name in [
        brief_events::BRIEF_CREATED,
        brief_events::BRIEF_UPDATED,
        brief_events::BRIEF_ARCHIVED,
        brief_events::BRIEF_CONVERTED,
        brief_events::BRIEF_APPROVED,
        brief_events::BRIEF_CHANGES_REQUESTED,
    ] {
        assert!(atrium_contracts::events::EventType::parse(name).is_ok());
    }
}

#[test]
fn mcp_brief_update_draft_input_validates_workspace_object_and_cap() {
    let parse = |workspace: serde_json::Value| {
        serde_json::from_value::<atrium_contracts::mcp::BriefUpdateDraftInput>(json!({
            "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
            "brief_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10",
            "expected_revision": 1,
            "workspace": workspace
        }))
        .expect("valid input envelope")
    };
    let valid = parse(json!({ "schema_version": 2, "spec_nodes": [] }));
    assert!(valid.validate().is_ok());
    let non_object = parse(json!("not-an-object"));
    assert!(non_object.validate().is_err());
    let oversized = parse(json!({
        "padding": "x".repeat(atrium_contracts::brief::MAX_BRIEF_WORKSPACE_BYTES)
    }));
    assert!(oversized.validate().is_err());
    let bad_id = parse(json!({}));
    let mut bad_id = bad_id;
    bad_id.brief_id = "not-a-uuid".to_owned();
    assert!(bad_id.validate().is_err());
}
