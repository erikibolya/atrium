//! P3-09 checkout sync real-Postgres tests: durable idempotent jobs, completion hook recording,
//! claim concurrency/allowlists, evidence persistence, typed failures, bounded retry and
//! infrastructure-only failures never consuming task attempts.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal
)]

mod p3_09_support;
mod support;

use atrium_contracts::ids::{ProjectId, RunId};
use atrium_contracts::updates::{
    CheckoutSyncResultStatus, CheckoutSyncStatus, SyncFailureClass, checkout_sync_idempotency_key,
};
use atrium_server::queue::{
    CommandCompletionHook, CommandCompletionStatus, CommandKind, CompletionContext, QueueActor,
};
use atrium_server::updates::UpdatesCompletionHook;
use atrium_server::updates::sync_jobs::{
    CheckoutSyncConfig, CheckoutSyncService, ClaimCheckoutSyncRequest, CompleteCheckoutSyncInput,
    EVENT_SYNC_COMPLETED, EVENT_SYNC_FAILED, EVENT_SYNC_REQUESTED, EVENT_SYNC_RETRY_SCHEDULED,
    EVENT_SYNC_SKIPPED, EnqueueCheckoutSyncRequest, RecordCheckoutSyncInput,
    record_checkout_sync_after_merge_completion, record_checkout_sync_in_tx,
};
use serde_json::json;
use sqlx::{PgPool, Row};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use p3_09_support::{seed_account, seed_project};
use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;
const MERGE_A: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const MERGE_B: &str = "cccccccccccccccccccccccccccccccccccccccc";
const REPO_URL: &str = "https://git.example.invalid/org/repo.git";

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("timestamp")
}

async fn heartbeat(pool: &PgPool, worker: Uuid, now: OffsetDateTime) {
    sqlx::query("UPDATE workers SET last_heartbeat_at=$2 WHERE id=$1")
        .bind(worker)
        .bind(now)
        .execute(pool)
        .await
        .unwrap();
}

async fn seed_worker(pool: &PgPool, key: &str) -> Uuid {
    let worker = p3_09_support::seed_worker(pool, key).await;
    heartbeat(pool, worker, at(0)).await;
    worker
}

async fn seed_task_run(
    pool: &PgPool,
    project_id: Uuid,
    task_title: &str,
    task_status: &str,
    run_status: Option<&str>,
    merge_commit: Option<&str>,
    attempts_used: i32,
) -> (Uuid, Option<Uuid>) {
    let task_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, status, attempts_used, infra_attempts) \
         VALUES ($1, $2, $3, $4, $5, 0)",
    )
    .bind(task_id)
    .bind(project_id)
    .bind(task_title)
    .bind(task_status)
    .bind(attempts_used)
    .execute(pool)
    .await
    .expect("insert task");
    let run_id = if let Some(run_status) = run_status {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO runs (id, task_id, attempt_number, status, merge_commit) \
             VALUES ($1, $2, 1, $3, $4)",
        )
        .bind(id)
        .bind(task_id)
        .bind(run_status)
        .bind(merge_commit)
        .execute(pool)
        .await
        .expect("insert run");
        Some(id)
    } else {
        None
    };
    (task_id, run_id)
}

async fn event_count(pool: &PgPool, project_id: Uuid, event_type: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1 AND type = $2")
        .bind(project_id)
        .bind(event_type)
        .fetch_one(pool)
        .await
        .expect("event count")
}

async fn audit_count(pool: &PgPool, project_id: Uuid, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = $2")
        .bind(project_id)
        .bind(action)
        .fetch_one(pool)
        .await
        .expect("audit count")
}

