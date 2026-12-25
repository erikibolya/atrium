//! Orchestrator plan contract defaults for resilient task attempt budgets.

use atrium_contracts::orchestrator::{
    ORCHESTRATOR_PLAN_PROMPT_CONTRACT, OrchestratorDisposition, OrchestratorPlanPayload,
    OrchestratorTaskDraft,
};
use atrium_contracts::validation::Validate;
use serde_json::json;

#[test]
fn planning_requires_an_explicit_decision_on_reusable_rules_and_their_audience() {
    let mut plan = json!({
        "schema_version":2, "disposition":"already_done","summary":"Present","evidence":"export.rs",
        "checks":[{"key":"pdf","source":"PDF","initial":"Saved","expected":"Totals","test":"Read PDF","owners":[]}],
        "rules":[{"source":"U všech dalších exportů ověř i daň.","applies_to":"Invoice exports",
                  "rule":"Check tax totals after reopening the export.","targets":["orchestrator","reviewer"]}]
    });
    let valid = |v| {
        serde_json::from_value::<OrchestratorPlanPayload>(v)
            .is_ok_and(|plan| plan.validate().is_ok())
    };
    assert!(
        valid(plan.clone()),
        "a future rule must survive plan parsing"
    );
    for targets in [
        json!([]),
        json!(["project", "qa"]),
        json!(["reviewer", "reviewer"]),
        json!(["admin"]),
    ] {
        plan["rules"][0]["targets"] = targets;
        assert!(!valid(plan.clone()));
    }
    plan["rules"][0]["targets"] = json!(["project"]);
    assert!(valid(plan.clone()));
    let mut redundant = plan.clone();
    let mut same_rule = plan["rules"][0].clone();
    same_rule["targets"] = json!(["qa"]);
    redundant["rules"].as_array_mut().unwrap().push(same_rule);
    assert!(!valid(redundant), "do not propose the same rule twice");
    plan["rules"][0]["source"] = json!(" ");
    assert!(!valid(plan.clone()));
    plan["rules"] = json!([]);
    assert!(
        valid(plan.clone()),
        "one-off instructions must not become rules"
    );
    plan.as_object_mut().unwrap().remove("rules");
    assert!(!valid(plan), "missing consideration of future rules");
}

#[test]
fn mandatory_checks_need_actual_text_and_an_exact_source() {
    let plan = json!({
        "schema_version":2, "disposition":"already_done","summary":"Present","evidence":"export.rs",
        "checks":[{"key":"pdf","source":"PDF","initial":"Saved","expected":"Totals","test":"Read PDF","owners":[]}],
        "rules":[]
    });
    for field in ["source", "initial", "expected", "test"] {
        for value in [" \t\n", "a\0b"] {
            let mut invalid = plan.clone();
            invalid["checks"][0][field] = json!(value);
            let parsed: OrchestratorPlanPayload = serde_json::from_value(invalid).unwrap();
            assert!(parsed.validate().is_err(), "empty or unusable {field}");
        }
    }
}

#[test]
fn plan_cannot_drop_the_original_acceptance_checks() {
    let plan: OrchestratorPlanPayload = serde_json::from_value(json!({
        "schema_version": 2, "disposition": "work", "summary": "Add a picker", "rules":[],
        "tasks": [{"role":"programmer","title":"Picker","description":"Choose a seeded item.",
                   "acceptance_criteria":"It displays seeded items."}]
    }))
    .unwrap();
    assert!(
        plan.validate().is_err(),
        "a list of subtasks is not a goal test plan"
    );
}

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
        schema_version: 2,
        rules: vec![],
        duplicate_of: None,
        checks: serde_json::from_value(json!([{"key":"result","source":"Do work","initial":"Clean state","expected":"Saved","test":"Reload","owners":[0,1,2]}])).unwrap(),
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
    for owners in [vec![0, 1], vec![0, 1, 2, 2], vec![0, 1, 2, 3], vec![]] {
        let mut invalid = plan.clone();
        invalid.checks[0].owners = owners;
        assert!(invalid.validate().is_err());
    }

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
