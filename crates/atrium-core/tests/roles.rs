//! Canonical role catalog, QA prompt template, default roster and role-scoped knowledge tests.

use atrium_core::TaskKind;
use atrium_core::knowledge::{
    CANONICAL_ROLE_KEYS, KnowledgeCaps, KnowledgeCitation, KnowledgeDocumentDraft, KnowledgeScope,
    is_canonical_role_key, validate_document_fields,
};
use atrium_core::prompt::{
    AgentPromptInput, KnowledgeEntry, KnowledgeScope as PromptKnowledgeScope, PromptCaps,
    SECTION_ROLE_TEMPLATE, render_agent_prompt, render_role_prompt_template, role_prompt_template,
};
use atrium_core::roles::{
    CANONICAL_ROLES, DEFAULT_ROSTER, default_roster_for_role, role_definition,
};

#[test]
fn canonical_roles_include_qa_and_preserve_existing_roles() {
    for key in ["orchestrator", "programmer", "reviewer", "qa"] {
        assert!(CANONICAL_ROLE_KEYS.contains(&key));
        assert!(is_canonical_role_key(key));
        let role = role_definition(key).expect("canonical definition");
        assert_ne!(role.name, "");
        assert_ne!(role.description, "");
        assert_ne!(role.agent_name, "");
        assert_ne!(role.prompt_template, "");
        assert_ne!(role.permissions.len(), 0);
    }
    assert_eq!(CANONICAL_ROLES.len(), 4);
    assert!(!is_canonical_role_key("tester"));
    let qa_prompt = role_prompt_template("qa").expect("qa prompt template");
    assert!(qa_prompt.to_lowercase().contains("qa"));
    assert!(
        render_role_prompt_template("qa", &PromptCaps::default())
            .expect("rendered qa template")
            .text
            .contains("You are a QA engineer")
    );
    assert!(render_role_prompt_template("unknown", &PromptCaps::default()).is_none());
}

#[test]
fn default_roster_has_aria_and_covers_orchestrator_programmer_reviewer_qa() {
    let aria = DEFAULT_ROSTER
        .iter()
        .find(|agent| agent.name == "Aria")
        .expect("Aria in default roster");
    assert_eq!(aria.role_key, "orchestrator");
    assert!(
        default_roster_for_role("programmer").count() >= 2,
        "multiple programmers expected"
    );
    assert!(default_roster_for_role("reviewer").count() >= 1);
    assert!(default_roster_for_role("qa").count() >= 1);
    let mut desks: Vec<i32> = DEFAULT_ROSTER
        .iter()
        .map(|agent| agent.desk_index)
        .collect();
    desks.sort_unstable();
    desks.dedup();
    assert_eq!(desks.len(), DEFAULT_ROSTER.len());
}

#[test]
fn qa_role_scoped_knowledge_and_prompt_template_are_accepted() {
    let draft = KnowledgeDocumentDraft {
        stable_key: None,
        scope: KnowledgeScope::Role,
        role_key: Some("qa".to_owned()),
        title: "QA checks".to_owned(),
        summary: Some("Regression guidance".to_owned()),
        body: "Exercise the acceptance criteria and edge cases.".to_owned(),
        citations: Vec::<KnowledgeCitation>::new(),
    };
    validate_document_fields(&draft, &KnowledgeCaps::default()).expect("qa knowledge accepted");

    let input = AgentPromptInput {
        project_name: "Atrium".to_owned(),
        role_key: Some("qa".to_owned()),
        default_branch: "dev".to_owned(),
        verify_command: Some("cargo test".to_owned()),
        task_title: "Verify checkout flow".to_owned(),
        task_description: "Check the checkout flow.".to_owned(),
        acceptance_criteria: "No regressions.".to_owned(),
        task_kind: TaskKind::Implementation,
        priority: Some(2),
        attempt: 1,
        retry_guidance: None,
        previous_feedback: None,
        failure_reason: None,
        knowledge: vec![
            KnowledgeEntry {
                document_id: "role-qa".to_owned(),
                scope: PromptKnowledgeScope::Role,
                role_key: Some("qa".to_owned()),
                title: "QA guidelines".to_owned(),
                body: "Verify edge cases.".to_owned(),
            },
            KnowledgeEntry {
                document_id: "role-programmer".to_owned(),
                scope: PromptKnowledgeScope::Role,
                role_key: Some("programmer".to_owned()),
                title: "Programmer guidelines".to_owned(),
                body: "Not for QA.".to_owned(),
            },
        ],
        evidence: Vec::new(),
        visual_context: Vec::new(),
        output_language: None,
    };
    let rendered = render_agent_prompt(&input, &PromptCaps::default());
    assert!(rendered.text.contains(SECTION_ROLE_TEMPLATE));
    assert!(rendered.text.contains("role: qa"));
    assert!(rendered.text.contains("You are a QA engineer"));
    assert!(rendered.text.contains("role-qa"));
    assert!(!rendered.text.contains("role-programmer"));
}