async fn task_attempts(pool: &PgPool, task_id: Uuid) -> (i32, i32) {
    let row = sqlx::query("SELECT attempts_used, infra_attempts FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(pool)
        .await
        .expect("task attempts");
    (row.get("attempts_used"), row.get("infra_attempts"))
}

#[tokio::test]
async fn merge_completion_records_idempotent_sync_job_and_skips_without_remote() {
    let Some(db) = migrated_test_db_or_skip("p309_merge_completion_records_sync").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "p309-sync-owner@example.test", "owner").await;
    let project = seed_project(pool, "p309-sync-project", owner, Some(REPO_URL), "dev").await;
    let (task_id, run_id) = seed_task_run(
        pool,
        project,
        "Merged task",
        "done",
        Some("succeeded"),
        Some(MERGE_A),
        1,
    )
    .await;
    let run_id = run_id.expect("run");
    let context = CompletionContext {
        queue_config: atrium_server::queue::QueueConfig::default(),
        command_id: Uuid::now_v7(),
        project_id: project,
        task_id,
        run_id: Some(run_id),
        kind: CommandKind::MergeRun,
        status: CommandCompletionStatus::Succeeded,
        attempt: 1,
        worker_id: None,
        idempotency_key: format!("merge_run:{run_id}"),
        stored_result: json!({"merged": true, "merge_commit": MERGE_A}),
        recorded_at: at(10),
    };
    let mut tx = pool.begin().await.expect("tx");
    let outcome = record_checkout_sync_after_merge_completion(&mut tx, &context)
        .await
        .expect("record sync")
        .expect("merge success records job");
    tx.commit().await.expect("commit");
    assert!(!outcome.replayed);
    assert_eq!(outcome.job.status, CheckoutSyncStatus::Queued);
    assert_eq!(outcome.job.target_branch, "dev");
    assert_eq!(outcome.job.target_commit, MERGE_A);
    assert_eq!(outcome.job.project_id.as_uuid(), project);
    assert_eq!(
        outcome
            .job
            .task_id
            .map(atrium_contracts::ids::TaskId::as_uuid),
        Some(task_id)
    );
    assert_eq!(
        outcome
            .job
            .run_id
            .map(atrium_contracts::ids::RunId::as_uuid),
        Some(run_id)
    );
    assert_eq!(
        outcome.job.job_id,
        Uuid::parse_str(&outcome.job.job_id)
            .expect("uuid")
            .to_string()
    );
    assert_eq!(event_count(pool, project, EVENT_SYNC_REQUESTED).await, 1);
    assert_eq!(audit_count(pool, project, EVENT_SYNC_REQUESTED).await, 1);
    let attempts_after = task_attempts(pool, task_id).await;
    assert_eq!(attempts_after, (1, 0));

    // Duplicate hook replay returns the same durable job with no duplicate events/audit.
    let mut tx = pool.begin().await.expect("tx");
    let replay = record_checkout_sync_after_merge_completion(&mut tx, &context)
        .await
        .expect("replay")
        .expect("job");
    tx.commit().await.expect("commit");
    assert!(replay.replayed);
    assert_eq!(replay.job.job_id, outcome.job.job_id);
    assert_eq!(event_count(pool, project, EVENT_SYNC_REQUESTED).await, 1);
    assert_eq!(audit_count(pool, project, EVENT_SYNC_REQUESTED).await, 1);

    // Non-successful merge completion records nothing.
    let mut failed_context = context.clone();
    failed_context.status = CommandCompletionStatus::Failed;
    let mut tx = pool.begin().await.expect("tx");
    assert!(
        record_checkout_sync_after_merge_completion(&mut tx, &failed_context)
            .await
            .expect("non-success")
            .is_none()
    );
    tx.rollback().await.expect("rollback");

    // No remote configured -> durable skipped/not-applicable job with event/audit.
    let no_remote_project = seed_project(pool, "p309-no-remote", owner, None, "dev").await;
    let (task2, run2) = seed_task_run(
        pool,
        no_remote_project,
        "No remote task",
        "done",
        Some("succeeded"),
        Some(MERGE_B),
        0,
    )
    .await;
    let no_remote_context = CompletionContext {
        queue_config: atrium_server::queue::QueueConfig::default(),
        command_id: Uuid::now_v7(),
        project_id: no_remote_project,
        task_id: task2,
        run_id: run2,
        kind: CommandKind::MergeRun,
        status: CommandCompletionStatus::Succeeded,
        attempt: 1,
        worker_id: None,
        idempotency_key: format!("merge_run:{task2}"),
        stored_result: json!({"merged": true, "merge_commit": MERGE_B}),
        recorded_at: at(20),
    };
    let mut tx = pool.begin().await.expect("tx");
    let skipped = record_checkout_sync_after_merge_completion(&mut tx, &no_remote_context)
        .await
        .expect("skipped")
        .expect("job");
    tx.commit().await.expect("commit");
    assert_eq!(skipped.job.status, CheckoutSyncStatus::Skipped);
    assert_eq!(
        skipped.job.last_error_code.as_deref(),
        Some("no_remote_configured")
    );
    assert!(skipped.job.finished_at.is_some());
    assert_eq!(
        event_count(pool, no_remote_project, EVENT_SYNC_SKIPPED).await,
        1
    );
    assert_eq!(
        audit_count(pool, no_remote_project, EVENT_SYNC_SKIPPED).await,
        1
    );

    // Protected default branch is rejected (never sync/push main/master).
    let protected_project =
        seed_project(pool, "p309-protected", owner, Some(REPO_URL), "master").await;
    let protected_task = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, 'x', 'done')")
        .bind(protected_task)
        .bind(protected_project)
        .execute(pool)
        .await
        .expect("task");
    let mut tx = pool.begin().await.expect("tx");
    let error = record_checkout_sync_in_tx(
        &mut tx,
        &RecordCheckoutSyncInput {
            project_id: protected_project,
            task_id: Some(protected_task),
            run_id: Uuid::now_v7(),
            merge_commit: MERGE_A.to_owned(),
            actor: QueueActor::User(owner),
            now: at(30),
        },
    )
    .await
    .expect_err("protected branch rejected");
    assert!(matches!(
        error,
        atrium_server::queue::QueueError::Conflict(_)
    ));
    tx.rollback().await.expect("rollback");

    // Hook wrapper type is exported and can be installed (smoke construction).
    let hook = UpdatesCompletionHook::new();
    let _ = hook.config();
    let _ = std::mem::size_of_val(&hook);
    let _ = std::any::type_name::<dyn CommandCompletionHook>();
    let key = checkout_sync_idempotency_key(
        ProjectId::from_uuid(project),
        RunId::from_uuid(run_id),
        &MERGE_A.to_ascii_uppercase(),
    );
    let found = CheckoutSyncService::new(pool.clone())
        .find_by_idempotency_key(&key)
        .await
        .expect("lookup")
        .expect("job by key");
    assert_eq!(found.job_id, outcome.job.job_id);
}

