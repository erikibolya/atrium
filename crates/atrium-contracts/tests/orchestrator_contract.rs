//! Orchestrator plan contract defaults for resilient task attempt budgets.

use atrium_contracts::orchestrator::{ORCHESTRATOR_PLAN_PROMPT_CONTRACT, OrchestratorTaskDraft};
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
