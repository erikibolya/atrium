//! AT-S04 pure Ready-wait classification tests (threshold, all six causes, suppression, ordering).

use atrium_core::ready_wait::{
    ReadyWaitCause, ReadyWaitInput, ReadyWaitProjectState, ReadyWaitState, ReadyWaitTask,
    evaluate_ready_wait,
};
use uuid::Uuid;

const NOW: i64 = 1_800_000_000_000;
const THRESHOLD: i64 = 60_000;

fn task(id: u128, waited_ms: i64) -> ReadyWaitTask {
    ReadyWaitTask {
        task_id: Uuid::from_u128(id),
        ready_since_ms: NOW - waited_ms,
        has_open_dependency: false,
        has_open_budget_wait: false,
    }
}

fn base_input(tasks: Vec<ReadyWaitTask>) -> ReadyWaitInput {
    ReadyWaitInput {
        now_unix_millis: NOW,
        threshold_ms: THRESHOLD,
        project_state: ReadyWaitProjectState::Active,
        paused_by_schedule: false,
        schedule_open: true,
        deploy_draining: false,
        workers_active: 1,
        capacity_slots: 2,
        free_slots: 1,
        in_flight: 1,
        project_in_flight: 0,
        project_cap: 2,
        review_pending: 0,
        review_occupied_lanes: 0,
        tasks,
    }
}

#[test]
fn below_threshold_is_healthy_and_no_alert() {
    let evaluation = evaluate_ready_wait(&base_input(vec![task(1, THRESHOLD - 1)]));
    assert_eq!(evaluation.state, ReadyWaitState::Healthy);
    assert_eq!(evaluation.cause, None);
    assert_eq!(evaluation.total_ready_count, 1);
    assert_eq!(evaluation.long_waiting_count, 0);
    assert_eq!(evaluation.primary_task_count, 0);
    assert_eq!(evaluation.primary_oldest_ready_at_ms, None);
    assert_eq!(evaluation.primary_oldest_wait_ms, None);
    assert!(!evaluation.state.is_alert());
    assert!(evaluation.explanation.contains("threshold"));
}

#[test]
fn classifies_worker_unavailable_and_capacity_as_actionable_alerts() {
    let mut no_workers = base_input(vec![task(1, THRESHOLD)]);
    no_workers.workers_active = 0;
    no_workers.capacity_slots = 0;
    no_workers.free_slots = 0;
    no_workers.in_flight = 0;
    let evaluation = evaluate_ready_wait(&no_workers);
    assert_eq!(evaluation.state, ReadyWaitState::Alert);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::WorkerUnavailable));
    assert!(evaluation.state.is_alert());
    assert!(evaluation.recommendation.contains("worker"));

    let mut saturated = base_input(vec![task(2, THRESHOLD + 5)]);
    saturated.free_slots = 0;
    saturated.in_flight = saturated.capacity_slots;
    let evaluation = evaluate_ready_wait(&saturated);
    assert_eq!(evaluation.state, ReadyWaitState::Alert);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::Capacity));
    assert!(evaluation.state.is_alert());
    assert!(evaluation.explanation.contains("capacity"));
}

#[test]
fn classifies_legitimate_waits_without_alert() {
    let mut working_hours = base_input(vec![task(1, THRESHOLD + 1)]);
    working_hours.schedule_open = false;
    let evaluation = evaluate_ready_wait(&working_hours);
    assert_eq!(evaluation.state, ReadyWaitState::Waiting);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::WorkingHours));
    assert!(!evaluation.state.is_alert());

    let mut budget = base_input(vec![ReadyWaitTask {
        has_open_budget_wait: true,
        ..task(2, THRESHOLD + 1)
    }]);
    budget.workers_active = 0;
    let evaluation = evaluate_ready_wait(&budget);
    assert_eq!(evaluation.state, ReadyWaitState::Waiting);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::Budget));
    assert!(!evaluation.state.is_alert());

    let mut dependencies = base_input(vec![ReadyWaitTask {
        has_open_dependency: true,
        ..task(3, THRESHOLD + 1)
    }]);
    dependencies.workers_active = 0;
    let evaluation = evaluate_ready_wait(&dependencies);
    assert_eq!(evaluation.state, ReadyWaitState::Waiting);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::Dependencies));
    assert!(!evaluation.state.is_alert());

    let mut review = base_input(vec![task(4, THRESHOLD + 1)]);
    review.review_pending = 1;
    review.review_occupied_lanes = 1;
    review.free_slots = 0;
    review.in_flight = review.capacity_slots;
    review.project_in_flight = review.project_cap;
    let evaluation = evaluate_ready_wait(&review);
    assert_eq!(evaluation.state, ReadyWaitState::Waiting);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::Review));
    assert!(!evaluation.state.is_alert());
}