#[tokio::test]
async fn merge_replay_cannot_adopt_another_task_or_reissue_a_lost_checkout() {
    let Some(db) = migrated_test_db_or_skip("p309_checkout_request_replay").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "replay@example.test", "owner").await;
    let project = seed_project(pool, "replay-identity", owner, Some(REPO_URL), "dev").await;
    let service = CheckoutSyncService::new(pool.clone());
    let (other, _) = seed_task_run(pool, project, "Other", "done", None, None, 1).await;
    let mut invalid_replays = Vec::new();
    for (name, commit, change) in [
        (
            "wrong-task",
            MERGE_A,
            "UPDATE checkout_sync_jobs SET task_id=$2 WHERE id=$1",
        ),
        (
            "lost-key",
            MERGE_B,
            "UPDATE checkout_sync_jobs SET idempotency_key='other' WHERE id=$1",
        ),
        (
            "lost-job",
            "cccccccccccccccccccccccccccccccccccccccc",
            "DELETE FROM checkout_sync_jobs WHERE id=$1",
        ),
    ] {
        let (task, run) = seed_task_run(
            pool,
            project,
            name,
            "done",
            Some("succeeded"),
            Some(commit),
            1,
        )
        .await;
        let request = EnqueueCheckoutSyncRequest {
            project_id: project,
            task_id: Some(task),
            run_id: run.unwrap(),
            merge_commit: commit.into(),
            actor: QueueActor::User(owner),
            now: at(1),
        };
        let original = service.enqueue(&request).await.unwrap();
        let id = Uuid::parse_str(&original.job.job_id).unwrap();
        assert!(service.enqueue(&request).await.unwrap().replayed);
        let mut query = sqlx::query(change).bind(id);
        if name == "wrong-task" {
            query = query.bind(other);
        }
        assert_eq!(query.execute(pool).await.unwrap().rows_affected(), 1);
        if !matches!(
            service.enqueue(&request).await,
            Err(atrium_server::updates::UpdateError::IdempotencyConflict)
        ) {
            invalid_replays.push(name);
        }
    }
    assert!(invalid_replays.is_empty(), "{invalid_replays:?}");
    assert_eq!(event_count(pool, project, EVENT_SYNC_REQUESTED).await, 3);
    assert_eq!(audit_count(pool, project, EVENT_SYNC_REQUESTED).await, 3);
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM checkout_sync_jobs WHERE project_id=$1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(count, 2);
}

