//! P3-09 update job real-Postgres tests: idempotent scheduling, one-active-per-worker
//! concurrency, signed dispatch re-delivery, typed state machine events/audit/idempotent replay,
//! desired-state/drain deadline decisions with explicit clock.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::assert_is_empty
)]

mod p3_09_support;
mod support;

use atrium_contracts::updates::{ScheduleUpdateRequest, UpdateJobStatus, WorkerUpdateStateReport};
use atrium_contracts::worker::WorkerDesiredState;
use atrium_server::queue::QueueActor;
use atrium_server::updates::{
    EVENT_UPDATE_DRAINING, EVENT_UPDATE_INSTALLED, EVENT_UPDATE_REQUESTED, EVENT_UPDATE_RESTARTED,
    EVENT_UPDATE_VERIFIED, UpdateError, UpdateJobService,
};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use p3_09_support::{
    EXPECTED_COMMIT, TARGET_VERSION, fixture_signed_update, seed_account, seed_project,
    seed_worker, wire_now, worker_id,
};
use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("timestamp")
}

async fn event_count(pool: &PgPool, event_type: &str, worker_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM events WHERE type = $1 AND worker_id = $2")
        .bind(event_type)
        .bind(worker_id)
        .fetch_one(pool)
        .await
        .expect("event count")
}

async fn audit_count(pool: &PgPool, action: &str, target_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE action = $1 AND target_id = $2")
        .bind(action)
        .bind(target_id)
        .fetch_one(pool)
        .await
        .expect("audit count")
}

#[tokio::test]
async fn update_schedule_idempotency_and_single_active_job_concurrency() {
    let Some(db) = migrated_test_db_or_skip("p309_update_schedule_idempotency").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "p309-update-owner@example.test", "owner").await;
    let worker = seed_worker(pool, "p309-update-worker").await;
    let service = UpdateJobService::new(pool.clone());
    let signed = fixture_signed_update("upd-schedule-1");
    let request = ScheduleUpdateRequest {
        worker_ids: vec![worker_id(worker)],
        signed_manifest: signed.clone(),
    };

    // Schedule with Idempotency-Key replay.
    let first = service
        .schedule_with_idempotency(
            &request,
            QueueActor::User(owner),
            owner,
            Some("idem-update-1"),
            at(0),
        )
        .await
        .expect("schedule");
    assert!(!first.replayed);
    assert_eq!(first.response.jobs.len(), 1);
    let job = &first.response.jobs[0];
    assert_eq!(job.status, UpdateJobStatus::Requested);
    assert_eq!(job.worker_id.as_uuid(), worker);
    assert_eq!(job.target_version, TARGET_VERSION);
    assert_eq!(job.expected_commit, EXPECTED_COMMIT);
    assert_eq!(job.manifest.update_id, "upd-schedule-1");
    let job_uuid = Uuid::parse_str(&job.job_id).expect("uuid");

    let replay = service
        .schedule_with_idempotency(
            &request,
            QueueActor::User(owner),
            owner,
            Some("idem-update-1"),
            at(1),
        )
        .await
        .expect("replay");
    assert!(replay.replayed);
    assert_eq!(replay.response.jobs.len(), 1);
    assert_eq!(replay.response.jobs[0].job_id, job.job_id);
    assert_eq!(event_count(pool, EVENT_UPDATE_REQUESTED, worker).await, 1);
    assert_eq!(audit_count(pool, EVENT_UPDATE_REQUESTED, job_uuid).await, 1);

    // Same idempotency key with different body conflicts.
    let mut different = request.clone();
    different.signed_manifest = fixture_signed_update("upd-schedule-different");
    let error = service
        .schedule_with_idempotency(
            &different,
            QueueActor::User(owner),
            owner,
            Some("idem-update-1"),
            at(2),
        )
        .await
        .expect_err("idempotency conflict");
    assert!(matches!(error, UpdateError::IdempotencyConflict));

    // Same manifest scheduled again (even without header) replays active job idempotently.
    let scheduled = service
        .schedule(
            &[worker],
            &signed,
            QueueActor::User(owner),
            Some(owner),
            at(3),
        )
        .await
        .expect("duplicate manifest");
    assert_eq!(scheduled.len(), 1);
    assert!(scheduled[0].1);
    assert_eq!(scheduled[0].0.job_id, job.job_id);

    // Different manifest while one is active conflicts (one active job per worker).
    let other_signed = fixture_signed_update("upd-schedule-2");
    let error = service
        .schedule(
            &[worker],
            &other_signed,
            QueueActor::User(owner),
            Some(owner),
            at(4),
        )
        .await
        .expect_err("active conflict");
    assert!(matches!(error, UpdateError::Conflict(_)));
    let active_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_update_jobs WHERE worker_id = $1 \
         AND status IN ('requested','verified','draining','installed')",
    )
    .bind(worker)
    .fetch_one(pool)
    .await
    .expect("active count");
    assert_eq!(active_count, 1);

    // Concurrent schedule on a second worker with different manifests: exactly one succeeds.
    let worker2 = seed_worker(pool, "p309-update-worker-2").await;
    let service_a = service.clone();
    let service_b = service.clone();
    let manifest_a = fixture_signed_update("upd-concurrent-a");
    let manifest_b = fixture_signed_update("upd-concurrent-b");
    let task_a = tokio::spawn(async move {
        service_a
            .schedule(
                &[worker2],
                &manifest_a,
                QueueActor::User(owner),
                Some(owner),
                at(10),
            )
            .await
    });
    let task_b = tokio::spawn(async move {
        service_b
            .schedule(
                &[worker2],
                &manifest_b,
                QueueActor::User(owner),
                Some(owner),
                at(10),
            )
            .await
    });
    let result_a = task_a.await.expect("join a");
    let result_b = task_b.await.expect("join b");
    let successes = usize::from(result_a.is_ok()) + usize::from(result_b.is_ok());
    let conflicts = usize::from(matches!(result_a, Err(UpdateError::Conflict(_))))
        + usize::from(matches!(result_b, Err(UpdateError::Conflict(_))));
    assert_eq!(successes, 1, "exactly one concurrent schedule must win");
    assert_eq!(conflicts, 1, "the other must conflict");
}