#[test]
fn paused_and_draining_projects_are_suppressed_without_alert() {
    let mut paused = base_input(vec![task(1, THRESHOLD + 1)]);
    paused.project_state = ReadyWaitProjectState::Paused;
    let evaluation = evaluate_ready_wait(&paused);
    assert_eq!(evaluation.state, ReadyWaitState::Suppressed);
    assert_eq!(evaluation.cause, None);
    assert!(!evaluation.state.is_alert());

    let mut draining = base_input(vec![task(2, THRESHOLD + 1)]);
    draining.project_state = ReadyWaitProjectState::Draining;
    let evaluation = evaluate_ready_wait(&draining);
    assert_eq!(evaluation.state, ReadyWaitState::Suppressed);
    assert!(!evaluation.state.is_alert());

    let mut deploy_drain = base_input(vec![task(3, THRESHOLD + 1)]);
    deploy_drain.deploy_draining = true;
    deploy_drain.workers_active = 0;
    let evaluation = evaluate_ready_wait(&deploy_drain);
    assert_eq!(evaluation.state, ReadyWaitState::Suppressed);
    assert_eq!(evaluation.cause, None);
    assert!(!evaluation.state.is_alert());
}

#[test]
fn schedule_pause_is_working_hours_even_when_project_loop_is_paused() {
    let mut input = base_input(vec![task(1, THRESHOLD + 1)]);
    input.project_state = ReadyWaitProjectState::Paused;
    input.paused_by_schedule = true;
    input.schedule_open = false;
    let evaluation = evaluate_ready_wait(&input);
    assert_eq!(evaluation.state, ReadyWaitState::Waiting);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::WorkingHours));
    assert!(!evaluation.state.is_alert());
}

#[test]
fn actionable_cause_wins_over_legitimate_wait_in_the_same_project() {
    let mut input = base_input(vec![
        ReadyWaitTask {
            has_open_budget_wait: true,
            ..task(1, THRESHOLD + 20)
        },
        task(2, THRESHOLD + 10),
    ]);
    input.workers_active = 0;
    input.capacity_slots = 0;
    input.free_slots = 0;
    let evaluation = evaluate_ready_wait(&input);
    assert_eq!(evaluation.state, ReadyWaitState::Alert);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::WorkerUnavailable));
    assert_eq!(evaluation.long_waiting_count, 2);
    assert_eq!(evaluation.task_ids, vec![Uuid::from_u128(2)]);
    assert_eq!(evaluation.pickup_task_ids, vec![Uuid::from_u128(2)]);
    // Incident-scoped metrics cover only the actionable task; the older legitimate budget wait
    // must not inflate the incident's count or oldest-wait duration.
    assert_eq!(evaluation.primary_task_count, 1);
    assert_eq!(
        evaluation.primary_oldest_ready_at_ms,
        Some(NOW - (THRESHOLD + 10))
    );
    assert_eq!(
        evaluation.primary_oldest_wait_ms,
        Some(u64::try_from(THRESHOLD + 10).expect("positive wait"))
    );
    assert_eq!(
        evaluation.oldest_wait_ms,
        Some(u64::try_from(THRESHOLD + 20).expect("positive wait"))
    );
    assert_eq!(
        evaluation
            .cause_counts
            .get(&ReadyWaitCause::Budget)
            .copied(),
        Some(1)
    );
}

#[test]
fn bounded_presentation_task_ids_keep_complete_pickup_attribution() {
    let mut tasks: Vec<ReadyWaitTask> = (1_u128..=55)
        .map(|id| task(id, THRESHOLD + i64::try_from(id).expect("small id")))
        .collect();
    // Put the task that would sort last outside the bounded presentation list.
    tasks.sort_by_key(|task| task.task_id);
    let mut input = base_input(tasks);
    input.workers_active = 0;
    input.capacity_slots = 0;
    input.free_slots = 0;
    let evaluation = evaluate_ready_wait(&input);
    assert_eq!(evaluation.state, ReadyWaitState::Alert);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::WorkerUnavailable));
    assert_eq!(evaluation.primary_task_count, 55);
    assert_eq!(evaluation.task_ids.len(), 50);
    assert_eq!(evaluation.pickup_task_ids.len(), 55);
    let expected: Vec<Uuid> = (1_u128..=55).map(Uuid::from_u128).collect();
    assert_eq!(evaluation.pickup_task_ids, expected);
    assert!(
        evaluation
            .task_ids
            .iter()
            .all(|id| evaluation.pickup_task_ids.contains(id))
    );
    assert_eq!(
        &evaluation.task_ids[..],
        &evaluation.pickup_task_ids[..50],
        "presentation ids stay the bounded prefix of the complete sorted attribution set"
    );
    assert!(
        evaluation.pickup_task_ids.contains(&Uuid::from_u128(55)),
        "the 55th task must remain attributable even though presentation truncates to 50"
    );
}