#[tokio::test]
async fn credential_bearing_legacy_remote_never_enters_a_job_or_reaches_a_worker() {
    let Some(db) = migrated_test_db_or_skip("p309_credential_remote").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "p309-old-url@example.test", "owner").await;
    let old = "https://git:PRIVATE_SENTINEL@git.example.invalid/org/repo.git";
    let project = seed_project(pool, "p309-old-url", owner, Some(old), "dev").await;
    let (task, run) = seed_task_run(
        pool,
        project,
        "Legacy",
        "done",
        Some("succeeded"),
        Some(MERGE_A),
        1,
    )
    .await;
    let service = CheckoutSyncService::new(pool.clone());
    let request = EnqueueCheckoutSyncRequest {
        project_id: project,
        task_id: Some(task),
        run_id: run.unwrap(),
        merge_commit: MERGE_A.to_owned(),
        actor: QueueActor::User(owner),
        now: at(0),
    };
    let job = service.enqueue(&request).await.unwrap().job;
    assert!(service.enqueue(&request).await.unwrap().replayed);
    let unsafe_rows: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM checkout_sync_jobs j WHERE j.project_id=$1 AND to_jsonb(j)::text LIKE '%PRIVATE_SENTINEL%') \
            OR EXISTS(SELECT FROM events e WHERE e.project_id=$1 AND to_jsonb(e)::text LIKE '%PRIVATE_SENTINEL%') \
            OR EXISTS(SELECT FROM audit_events a WHERE a.project_id=$1 AND to_jsonb(a)::text LIKE '%PRIVATE_SENTINEL%')",
    ).bind(project).fetch_one(pool).await.unwrap();
    assert!(
        !unsafe_rows,
        "unsafe project URL entered the checkout history"
    );
    assert_eq!(job.status, CheckoutSyncStatus::NeedsAttention);
    assert_eq!(
        job.last_error_code.as_deref(),
        Some("unsafe_repository_url")
    );
    assert_eq!(job.attempt, 0);
    assert!(job.finished_at.is_some());
    assert_eq!(audit_count(pool, project, EVENT_SYNC_FAILED).await, 1);
    assert_eq!(event_count(pool, project, EVENT_SYNC_FAILED).await, 1);
    // Simulate a queued direct job from a pre-snapshot server.
    sqlx::query("UPDATE checkout_sync_jobs SET status='queued', finished_at=NULL, last_error_code=NULL, last_error_message=NULL WHERE project_id=$1")
        .bind(project).execute(pool).await.unwrap();
    let worker_id = seed_worker(pool, "p309-safe-worker").await;
    let claim = service
        .claim_next(&ClaimCheckoutSyncRequest {
            worker_id,
            allowed_project_ids: vec![project],
            now: at(1),
        })
        .await
        .unwrap();
    assert!(claim.is_none());
    let status: (String, i32, Option<String>) = sqlx::query_as(
        "SELECT status,attempt,source_repository_url FROM checkout_sync_jobs WHERE project_id=$1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(status, ("needs_attention".to_owned(), 0, None));
    assert_eq!(task_attempts(pool, task).await, (1, 0));
}

