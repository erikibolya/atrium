//! Subscription deltas use account snapshots, never token/cost data.
use atrium_core::quota::*;
use uuid::Uuid;

fn sample(n: u128, start: i64, delta: u16) -> Phase {
    let boundary = |at_ms, used_bp| Boundary {
        at_ms,
        status: Status::UnsupportedProvider,
        readings: vec![Reading {
            window: Window::Rolling,
            observed_ms: at_ms,
            reset_ms: Some(10_000_000),
            used_bp,
            step_bp: 100,
        }],
    };
    Phase {
        created_ms: start,
        finished_ms: None,
        project_id: Uuid::nil(),
        task_id: Uuid::from_u128(n),
        run_id: Uuid::from_u128(n),
        role: Role::Review,
        model: Some("openai/gpt".into()),
        pool: Pool::Shared,
        before: Some(boundary(start, 100)),
        after: Some(boundary(start + 100, 100 + delta)),
    }
}
#[test]
fn median_sums_runs_per_task_and_separates_roles_windows_and_pools() {
    let first = sample(1, 100, 200);
    let mut retry = sample(1, 300, 100);
    retry.run_id = Uuid::from_u128(4);
    let mut planner = sample(2, 500, 700);
    planner.role = Role::Orchestration;
    let mut last = sample(3, 700, 400);
    let mut weekly = last.after.as_ref().unwrap().readings[0];
    weekly.window = Window::Weekly;
    last.after.as_mut().unwrap().readings.push(weekly);
    let mut other = sample(5, 100, 300);
    other.pool = Pool::Go;
    for (phase, offset) in [(&mut retry, 200), (&mut planner, 300), (&mut last, 1000)] {
        phase.before.as_mut().unwrap().readings[0].used_bp += offset;
        phase.after.as_mut().unwrap().readings[0].used_bp += offset;
    }
    let rows = summarize(&[first.clone(), first, retry, planner, last, other], 900);
    assert_eq!(rows.len(), 3);
    let summary = rows
        .iter()
        .find(|summary| summary.pool == Pool::Shared && summary.window == Window::Rolling)
        .unwrap();
    assert_eq!(
        (
            summary.samples,
            summary.typical_bp,
            summary.review_bp,
            summary.orchestration_bp
        ),
        (3, Some(400), Some(700), Some(700))
    );
    assert_eq!(summary.used_bp, Some(1500));
    assert_eq!(
        rows.iter()
            .find(|summary| summary.window == Window::Weekly)
            .unwrap()
            .samples,
        0
    );
}
#[test]
fn overlapping_workers_and_incomplete_tasks_never_inflate_estimate() {
    let a = sample(1, 100, 200);
    let mut b = sample(2, 150, 200);
    b.role = Role::Orchestration;
    let mut c = sample(1, 350, 400);
    c.run_id = Uuid::from_u128(3);
    let rows = summarize(&[a, b, c], 500);
    assert_eq!((rows[0].samples, rows[0].review_bp), (0, Some(400)));
    let mut partial = sample(4, 700, 100);
    partial.after = None;
    assert_eq!(summarize(&[partial], 900)[0].review_bp, None);
}
#[test]
fn reset_rounding_delays_and_missing_values_are_unknown() {
    for i in 0..8 {
        let mut p = sample(1, 500_000, 100);
        let end = p.after.as_mut().unwrap();
        let r = &mut end.readings[0];
        match i {
            0 => r.reset_ms = None,
            1 => r.reset_ms = Some(20_000_000),
            2 => r.used_bp = 0,
            3 => r.used_bp = 100,
            4 => r.observed_ms += 301_000,
            5 => r.observed_ms -= 50,
            6 => end.status = Status::Interrupted,
            _ => end.readings.clear(),
        }
        let row = &summarize(&[p], 11_000_000)[0];
        assert_eq!(
            (row.review_bp, row.typical_bp, row.samples),
            (None, None, 0)
        );
    }
}

#[test]
fn stale_account_range_cannot_be_charged_again_after_clock_skew() {
    let a = sample(1, 100, 200);
    let b = sample(2, 500, 200);
    let row = &summarize(&[a, b], 700)[0];
    assert_eq!(row.review_bp, Some(200));
    assert_eq!(row.samples, 1);
}