#[test]
fn free_capacity_is_not_misclassified_as_capacity_saturation() {
    // Active worker with a free global slot and no review work: nothing actionable explains the
    // wait, so no capacity alert may be raised.
    let evaluation = evaluate_ready_wait(&base_input(vec![task(1, THRESHOLD + 1)]));
    assert_eq!(evaluation.state, ReadyWaitState::Waiting);
    assert_eq!(evaluation.cause, None);
    assert!(!evaluation.state.is_alert());
    assert!(evaluation.explanation.contains("capacity saturation"));
    assert_eq!(evaluation.task_ids, vec![Uuid::from_u128(1)]);

    // Review pending without saturated capacity is not a legitimate review gate either.
    let mut review_with_free_capacity = base_input(vec![task(2, THRESHOLD + 1)]);
    review_with_free_capacity.review_pending = 1;
    review_with_free_capacity.review_occupied_lanes = 1;
    review_with_free_capacity.free_slots = 1;
    review_with_free_capacity.project_in_flight = 0;
    review_with_free_capacity.project_cap = 2;
    let evaluation = evaluate_ready_wait(&review_with_free_capacity);
    assert_eq!(evaluation.state, ReadyWaitState::Waiting);
    assert_eq!(evaluation.cause, None);
    assert!(!evaluation.state.is_alert());
    assert!(
        !evaluation
            .cause_counts
            .contains_key(&ReadyWaitCause::Review)
    );
}

#[test]
fn review_only_explains_saturated_capacity_and_never_masks_worker_outage() {
    // Project capacity saturated while the global pool still has a free slot.
    let mut project_saturated = base_input(vec![task(1, THRESHOLD + 1)]);
    project_saturated.capacity_slots = 4;
    project_saturated.in_flight = 1;
    project_saturated.free_slots = 3;
    project_saturated.project_in_flight = 2;
    project_saturated.project_cap = 2;
    let evaluation = evaluate_ready_wait(&project_saturated);
    assert_eq!(evaluation.state, ReadyWaitState::Alert);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::Capacity));

    // Review occupies saturated capacity → explained legitimate wait.
    let mut review_saturated = project_saturated.clone();
    review_saturated.review_pending = 1;
    review_saturated.review_occupied_lanes = 1;
    let evaluation = evaluate_ready_wait(&review_saturated);
    assert_eq!(evaluation.state, ReadyWaitState::Waiting);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::Review));
    assert!(!evaluation.state.is_alert());

    // Pending review that occupies no project lane must not mask capacity saturation.
    let mut review_not_occupying = project_saturated.clone();
    review_not_occupying.review_pending = 1;
    review_not_occupying.review_occupied_lanes = 0;
    let evaluation = evaluate_ready_wait(&review_not_occupying);
    assert_eq!(evaluation.state, ReadyWaitState::Alert);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::Capacity));
    assert!(evaluation.state.is_alert());

    // Global worker saturation while this project is below its cap is capacity, not review,
    // even when review work occupies a project lane.
    let mut global_saturated_with_review = base_input(vec![task(5, THRESHOLD + 1)]);
    global_saturated_with_review.capacity_slots = 2;
    global_saturated_with_review.in_flight = 2;
    global_saturated_with_review.free_slots = 0;
    global_saturated_with_review.project_in_flight = 1;
    global_saturated_with_review.project_cap = 2;
    global_saturated_with_review.review_pending = 1;
    global_saturated_with_review.review_occupied_lanes = 1;
    let evaluation = evaluate_ready_wait(&global_saturated_with_review);
    assert_eq!(evaluation.state, ReadyWaitState::Alert);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::Capacity));
    assert!(evaluation.state.is_alert());

    // Global pool saturated without review pending → capacity alert.
    let mut global_saturated = base_input(vec![task(2, THRESHOLD + 1)]);
    global_saturated.capacity_slots = 2;
    global_saturated.in_flight = 2;
    global_saturated.free_slots = 0;
    global_saturated.project_in_flight = 1;
    global_saturated.project_cap = 2;
    let evaluation = evaluate_ready_wait(&global_saturated);
    assert_eq!(evaluation.state, ReadyWaitState::Alert);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::Capacity));

    // No active worker is always actionable, even when review work is pending.
    let mut outage_with_review = base_input(vec![task(3, THRESHOLD + 1)]);
    outage_with_review.workers_active = 0;
    outage_with_review.capacity_slots = 0;
    outage_with_review.free_slots = 0;
    outage_with_review.in_flight = 0;
    outage_with_review.review_pending = 2;
    outage_with_review.review_occupied_lanes = 1;
    let evaluation = evaluate_ready_wait(&outage_with_review);
    assert_eq!(evaluation.state, ReadyWaitState::Alert);
    assert_eq!(evaluation.cause, Some(ReadyWaitCause::WorkerUnavailable));
    assert!(evaluation.state.is_alert());
}