#[tokio::test]
async fn internal_checkout_claim_respects_the_worker_heartbeat_and_update_lock() {
    let Some(db) = migrated_test_db_or_skip("p309_checkout_update_lock").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "p309-update-lock@example.test", "owner").await;
    let project = seed_project(pool, "update-lock", owner, Some(REPO_URL), "dev").await;
    let (task, run) = seed_task_run(
        pool,
        project,
        "Update lock",
        "done",
        Some("succeeded"),
        Some(MERGE_A),
        1,
    )
    .await;
    let worker = seed_worker(pool, "rollover").await;
    let service = CheckoutSyncService::new(pool.clone());
    let job = service
        .enqueue(&EnqueueCheckoutSyncRequest {
            project_id: project,
            task_id: Some(task),
            run_id: run.unwrap(),
            merge_commit: MERGE_A.to_owned(),
            actor: QueueActor::User(owner),
            now: at(0),
        })
        .await
        .unwrap()
        .job;
    let claim = async || {
        service
            .claim_next(&ClaimCheckoutSyncRequest {
                worker_id: worker,
                allowed_project_ids: vec![project],
                now: at(300),
            })
            .await
            .unwrap()
    };
    assert!(claim().await.is_none(), "heartbeat expired");
    heartbeat(pool, worker, at(300)).await;
    let updates = atrium_server::updates::UpdateJobService::new(pool.clone());
    updates
        .schedule(
            &[worker],
            &p3_09_support::fixture_signed_update("upd-checkout"),
            QueueActor::User(owner),
            Some(owner),
            at(300),
        )
        .await
        .unwrap();
    assert!(claim().await.is_none(), "worker is waiting for its update");
    assert_eq!(
        service
            .get_job(Uuid::parse_str(&job.job_id).unwrap())
            .await
            .unwrap()
            .unwrap()
            .attempt,
        0
    );
    assert_eq!(
        updates
            .claim_for_worker(worker, at(301))
            .await
            .unwrap()
            .unwrap()
            .attempt,
        1
    );
}

