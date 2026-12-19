//! Orchestrator plan contract defaults for resilient task attempt budgets.

use atrium_contracts::orchestrator::{
    ORCHESTRATOR_PLAN_PROMPT_CONTRACT, OrchestratorDisposition, OrchestratorPlanPayload,
    OrchestratorTaskDraft,
};
use atrium_contracts::validation::Validate;
use serde_json::json;

#[test]
fn orchestrator_draft_defaults_to_five_attempts_and_prompt_guides_resilient_scoping() {
    let draft: OrchestratorTaskDraft = serde_json::from_value(json!({
        "role": "programmer",
        "title": "Implement the change",
        "description": "Implement the requested change.",
        "acceptance_criteria": "Tests pass."
    }))
    .expect("draft without max_attempts");
    assert_eq!(draft.max_attempts, 5);
    assert!(draft.validate().is_ok());
    assert!(
        ORCHESTRATOR_PLAN_PROMPT_CONTRACT.contains("max_attempts is 1..=10 (default 5)"),
        "prompt contract must document the raised default"
    );
    assert!(
        ORCHESTRATOR_PLAN_PROMPT_CONTRACT
            .contains("set max_attempts 5-6 for substantial implementation tasks"),
        "prompt contract must guide substantial task budgets"
    );
}

#[test]
fn orchestrator_dependencies_default_to_empty_and_validate_order_and_uniqueness() {
    let draft: OrchestratorTaskDraft = serde_json::from_value(json!({
        "role": "programmer",
        "title": "First task",
        "description": "Do the first part.",
        "acceptance_criteria": "Tests pass."
    }))
    .expect("draft without depends_on");
    assert_eq!(draft.depends_on, [] as [usize; 0]);
    assert!(ORCHESTRATOR_PLAN_PROMPT_CONTRACT.contains("\"depends_on\":[]"));
    assert!(ORCHESTRATOR_PLAN_PROMPT_CONTRACT.contains("zero-based indices of earlier tasks"));

    let make_task = |title: &str, depends_on: Vec<usize>| OrchestratorTaskDraft {
        role: "programmer".to_owned(),
        title: title.to_owned(),
        description: "Do work.".to_owned(),
        acceptance_criteria: "Tests pass.".to_owned(),
        priority: 1,
        max_attempts: 5,
        depends_on,
    };
    let plan = OrchestratorPlanPayload {
        schema_version: 1,
        disposition: OrchestratorDisposition::Work,
        summary: "Split work.".to_owned(),
        evidence: String::new(),
        tasks: vec![
            make_task("First", vec![]),
            make_task("Second", vec![0]),
            make_task("Third", vec![0, 1]),
        ],
    };
    assert!(plan.validate().is_ok());

    // Self reference and forward reference are rejected.
    let self_ref = OrchestratorPlanPayload {
        tasks: vec![make_task("First", vec![0])],
        ..plan.clone()
    };
    let issues = self_ref.validate().expect_err("self reference");
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/tasks/0/depends_on/0")
    );

    let forward_ref = OrchestratorPlanPayload {
        tasks: vec![make_task("First", vec![1]), make_task("Second", vec![])],
        ..plan.clone()
    };
    let issues = forward_ref.validate().expect_err("forward reference");
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/tasks/0/depends_on/0")
    );

    // Duplicate dependency indices and out-of-bounds indices are rejected.
    let duplicate = OrchestratorPlanPayload {
        tasks: vec![make_task("First", vec![]), make_task("Second", vec![0, 0])],
        ..plan.clone()
    };
    let issues = duplicate.validate().expect_err("duplicate dependency");
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/tasks/1/depends_on/1" && issue.code == "duplicate")
    );

    let out_of_bounds = OrchestratorPlanPayload {
        tasks: vec![make_task("First", vec![]), make_task("Second", vec![5])],
        ..plan
    };
    let issues = out_of_bounds
        .validate()
        .expect_err("out of bounds dependency");
    assert!(
        issues
            .iter()
            .any(|issue| issue.path == "/tasks/1/depends_on/0")
    );

    let parsed: OrchestratorTaskDraft = serde_json::from_value(json!({
        "role": "programmer",
        "title": "Second",
        "description": "Do work.",
        "acceptance_criteria": "Tests pass.",
        "depends_on": [0]
    }))
    .expect("draft with depends_on");
    assert_eq!(parsed.depends_on, vec![0]);
}