#[tokio::test]
async fn update_state_machine_events_audit_replay_and_desired_state() {
    let Some(db) = migrated_test_db_or_skip("p309_update_state_machine").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "p309-state-owner@example.test", "owner").await;
    let worker = seed_worker(pool, "p309-state-worker").await;
    let project = seed_project(
        pool,
        "p309-state-project",
        owner,
        Some("https://git.example.invalid/org/repo.git"),
        "dev",
    )
    .await;
    let service = UpdateJobService::new(pool.clone());
    let signed = fixture_signed_update("upd-state-1");
    let scheduled = service
        .schedule(
            &[worker],
            &signed,
            QueueActor::User(owner),
            Some(owner),
            at(0),
        )
        .await
        .expect("schedule");
    let job_id = Uuid::parse_str(&scheduled[0].0.job_id).expect("uuid");
    let dispatch = service
        .claim_for_worker(worker, at(1))
        .await
        .expect("claim")
        .expect("active job");
    assert_eq!(dispatch.job_id, job_id.to_string());
    assert_eq!(dispatch.attempt, 1);
    assert_eq!(dispatch.signed_manifest.signature, signed.signature);
    assert_eq!(dispatch.payload.expected_commit, EXPECTED_COMMIT);
    // Re-claim re-delivers the same active job (at-least-once delivery).
    let redelivered = service
        .claim_for_worker(worker, at(2))
        .await
        .expect("reclaim")
        .expect("job");
    assert_eq!(redelivered.job_id, dispatch.job_id);
    assert_eq!(redelivered.attempt, 2);

    // Requested job -> desired_state Update even under external pause; not drained yet.
    let requested_state = service
        .heartbeat_state(worker, Some(WorkerDesiredState::Pause), at(3))
        .await
        .expect("heartbeat");
    assert_eq!(requested_state.desired_state, WorkerDesiredState::Update);
    assert!(requested_state.cancel_requested.is_empty());

    let report = |status: UpdateJobStatus| WorkerUpdateStateReport {
        worker_id: worker_id(worker),
        attempt: redelivered.attempt,
        status,
        installed_version: None,
        drained: None,
        restart_scheduled: None,
        error_code: None,
        error_message: None,
    };
    let (view, replayed) = service
        .report_state(job_id, worker, &report(UpdateJobStatus::Verified), at(4))
        .await
        .expect("verified");
    assert!(!replayed);
    assert_eq!(view.status, UpdateJobStatus::Verified);

    // Invalid transition verified -> installed is rejected.
    let error = service
        .report_state(job_id, worker, &report(UpdateJobStatus::Installed), at(5))
        .await
        .expect_err("invalid transition");
    assert!(matches!(error, UpdateError::Conflict(_)));

    let (draining, _) = service
        .report_state(job_id, worker, &report(UpdateJobStatus::Draining), at(6))
        .await
        .expect("draining");
    assert_eq!(draining.status, UpdateJobStatus::Draining);
    assert!(draining.drain_deadline_at.is_some());
    let deadline_ms = draining.drain_deadline_at.expect("deadline").unix_millis();
    let deadline = OffsetDateTime::from_unix_timestamp_nanos(i128::from(deadline_ms) * 1_000_000)
        .expect("deadline odt");

    // Create an active worker command to verify cancellation list after drain deadline.
    let task_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, 'x', 'running')",
    )
    .bind(task_id)
    .bind(project)
    .execute(pool)
    .await
    .expect("task");
    let command_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, kind, status, idempotency_key, \
         payload, worker_id, lease_id, lease_token_hash, lease_expires_at, attempt, claimed_at, \
         created_at, updated_at) \
         VALUES ($1, $2, $3, 'run_task', 'running', $4, '{}'::jsonb, $5, $6, $7, $8, 1, $9, $9, $9)",
    )
    .bind(command_id)
    .bind(project)
    .bind(task_id)
    .bind(format!("cmd:{command_id}:attempt:1"))
    .bind(worker)
    .bind(Uuid::now_v7())
    .bind("a".repeat(64))
    .bind(deadline + time::Duration::seconds(30))
    .bind(at(6))
    .execute(pool)
    .await
    .expect("active worker command");

    let before_deadline = service
        .heartbeat_state(worker, None, deadline - time::Duration::seconds(1))
        .await
        .expect("before deadline");
    assert_eq!(before_deadline.desired_state, WorkerDesiredState::Update);
    assert!(before_deadline.cancel_requested.is_empty());
    let after_deadline = service
        .heartbeat_state(worker, None, deadline + time::Duration::seconds(1))
        .await
        .expect("after deadline");
    assert_eq!(after_deadline.desired_state, WorkerDesiredState::Update);
    assert_eq!(after_deadline.cancel_requested, vec![command_id]);

    // Install and restart; duplicate reports are idempotent no-ops.
    let mut installed_report = report(UpdateJobStatus::Installed);
    installed_report.installed_version = Some(TARGET_VERSION.to_owned());
    installed_report.drained = Some(true);
    installed_report.restart_scheduled = Some(false);
    assert!(
        matches!(
            service
                .report_state(job_id, worker, &installed_report, at(7))
                .await,
            Err(UpdateError::Conflict(_))
        ),
        "a live command still prevents the swap"
    );
    assert_eq!(audit_count(pool, EVENT_UPDATE_INSTALLED, job_id).await, 0);
    sqlx::query(
        "UPDATE worker_commands SET status='cancelled',finished_at=$2,updated_at=$2 WHERE id=$1",
    )
    .bind(command_id)
    .bind(at(7))
    .execute(pool)
    .await
    .unwrap();
    let mut unconfirmed = installed_report.clone();
    unconfirmed.drained = Some(false);
    assert!(matches!(
        service
            .report_state(job_id, worker, &unconfirmed, at(7))
            .await,
        Err(UpdateError::Conflict(_))
    ));
    let (installed, replayed) = service
        .report_state(job_id, worker, &installed_report, at(8))
        .await
        .expect("installed");
    assert!(!replayed);
    assert_eq!(installed.status, UpdateJobStatus::Installed);
    assert_eq!(installed.installed_version.as_deref(), Some(TARGET_VERSION));
    let (installed_replay, replayed) = service
        .report_state(job_id, worker, &installed_report, at(9))
        .await
        .expect("installed replay");
    assert!(replayed);
    assert_eq!(installed_replay.status, UpdateJobStatus::Installed);

    // Installed version mismatch is rejected (no fake installed version).
    let mut restart_report = report(UpdateJobStatus::Restarted);
    restart_report.installed_version = Some("9.9.9".to_owned());
    restart_report.drained = Some(true);
    restart_report.restart_scheduled = Some(true);
    let error = service
        .report_state(job_id, worker, &restart_report, at(10))
        .await
        .expect_err("bad version");
    assert!(matches!(error, UpdateError::Validation(_)));
    restart_report.installed_version = Some(TARGET_VERSION.to_owned());
    let (restarted, replayed) = service
        .report_state(job_id, worker, &restart_report, at(11))
        .await
        .expect("restarted");
    assert!(!replayed);
    assert_eq!(restarted.status, UpdateJobStatus::Restarted);
    assert!(restarted.finished_at.is_some());
    assert_eq!(restarted.restart_scheduled, Some(true));

    // After restart a new job may be scheduled for the same worker (previous terminal).
    let next_signed = fixture_signed_update("upd-state-2");
    let next = service
        .schedule(
            &[worker],
            &next_signed,
            QueueActor::User(owner),
            Some(owner),
            at(12),
        )
        .await
        .expect("next schedule");
    assert!(!next[0].1);
    assert_ne!(next[0].0.job_id, job_id.to_string());

    // The restarted job's desired state no longer forces update (external pause wins).
    let next_id = Uuid::parse_str(&next[0].0.job_id).expect("uuid");
    assert_eq!(
        service
            .claim_for_worker(worker, at(12))
            .await
            .unwrap()
            .unwrap()
            .job_id,
        next[0].0.job_id
    );
    let mut next_report = report(UpdateJobStatus::Verified);
    next_report.attempt = 1;
    let (_, _) = service
        .report_state(next_id, worker, &next_report, at(13))
        .await
        .expect("verify next");
    let mut failed_report = WorkerUpdateStateReport {
        status: UpdateJobStatus::Failed,
        ..next_report
    };
    failed_report.error_code = Some("drain_timeout".to_owned());
    failed_report.error_message = Some("Drain timed out; old build remains active.".to_owned());
    let (failed, _) = service
        .report_state(next_id, worker, &failed_report, at(14))
        .await
        .expect("failed");
    assert_eq!(failed.status, UpdateJobStatus::Failed);
    assert_eq!(failed.last_error_code.as_deref(), Some("drain_timeout"));
    let after_failed = service
        .heartbeat_state(worker, Some(WorkerDesiredState::Pause), at(15))
        .await
        .expect("after failed");
    assert_eq!(after_failed.desired_state, WorkerDesiredState::Pause);

    // Event/audit rows persisted for each transition and not duplicated by replays.
    assert_eq!(event_count(pool, EVENT_UPDATE_REQUESTED, worker).await, 2);
    assert_eq!(event_count(pool, EVENT_UPDATE_VERIFIED, worker).await, 2);
    assert_eq!(event_count(pool, EVENT_UPDATE_DRAINING, worker).await, 1);
    assert_eq!(event_count(pool, EVENT_UPDATE_INSTALLED, worker).await, 1);
    assert_eq!(event_count(pool, EVENT_UPDATE_RESTARTED, worker).await, 1);
    assert_eq!(audit_count(pool, EVENT_UPDATE_INSTALLED, job_id).await, 1);
    assert_eq!(audit_count(pool, EVENT_UPDATE_RESTARTED, job_id).await, 1);
    let list = service.list_jobs(50).await.expect("list");
    assert_eq!(list.len(), 2);
    let _ = wire_now();
}