#[tokio::test]
async fn checkout_sync_claim_concurrency_allowlist_success_and_replay() {
    let Some(db) = migrated_test_db_or_skip("p309_sync_claim_concurrency").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "p309-claim-owner@example.test", "owner").await;
    let project = seed_project(pool, "p309-claim-project", owner, Some(REPO_URL), "dev").await;
    let other_project =
        seed_project(pool, "p309-other-project", owner, Some(REPO_URL), "dev").await;
    let (task_id, run_id) = seed_task_run(
        pool,
        project,
        "Claim task",
        "done",
        Some("succeeded"),
        Some(MERGE_A),
        1,
    )
    .await;
    let run_id = run_id.expect("run");
    let worker_a = seed_worker(pool, "p309-worker-a").await;
    let worker_b = seed_worker(pool, "p309-worker-b").await;
    let service = CheckoutSyncService::with_config(
        pool.clone(),
        CheckoutSyncConfig {
            lease_ttl: Duration::seconds(120),
            retry_backoff: Duration::seconds(30),
            max_attempts: 2,
        },
    );
    let job = service
        .enqueue(&EnqueueCheckoutSyncRequest {
            project_id: project,
            task_id: Some(task_id),
            run_id,
            merge_commit: MERGE_A.to_owned(),
            actor: QueueActor::User(owner),
            now: at(0),
        })
        .await
        .expect("enqueue")
        .job;
    assert_eq!(job.status, CheckoutSyncStatus::Queued);
    assert_eq!(job.max_attempts, 2);
    let job_uuid = Uuid::parse_str(&job.job_id).expect("uuid");

    // Empty/foreign allowlists cannot claim the job.
    assert!(
        service
            .claim_next(&ClaimCheckoutSyncRequest {
                worker_id: worker_a,
                allowed_project_ids: vec![],
                now: at(1),
            })
            .await
            .expect("empty")
            .is_none()
    );
    assert!(
        service
            .claim_next(&ClaimCheckoutSyncRequest {
                worker_id: worker_a,
                allowed_project_ids: vec![other_project],
                now: at(1),
            })
            .await
            .expect("other")
            .is_none()
    );

    // Concurrent claims from two workers: exactly one gets the job.
    let service_a = service.clone();
    let service_b = service.clone();
    let claim_a = tokio::spawn(async move {
        service_a
            .claim_next(&ClaimCheckoutSyncRequest {
                worker_id: worker_a,
                allowed_project_ids: vec![project],
                now: at(2),
            })
            .await
            .expect("claim a")
    });
    let claim_b = tokio::spawn(async move {
        service_b
            .claim_next(&ClaimCheckoutSyncRequest {
                worker_id: worker_b,
                allowed_project_ids: vec![project],
                now: at(2),
            })
            .await
            .expect("claim b")
    });
    let (first, second) = tokio::join!(claim_a, claim_b);
    let first = first.expect("join a");
    let second = second.expect("join b");
    let claimed = match (first, second) {
        (Some(job), None) | (None, Some(job)) => job,
        (Some(_), Some(_)) => panic!("job was claimed twice"),
        (None, None) => panic!("job was not claimed"),
    };
    assert_eq!(claimed.job_id, job_uuid);
    assert_eq!(claimed.job.status, CheckoutSyncStatus::Running);
    assert_eq!(claimed.job.attempt, 1);
    assert_ne!(claimed.lease_token, "");
    let claiming_worker = claimed.job.worker_id.expect("worker id").as_uuid();
    assert_eq!(claimed.job.max_attempts, 2);
    let audit: serde_json::Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE target_type='checkout_sync_job'
         AND target_id=$1 AND actor_type='worker' AND actor_id=$2 AND action='checkout.sync_claimed'",
    ).bind(job_uuid).bind(claiming_worker).fetch_one(pool).await.unwrap();
    assert_eq!(audit["attempt"], 1);
    assert_eq!(audit["max_attempts"], 2);
    let encoded = audit.to_string();
    assert!(!encoded.contains(&claimed.lease_token));
    assert!(!encoded.contains(&atrium_server::auth::hash_secret(&claimed.lease_token)));
    assert!(!encoded.contains(REPO_URL));

    // Lease id/token mismatch returns lease_lost and does not mutate.
    let wrong = CompleteCheckoutSyncInput {
        job_id: job_uuid,
        worker_id: claiming_worker,
        lease_id: claimed.lease_id,
        lease_token: "TEST_wrong_lease_token".to_owned(),
        status: CheckoutSyncResultStatus::Succeeded,
        remote_ref: Some("refs/heads/dev".to_owned()),
        remote_head: Some(MERGE_A.to_owned()),
        error_code: None,
        error_message: None,
        classification: None,
        retryable: false,
        now: at(3),
    };
    let error = service.complete(&wrong).await.expect_err("lease mismatch");
    assert!(matches!(
        error,
        atrium_server::updates::UpdateError::LeaseLost
    ));

    // Successful completion persists remote evidence/events/audit.
    let success = CompleteCheckoutSyncInput {
        lease_token: claimed.lease_token.clone(),
        ..wrong.clone()
    };
    let outcome = service.complete(&success).await.expect("complete");
    assert!(!outcome.replayed);
    assert_eq!(outcome.job.status, CheckoutSyncStatus::Succeeded);
    assert_eq!(outcome.job.remote_ref.as_deref(), Some("refs/heads/dev"));
    assert_eq!(outcome.job.remote_head.as_deref(), Some(MERGE_A));
    assert!(outcome.job.finished_at.is_some());
    assert_eq!(task_attempts(pool, task_id).await, (1, 0));
    assert_eq!(event_count(pool, project, EVENT_SYNC_COMPLETED).await, 1);
    assert_eq!(audit_count(pool, project, EVENT_SYNC_COMPLETED).await, 1);
    let stored: serde_json::Value =
        sqlx::query_scalar("SELECT result FROM checkout_sync_jobs WHERE id = $1")
            .bind(job_uuid)
            .fetch_one(pool)
            .await
            .expect("result");
    assert_eq!(stored["remote_head"], MERGE_A);

    // Identical replay returns stored outcome with no duplicate events; different payload conflicts.
    let replay = service.complete(&success).await.expect("replay");
    assert!(replay.replayed);
    // A direct result acknowledged by the previous server has no protected
    // evidence in its fingerprint. Retrying it after upgrade must be harmless.
    sqlx::query(
        "UPDATE checkout_sync_jobs SET result=jsonb_set(result,'{fingerprint}',
         (result->'fingerprint') - ARRAY['integration_branch','local_merge_commit',
          'remote_merge_commit','ancestry_verified']) WHERE id=$1",
    )
    .bind(job_uuid)
    .execute(pool)
    .await
    .unwrap();
    assert!(
        service
            .complete(&success)
            .await
            .expect("pre-upgrade replay")
            .replayed
    );
    assert_eq!(event_count(pool, project, EVENT_SYNC_COMPLETED).await, 1);
    let mut conflict = success.clone();
    conflict.remote_head = Some(MERGE_B.to_owned());
    let error = service.complete(&conflict).await.expect_err("conflict");
    assert!(matches!(
        error,
        atrium_server::updates::UpdateError::Conflict(_)
    ));
}