fn phase(id: u128, start: i64, reset: i64) -> Phase {
    let mut p = sample(id, start, 200);
    for (edge, value) in [(&mut p.before, 1000), (&mut p.after, 1200)] {
        let reading = &mut edge.as_mut().unwrap().readings[0];
        reading.used_bp = value;
        reading.reset_ms = Some(reset);
    }
    p
}

#[test]
fn shifted_reset_does_not_create_an_extra_cycle_until_observed_time_passes_it() {
    let first = phase(1, 1000, 3_600_000);
    let skewed = phase(2, 2000, 3_660_000);
    let next = phase(3, 3_700_000, 7_200_000);
    let rows = summarize(&[skewed, next, first], 3_800_000);
    assert_eq!(
        (rows[0].samples, rows[0].review_bp, rows[0].excluded),
        (2, Some(400), 1)
    );
}

const SIX_PM: i64 = 18 * 3_600_000;
const REVISED: i64 = SIX_PM + 60_000;

fn with_intervening(mut middle: Vec<Phase>) -> Summary {
    middle.push(phase(3, SIX_PM + 10_000, REVISED));
    middle.push(phase(1, SIX_PM - 600_000, SIX_PM));
    summarize(&middle, REVISED + 500).remove(0)
}

#[test]
fn flat_meter_extends_reset_without_charging_the_same_range_twice() {
    let mut flat = phase(2, SIX_PM - 300_000, REVISED);
    flat.before.as_mut().unwrap().readings[0].used_bp = 1200;
    let row = with_intervening(vec![flat]);
    assert_eq!(
        (row.samples, row.review_bp, row.excluded),
        (1, Some(200), 2)
    );
}

#[test]
fn single_and_overlapping_observations_can_extend_the_cycle() {
    let middle = phase(2, SIX_PM - 300_000, REVISED);
    let mut before_only = middle.clone();
    before_only.after = None;
    before_only.finished_ms = Some(SIX_PM - 299_900);
    let mut after_only = middle.clone();
    after_only.before = None;
    let overlap = phase(4, SIX_PM - 300_050, SIX_PM);
    for evidence in [vec![before_only], vec![after_only], vec![middle, overlap]] {
        let row = with_intervening(evidence);
        assert_eq!((row.samples, row.review_bp), (1, Some(200)));
    }
}

#[test]
fn invalid_or_unknown_forecasts_do_not_block_the_next_cycle() {
    for case in 0..5 {
        let mut middle = phase(2, SIX_PM - 300_000, REVISED);
        middle.after = None;
        middle.finished_ms = Some(SIX_PM - 299_900);
        let r = &mut middle.before.as_mut().unwrap().readings[0];
        match case {
            0 => r.used_bp = 10_100,
            1 => r.step_bp = 0,
            2 => r.reset_ms = Some(i64::MAX),
            3 => r.reset_ms = None,
            _ => r.observed_ms = 0,
        }
        let row = with_intervening(vec![middle]);
        assert_eq!((row.samples, row.review_bp), (2, Some(400)), "case {case}");
    }
}

#[test]
fn observation_after_rollover_starts_new_cycle_even_without_a_delta() {
    let mut single = phase(2, SIX_PM + 1_000, REVISED);
    single.before = None;
    let row = with_intervening(vec![single]);
    assert_eq!((row.samples, row.review_bp), (2, Some(400)));
}

#[test]
fn revised_forecast_expires_at_its_exact_boundary() {
    let first = phase(1, SIX_PM - 600_000, SIX_PM);
    let mut revision = phase(2, SIX_PM - 300_000, REVISED);
    revision.before = None;
    let next = phase(3, REVISED, REVISED + 60_000);
    let row = &summarize(&[next, revision, first], REVISED + 500)[0];
    assert_eq!((row.samples, row.review_bp), (2, Some(400)));
}

#[test]
fn future_observation_cannot_expand_overlap_or_replace_snapshot() {
    let mut middle = phase(2, SIX_PM - 300_000, REVISED);
    middle.before = None;
    let reading = &mut middle.after.as_mut().unwrap().readings[0];
    reading.observed_ms = REVISED + 1_000;
    reading.reset_ms = Some(REVISED + 60_000);
    let row = with_intervening(vec![middle]);
    assert_eq!((row.samples, row.review_bp), (2, Some(400)));
    assert_eq!(row.observed_ms, SIX_PM + 10_100);
}
