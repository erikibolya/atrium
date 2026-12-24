//! Canonical role catalog, Designer/QA prompt templates, routing, default roster and role-scoped
//! knowledge tests.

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
    CANONICAL_ROLES, DEFAULT_ROSTER, default_role_for_task, default_roster_for_role,
    has_visual_ui_ux_keywords, resolve_task_role_key, role_definition, task_routes_to_designer,
};

#[test]
fn canonical_roles_are_five_ordered_with_designer_and_qa() {
    assert_eq!(
        CANONICAL_ROLE_KEYS,
        ["orchestrator", "designer", "programmer", "reviewer", "qa"]
    );
    assert_eq!(
        CANONICAL_ROLES.map(|role| role.key),
        ["orchestrator", "designer", "programmer", "reviewer", "qa"]
    );
    for key in CANONICAL_ROLE_KEYS {
        assert!(is_canonical_role_key(key));
        let role = role_definition(key).expect("canonical definition");
        assert_ne!(role.name, "");
        assert_ne!(role.description, "");
        assert_ne!(role.agent_name, "");
        assert_ne!(role.prompt_template, "");
        assert_ne!(role.permissions.len(), 0);
    }
    assert_eq!(CANONICAL_ROLES.len(), 5);
    assert!(!is_canonical_role_key("tester"));
    assert!(!is_canonical_role_key("Designer"));

    let designer = role_definition("designer").expect("designer definition");
    assert_eq!(designer.name, "Designer");
    assert_eq!(designer.agent_name, "designer");
    let designer_prompt = designer.prompt_template.to_lowercase();
    for needle in [
        "visual",
        "ui",
        "ux",
        "design studio",
        "human-only",
        "automerge",
        "test",
    ] {
        assert!(
            designer_prompt.contains(needle),
            "designer prompt missing {needle}: {}",
            designer.prompt_template
        );
    }
    let designer_permissions: std::collections::BTreeMap<_, _> =
        designer.permissions.iter().copied().collect();
    assert_eq!(designer_permissions.get("edit"), Some(&"allow"));
    assert_eq!(designer_permissions.get("shell"), Some(&"allow"));

    let designer_rendered = render_role_prompt_template("designer", &PromptCaps::default())
        .expect("rendered designer template");
    assert!(designer_rendered.text.contains("role: designer"));
    assert!(designer_rendered.text.contains("You are the designer."));

    let qa_prompt = role_prompt_template("qa").expect("qa prompt template");
    assert!(qa_prompt.to_lowercase().contains("qa"));
    assert!(qa_prompt.to_lowercase().contains("independent"));
    assert!(
        render_role_prompt_template("qa", &PromptCaps::default())
            .expect("rendered qa template")
            .text
            .contains("You are a QA engineer")
    );
    assert!(render_role_prompt_template("unknown", &PromptCaps::default()).is_none());
}

#[test]
fn reviewer_and_qa_prompts_and_permissions_remain_distinct() {
    let reviewer = role_definition("reviewer").expect("reviewer");
    let qa = role_definition("qa").expect("qa");
    let reviewer_prompt = reviewer.prompt_template.to_lowercase();
    let qa_prompt = qa.prompt_template.to_lowercase();
    assert!(reviewer_prompt.contains("read-only reviewer"));
    assert!(reviewer_prompt.contains("diff"));
    assert!(reviewer_prompt.contains("without editing files"));
    assert!(qa_prompt.contains("independent"));
    assert!(qa_prompt.contains("reproducible"));
    assert_ne!(reviewer.prompt_template, qa.prompt_template);
    assert_ne!(reviewer.description, qa.description);

    let reviewer_permissions: std::collections::BTreeMap<_, _> =
        reviewer.permissions.iter().copied().collect();
    let qa_permissions: std::collections::BTreeMap<_, _> = qa.permissions.iter().copied().collect();
    assert_eq!(reviewer_permissions.get("edit"), Some(&"deny"));
    assert_eq!(qa_permissions.get("edit"), Some(&"allow"));
    assert_eq!(qa_permissions.get("shell"), Some(&"allow"));
    assert_ne!(reviewer.permissions, qa.permissions);
}

#[test]
fn default_roster_is_aria_milo_nova_designer_vera_quinn() {
    let roster: Vec<(&str, &str, i32)> = DEFAULT_ROSTER
        .iter()
        .map(|agent| (agent.name, agent.role_key, agent.desk_index))
        .collect();
    assert_eq!(
        roster,
        vec![
            ("Aria", "orchestrator", 0),
            ("Milo", "programmer", 1),
            ("Nova", "designer", 2),
            ("Vera", "reviewer", 3),
            ("Quinn", "qa", 4),
        ]
    );
    assert_eq!(default_roster_for_role("designer").count(), 1);
    assert_eq!(
        default_roster_for_role("orchestrator")
            .next()
            .map(|agent| agent.name),
        Some("Aria")
    );
    assert_eq!(default_roster_for_role("programmer").count(), 1);
    assert_eq!(default_roster_for_role("reviewer").count(), 1);
    assert_eq!(default_roster_for_role("qa").count(), 1);
}