#[tokio::test]
async fn checkout_sync_failures_classify_retry_bounded_and_never_consume_attempts() {
    let Some(db) = migrated_test_db_or_skip("p309_sync_failures_bounded_retry").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "p309-fail-owner@example.test", "owner").await;
    let project = seed_project(pool, "p309-fail-project", owner, Some(REPO_URL), "dev").await;
    let worker = seed_worker(pool, "p309-fail-worker").await;
    let service = CheckoutSyncService::with_config(
        pool.clone(),
        CheckoutSyncConfig {
            lease_ttl: Duration::seconds(120),
            retry_backoff: Duration::seconds(30),
            max_attempts: 3,
        },
    );

    // Diverged remote -> terminal needs_attention, remote unchanged.
    let (task_div, run_div) = seed_task_run(
        pool,
        project,
        "Diverged task",
        "done",
        Some("succeeded"),
        Some(MERGE_A),
        2,
    )
    .await;
    let div_job = service
        .enqueue(&EnqueueCheckoutSyncRequest {
            project_id: project,
            task_id: Some(task_div),
            run_id: run_div.expect("run"),
            merge_commit: MERGE_A.to_owned(),
            actor: QueueActor::User(owner),
            now: at(0),
        })
        .await
        .expect("enqueue")
        .job;
    let div_id = Uuid::parse_str(&div_job.job_id).expect("uuid");
    let claimed = service
        .claim_next(&ClaimCheckoutSyncRequest {
            worker_id: worker,
            allowed_project_ids: vec![project],
            now: at(1),
        })
        .await
        .expect("claim")
        .expect("job");
    let outcome = service
        .complete(&CompleteCheckoutSyncInput {
            job_id: div_id,
            worker_id: worker,
            lease_id: claimed.lease_id,
            lease_token: claimed.lease_token,
            status: CheckoutSyncResultStatus::Failed,
            remote_ref: None,
            remote_head: None,
            error_code: Some("remote_diverged".to_owned()),
            error_message: Some("Remote branch diverged; remote unchanged.".to_owned()),
            classification: Some(SyncFailureClass::NeedsAttention),
            retryable: true,
            now: at(2),
        })
        .await
        .expect("complete failed");
    assert_eq!(outcome.job.status, CheckoutSyncStatus::NeedsAttention);
    assert!(outcome.job.remote_head.is_none());
    assert_eq!(
        outcome.job.last_error_code.as_deref(),
        Some("remote_diverged")
    );
    assert_eq!(task_attempts(pool, task_div).await, (2, 0));
    assert_eq!(event_count(pool, project, EVENT_SYNC_FAILED).await, 1);

    // Infrastructure failure retries boundedly (max 3 attempts) then fails terminally.
    let (task_inf, run_inf) = seed_task_run(
        pool,
        project,
        "Infra task",
        "done",
        Some("succeeded"),
        Some(MERGE_B),
        1,
    )
    .await;
    let inf_job = service
        .enqueue(&EnqueueCheckoutSyncRequest {
            project_id: project,
            task_id: Some(task_inf),
            run_id: run_inf.expect("run"),
            merge_commit: MERGE_B.to_owned(),
            actor: QueueActor::User(owner),
            now: at(100),
        })
        .await
        .expect("enqueue")
        .job;
    let inf_id = Uuid::parse_str(&inf_job.job_id).expect("uuid");
    for attempt in 1..=3 {
        let now = at(100 + i64::from(attempt) * 100);
        heartbeat(pool, worker, now).await;
        let claimed = service
            .claim_next(&ClaimCheckoutSyncRequest {
                worker_id: worker,
                allowed_project_ids: vec![project],
                now,
            })
            .await
            .expect("claim")
            .expect("due job");
        assert_eq!(claimed.job_id, inf_id);
        assert_eq!(claimed.job.attempt, attempt);
        let outcome = service
            .complete(&CompleteCheckoutSyncInput {
                job_id: inf_id,
                worker_id: worker,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token,
                status: CheckoutSyncResultStatus::Failed,
                remote_ref: None,
                remote_head: None,
                error_code: Some("push_failed".to_owned()),
                error_message: Some("Push failed; remote unchanged.".to_owned()),
                classification: Some(SyncFailureClass::Infrastructure),
                retryable: true,
                now: now + Duration::seconds(1),
            })
            .await
            .expect("complete infra");
        if attempt < 3 {
            assert_eq!(outcome.job.status, CheckoutSyncStatus::Queued);
            // Not eligible before next_attempt_at.
            assert!(
                service
                    .claim_next(&ClaimCheckoutSyncRequest {
                        worker_id: worker,
                        allowed_project_ids: vec![project],
                        now: now + Duration::seconds(2),
                    })
                    .await
                    .expect("early claim")
                    .is_none()
            );
        } else {
            assert_eq!(outcome.job.status, CheckoutSyncStatus::Failed);
            assert!(outcome.job.finished_at.is_some());
        }
    }
    assert_eq!(
        event_count(pool, project, EVENT_SYNC_RETRY_SCHEDULED).await,
        2
    );
    assert_eq!(event_count(pool, project, EVENT_SYNC_FAILED).await, 2);
    assert_eq!(task_attempts(pool, task_inf).await, (1, 0));

    // Lease expiry recovery retries infrastructure-shaped jobs without task attempts.
    let (task_exp, run_exp) = seed_task_run(
        pool,
        project,
        "Expired lease task",
        "done",
        Some("succeeded"),
        Some("dddddddddddddddddddddddddddddddddddddddd"),
        1,
    )
    .await;
    let exp_job = service
        .enqueue(&EnqueueCheckoutSyncRequest {
            project_id: project,
            task_id: Some(task_exp),
            run_id: run_exp.expect("run"),
            merge_commit: "dddddddddddddddddddddddddddddddddddddddd".to_owned(),
            actor: QueueActor::User(owner),
            now: at(1000),
        })
        .await
        .expect("enqueue")
        .job;
    let exp_id = Uuid::parse_str(&exp_job.job_id).expect("uuid");
    heartbeat(pool, worker, at(1001)).await;
    let claimed = service
        .claim_next(&ClaimCheckoutSyncRequest {
            worker_id: worker,
            allowed_project_ids: vec![project],
            now: at(1001),
        })
        .await
        .expect("claim")
        .expect("job");
    assert_eq!(claimed.job_id, exp_id);
    let another = seed_project(
        pool,
        "scope-expiry",
        owner,
        Some("https://git.example.test/org/other.git"),
        "dev",
    )
    .await;
    assert!(
        service
            .claim_next(&ClaimCheckoutSyncRequest {
                worker_id: worker,
                allowed_project_ids: vec![another],
                now: claimed.lease_expires_at + Duration::seconds(1),
            })
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        service.get_job(exp_id).await.unwrap().unwrap().status,
        CheckoutSyncStatus::Running,
        "a claim for another project may not consume the retry budget"
    );
    assert_eq!(
        service
            .recover_expired(claimed.lease_expires_at - Duration::milliseconds(1))
            .await
            .unwrap(),
        Vec::<Uuid>::new()
    );
    let expired = service
        .recover_expired(claimed.lease_expires_at)
        .await
        .expect("recover");
    assert_eq!(expired, vec![exp_id]);
    let recovered = service.get_job(exp_id).await.expect("get").expect("job");
    assert_eq!(recovered.status, CheckoutSyncStatus::Queued);
    assert_eq!(recovered.last_error_code.as_deref(), Some("lease_expired"));
    assert_eq!(recovered.attempt, 1);
    assert_eq!(task_attempts(pool, task_exp).await, (1, 0));
    let _ = json!({});
}