#[test]
fn visual_ui_ux_and_design_study_tasks_route_to_designer_without_study() {
    assert!(task_routes_to_designer(
        TaskKind::Implementation,
        "Polish the checkout UI",
        None,
        None
    ));
    assert!(task_routes_to_designer(
        TaskKind::Implementation,
        "Fix backend parsing",
        Some("Improve the checkout UX flow"),
        None
    ));
    assert!(task_routes_to_designer(
        TaskKind::Implementation,
        "Add visual regression test",
        None,
        Some("Match the updated design")
    ));
    assert!(has_visual_ui_ux_keywords("Update front-end layout"));
    assert!(
        has_visual_ui_ux_keywords("Refactor front-end components"),
        "hyphenated front-end must route as frontend without relying on another visual keyword"
    );
    assert!(task_routes_to_designer(
        TaskKind::Implementation,
        "Refactor front-end components",
        None,
        None
    ));
    assert!(task_routes_to_designer(
        TaskKind::Implementation,
        "Improve onboarding",
        Some("Rework the front-end interactions"),
        None
    ));
    assert!(!has_visual_ui_ux_keywords(
        "Build a guide for quick parsing"
    ));

    assert!(task_routes_to_designer(
        TaskKind::VisualTask,
        "Fix checkout overlap",
        None,
        None
    ));
    assert!(task_routes_to_designer(
        TaskKind::DesignStudy,
        "Checkout concepts",
        None,
        None
    ));
    assert!(!task_routes_to_designer(
        TaskKind::Implementation,
        "Fix database pooling",
        Some("Implement retry backoff"),
        Some("cargo test passes")
    ));

    assert_eq!(
        default_role_for_task(TaskKind::Implementation, "Fix checkout UI", None, None),
        "designer"
    );
    assert_eq!(
        default_role_for_task(TaskKind::Implementation, "Fix database pooling", None, None),
        "programmer"
    );
    assert_eq!(
        resolve_task_role_key(None, TaskKind::VisualTask, "Anything", None, None),
        "designer"
    );
    assert_eq!(
        resolve_task_role_key(
            Some("custom_role"),
            TaskKind::VisualTask,
            "Anything",
            None,
            None
        ),
        "custom_role"
    );
    // Design Studio gates remain human-only/no-automerge in core role rules.
    assert!(!TaskKind::DesignStudy.automerge_permitted());
    assert!(!atrium_core::TaskStateMachine::automerge_allowed(
        TaskKind::DesignStudy,
        atrium_core::MergePolicy::FullAutonomy,
        true,
        true,
    ));
    assert!(TaskKind::VisualTask.automerge_permitted());
}

#[test]
fn space_separated_visual_ui_ux_phrases_route_to_designer() {
    for phrase in [
        "Refactor front end components",
        "Modernize the user interface",
        "Rework the user experience for checkout",
        "Update the landing page hero",
        "Polish the dark mode toggle",
    ] {
        assert!(
            has_visual_ui_ux_keywords(phrase),
            "phrase should route to designer: {phrase}"
        );
        assert!(
            task_routes_to_designer(TaskKind::Implementation, phrase, None, None),
            "task title should route to designer: {phrase}"
        );
    }
    assert!(!has_visual_ui_ux_keywords(
        "Write front. End backend retry job"
    ));
}

#[test]
fn designer_role_scoped_knowledge_and_prompt_template_are_accepted() {
    let draft = KnowledgeDocumentDraft {
        stable_key: None,
        scope: KnowledgeScope::Role,
        role_key: Some("designer".to_owned()),
        title: "Designer visual checks".to_owned(),
        summary: Some("UI guidance".to_owned()),
        body: "Use packages/tokens semantic variables and add UI tests.".to_owned(),
        citations: Vec::<KnowledgeCitation>::new(),
    };
    validate_document_fields(&draft, &KnowledgeCaps::default()).expect("designer accepted");

    let invalid = KnowledgeDocumentDraft {
        role_key: Some("tester".to_owned()),
        ..draft.clone()
    };
    let errors = validate_document_fields(&invalid, &KnowledgeCaps::default())
        .expect_err("invalid role rejected");
    assert!(errors.contains(&atrium_core::knowledge::KnowledgeError::UnknownRoleKey));

    let input = AgentPromptInput {
        project_name: "Atrium".to_owned(),
        role_key: Some("designer".to_owned()),
        role_instructions: None,
        agent_instructions: None,
        default_branch: "dev".to_owned(),
        verify_command: Some("cargo test".to_owned()),
        task_title: "Polish checkout UI".to_owned(),
        task_description: "Improve layout and accessibility.".to_owned(),
        acceptance_criteria: "UI tests pass.".to_owned(),
        task_kind: TaskKind::Implementation,
        priority: Some(2),
        attempt: 1,
        retry_guidance: None,
        previous_feedback: None,
        failure_reason: None,
        knowledge: vec![
            KnowledgeEntry {
                document_id: "role-designer".to_owned(),
                scope: PromptKnowledgeScope::Role,
                role_key: Some("designer".to_owned()),
                title: "Designer guidelines".to_owned(),
                body: "Use semantic tokens.".to_owned(),
            },
            KnowledgeEntry {
                document_id: "role-programmer".to_owned(),
                scope: PromptKnowledgeScope::Role,
                role_key: Some("programmer".to_owned()),
                title: "Programmer guidelines".to_owned(),
                body: "Not for designer.".to_owned(),
            },
        ],
        evidence: Vec::new(),
        visual_context: Vec::new(),
        output_language: None,
    };
    let rendered = render_agent_prompt(&input, &PromptCaps::default());
    assert!(rendered.text.contains(SECTION_ROLE_TEMPLATE));
    assert!(rendered.text.contains("role: designer"));
    assert!(rendered.text.contains("You are the designer."));
    assert!(rendered.text.contains("role-designer"));
    assert!(!rendered.text.contains("role-programmer"));
}
