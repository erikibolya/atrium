use super::*;
use p3_04_support::{bearer_headers, create_pat};

mod released;

async fn wait_status(pool: &PgPool, task: Uuid, expected: &str) {
    let start = std::time::Instant::now();
    loop {
        let status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id=$1")
            .bind(task)
            .fetch_one(pool)
            .await
            .unwrap();
        if status == expected {
            return;
        }
        if matches!(status.as_str(), "done" | "cancelled" | "blocked")
            || start.elapsed() > Duration::from_secs(90)
        {
            let rows: Vec<(String, Option<serde_json::Value>)> = sqlx::query_as(
                "SELECT status, result->'error' FROM worker_commands WHERE task_id=$1",
            )
            .bind(task)
            .fetch_all(pool)
            .await
            .unwrap();
            panic!("expected {expected}, got {status}: {rows:?}");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_through_human_merge() {
    exercise("adopt-ok").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_atomic_resume_through_human_merge() {
    Box::pin(exercise("adopt-resume")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_wrong_head() {
    exercise("adopt-wrong").await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_dirty_checkout() {
    exercise("adopt-dirty").await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_review_edit() {
    exercise("adopt-edit").await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_stale_base() {
    exercise("adopt-stale").await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_failed_verify() {
    exercise("adopt-verify").await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_failed_review() {
    exercise("adopt-review").await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_missing_reviewer_before_launch_releases_without_unknown_usage() {
    Box::pin(exercise("adopt-missing-model")).await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_merge_head_swap() {
    exercise("adopt-swap").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_retries_the_same_quota_boundary_under_grant_contention() {
    Box::pin(exercise("adopt-quota")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_changed_project_check_prevents_approval() {
    Box::pin(exercise("adopt-check")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_changed_check_after_approval_blocks_merge_without_occupying_the_queue() {
    Box::pin(exercise("adopt-postcheck")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_refuses_a_moved_default_head_after_approval() {
    Box::pin(exercise("adopt-advanced")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_merge_requires_capability_and_keeps_settings_until_lease_recovery() {
    Box::pin(exercise("adopt-recovery")).await;
}

async fn paused_admission(
    app: &TestApp,
    slug: &str,
) -> (p3_04_support::Session, Uuid, Uuid, Uuid, serde_json::Value) {
    let pool = &app.pool;
    let (owner, project, task) = seed_project_task_for_worker(pool, slug).await;
    add_membership(pool, project, owner, "manager", owner).await;
    let session = login(app, &format!("{slug}@at-s02-e2e.test")).await;
    let pause = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        session.mutation_headers(),
        Some(&json!({"expected_revision":1})),
    )
    .await;
    assert_eq!(pause.status, 200, "{}", pause.text);
    let other = seed_task(pool, project, "Other saved change").await;
    for queued in [task, other] {
        let response = send_json(
            app,
            Method::POST,
            &format!("/api/v1/tasks/{queued}/queue"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(response.status, 200, "{}", response.text);
    }
    let body = json!({
        "expected_revision": 2, "only_task_id": task,
        "deadline_at": p3_04_support::wire_timestamp_from_now(1800),
        "verify_existing": {"expected_revision":1, "commit_sha":"a".repeat(40), "evidence_ref":"ticket:123"},
    });
    (session, project, task, other, body)
}

async fn scoped_recovery_fixture(
    app: &TestApp,
    slug: &str,
) -> (atrium_server::queue::ClaimContext, Uuid, Uuid) {
    let (session, project, task, held, body) = paused_admission(app, slug).await;
    let pool = &app.pool;
    support::db::clear_bootstrap_roster(pool, project).await;
    sqlx::query(
        "INSERT INTO agent_instances (id, project_id, role_key, name, status)
         VALUES ($1, $2, 'programmer', 'Only programmer', 'active')",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("UPDATE tasks SET role_key='programmer' WHERE id IN ($1,$2)")
        .bind(task)
        .bind(held)
        .execute(pool)
        .await
        .unwrap();
    let resume = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/resume"),
        session.mutation_headers(),
        Some(&body),
    )
    .await;
    assert_eq!(resume.status, 200, "{}", resume.text);
    let worker_id = p3_04_support::seed_worker(pool, slug).await;
    sqlx::query("UPDATE workers SET capability_tags=ARRAY['verify-existing-v1'] WHERE id=$1")
        .bind(worker_id)
        .execute(pool)
        .await
        .unwrap();
    let claim = atrium_server::queue::ClaimContext {
        worker_id,
        allowed_project_ids: vec![project],
        supported_kinds: vec![atrium_server::queue::CommandKind::RunTask],
        available_slots: 1,
        now: OffsetDateTime::now_utc(),
    };
    (claim, task, held)
}

#[tokio::test]
async fn verify_existing_requeues_expired_reservation_despite_held_programmer_work() {
    let Some(db) = migrated_test_db_or_skip("adopt-held").await else {
        return;
    };
    let pool = db.pool();
    let app = TestApp::new(&db);
    let (claim, task, held) = scoped_recovery_fixture(&app, "adopt-held").await;
    let queue = QueueService::new(pool.clone());
    sqlx::query(
        "UPDATE budget_reservations SET expires_at=$2 WHERE task_id=$1 AND status='active'",
    )
    .bind(task)
    .bind(claim.now)
    .execute(pool)
    .await
    .unwrap();
    assert!(queue.claim_next(&claim).await.unwrap().is_none());
    let cancelled: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE task_id=$1")
            .bind(task)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(cancelled, "cancelled");
    let tick = SupervisorService::new(pool.clone())
        .tick(claim.now)
        .await
        .unwrap();
    let plan = tick.plan.unwrap();
    assert_eq!(plan.entries.len(), 1);
    assert_eq!(plan.entries[0].task_id, task);
    assert_eq!(plan.entries[0].reason, "new_enqueue");
    let recovered = queue.claim_next(&claim).await.unwrap().unwrap();
    assert_eq!(tick.enqueued_command_ids, [recovered.command.id]);
    assert_eq!(recovered.command.task_id, Some(task));
    assert_eq!(
        recovered.command.payload["verify_existing_sha"],
        "a".repeat(40)
    );
    assert_eq!(recovered.command.payload["inherited"], true);
    let untouched: (String, i32, bool) = sqlx::query_as(
        "SELECT status,attempt,payload='{}' AND claimed_at IS NULL FROM worker_commands WHERE task_id=$1",
    )
    .bind(held)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(untouched, ("queued".into(), 0, true));
}

#[tokio::test]
async fn verify_existing_reclaims_a_released_pin_before_the_original_expiry() {
    let Some(db) = migrated_test_db_or_skip("adopt-release").await else {
        return;
    };
    let pool = db.pool();
    let app = TestApp::new(&db);
    let (mut claim, task, _) = scoped_recovery_fixture(&app, "adopt-release").await;
    let queue = QueueService::new(pool.clone());
    let first = queue.claim_next(&claim).await.unwrap().unwrap();
    assert_eq!(first.command.task_id, Some(task));
    claim.now += time::Duration::seconds(1);
    assert!(claim.now < first.lease_expires_at);
    let release = queue
        .release_lease(&atrium_server::queue::ReleaseLeaseRequest {
            command_id: first.command.id,
            worker_id: claim.worker_id,
            lease_id: first.lease_id,
            lease_token: first.lease_token,
            now: claim.now,
        })
        .await
        .unwrap();
    let replacement = release.recovered_commands[0].new_command_id.unwrap();
    let retry = queue.claim_next(&claim).await.unwrap();
    let state: (String, i32, i32, Option<String>) = sqlx::query_as(
        "SELECT status,attempts_used,infra_attempts,needs_attention_reason FROM tasks WHERE id=$1",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(state, ("running".into(), 1, 1, None));
    let retry = retry.unwrap();
    assert_eq!(retry.command.id, replacement);
    assert_eq!(retry.command.payload["inherited"], true);
    for key in [
        "verify_existing_sha",
        "verification_settings",
        "evidence_ref",
    ] {
        assert_eq!(retry.command.payload[key], first.command.payload[key]);
    }
}

#[tokio::test]
async fn verify_existing_rejects_another_selected_task_and_elapsed_deadline() {
    let Some(db) = migrated_test_db_or_skip("adopt-restricted").await else {
        return;
    };
    let app = TestApp::new(&db);
    let (session, project, task, other, mut body) =
        paused_admission(&app, "adopt-restricted").await;
    let pin = body
        .as_object_mut()
        .unwrap()
        .remove("verify_existing")
        .unwrap();
    let resume = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/resume"),
        session.mutation_headers(),
        Some(&body),
    )
    .await;
    assert_eq!(resume.status, 200, "{}", resume.text);
    for id in [other, task] {
        if id == task {
            sqlx::query("UPDATE project_loops SET deadline_at=$2 WHERE project_id=$1")
                .bind(project)
                .bind(OffsetDateTime::now_utc() - time::Duration::SECOND)
                .execute(db.pool())
                .await
                .unwrap();
        }
        let response = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/tasks/{id}/verify-existing"),
            session.mutation_headers(),
            Some(&pin),
        )
        .await;
        assert_eq!(response.status, 409, "{}", response.text);
    }
    let changes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id=$1 AND payload <> '{}'::jsonb",
    )
    .bind(project)
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(changes, 0);
}

#[tokio::test]
async fn verify_existing_replay_must_still_be_funded_when_the_loop_resumes() {
    let Some(db) = migrated_test_db_or_skip("adopt-delay").await else {
        return;
    };
    let clock = Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, clock.clone());
    let pool = db.pool();
    let (session, project, task, _, mut body) = paused_admission(&app, "adopt-delay").await;
    let api = async |action: &str, data: &serde_json::Value| {
        send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/loop/{action}"),
            session.mutation_headers(),
            Some(data),
        )
        .await
    };
    let first = api("resume", &body).await;
    assert_eq!(first.status, 200, "{}", first.text);
    let pause = api("pause", &json!({"expected_revision":3})).await;
    assert_eq!(pause.status, 200, "{}", pause.text);
    body["expected_revision"] = json!(4);
    let expires = clock.current() + time::Duration::seconds(10);
    let hold:Uuid = sqlx::query_scalar("UPDATE budget_reservations SET expires_at=$2 WHERE task_id=$1 AND status='active' RETURNING id")
        .bind(task).bind(expires).fetch_one(pool).await.unwrap();
    let mut editing = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM budget_reservations WHERE id=$1 FOR UPDATE")
        .bind(hold)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let resume = api("resume", &body);
    tokio::pin!(resume);
    tokio::select! {
        reply=&mut resume => panic!("missing reservation check: {}",reply.status),
        ()=support::db::wait_for_lock_wait(pool,"FROM budget_reservations",Some(false),"replayed verification") => {}
    }
    clock.set(expires + time::Duration::seconds(1));
    editing.rollback().await.unwrap();
    let denied = resume.await;
    assert_eq!(
        denied.status, 409,
        "verification restarted after its funding expired"
    );
    let preserved:bool = sqlx::query_scalar(
        "SELECT l.state='paused' AND l.revision=4 AND l.only_task_id=$2
          AND (SELECT count(*) FROM budget_reservations WHERE task_id=$2)=1
          AND EXISTS(SELECT FROM budget_reservations WHERE id=$3 AND expires_at=$4)
          AND (SELECT count(*) FROM audit_events WHERE project_id=$1 AND action='task.verify_existing')=1
          AND (SELECT count(*) FROM worker_commands WHERE project_id=$1 AND status='queued' AND attempt=0)=2
         FROM project_loops l WHERE l.project_id=$1"
    ).bind(project).bind(task).bind(hold).bind(expires).fetch_one(pool).await.unwrap();
    assert!(preserved);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn verify_existing_replay_cannot_resume_after_a_budget_change() {
    let Some(db) = migrated_test_db_or_skip("adopt-reprice").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (session, project, task, _, mut body) = paused_admission(&app, "adopt-reprice").await;
    let api = async |url: String, data: &serde_json::Value| {
        send_json(
            &app,
            Method::POST,
            &url,
            session.mutation_headers(),
            Some(data),
        )
        .await
    };
    let resume = format!("/api/v1/projects/{project}/loop/resume");
    let verify = format!("/api/v1/tasks/{task}/verify-existing");
    let first = api(resume.clone(), &body).await;
    assert_eq!(first.status, 200, "{}", first.text);
    let receipt = api(verify.clone(), &body["verify_existing"]).await;
    assert_eq!(receipt.status, 200, "{}", receipt.text);
    assert_eq!(receipt.body["replayed"], true);
    let limit = async |micros| {
        BudgetLimitService::new(pool.clone())
            .replace_limits(
                project,
                &ReplaceBudgetLimitsInput {
                    project_limit: BudgetLimit::new(Some(micros), None),
                    daily_limit: BudgetLimit::default(),
                    task_limits: vec![],
                    expected_revision: None,
                    if_match: None,
                },
                OffsetDateTime::now_utc(),
                None,
                &BudgetActor::system(),
            )
            .await
            .unwrap();
    };
    limit(179).await;
    let denied = api(verify, &body["verify_existing"]).await;
    assert_eq!(denied.status, 409, "{}", denied.text);
    let pause = api(
        format!("/api/v1/projects/{project}/loop/pause"),
        &json!({"expected_revision":3}),
    )
    .await;
    assert_eq!(pause.status, 200, "{}", pause.text);
    body["expected_revision"] = json!(4);
    let denied = api(resume.clone(), &body).await;
    assert_eq!(denied.status, 409, "{}", denied.text);
    let untouched:bool=sqlx::query_scalar(
        "SELECT pl.state='paused' AND pl.revision=4 AND pl.only_task_id=$2
          AND (SELECT count(*) FROM budget_reservations WHERE project_id=$1 AND status='active')=2
          AND (SELECT count(*) FROM audit_events WHERE project_id=$1 AND action='task.verify_existing')=1
          AND (SELECT count(*) FROM worker_commands WHERE project_id=$1 AND status='queued' AND attempt=0)=2
          AND EXISTS(SELECT FROM worker_commands WHERE id=$3 AND task_id=$2 AND payload->>'verify_existing_sha'=$4)
         FROM project_loops pl WHERE project_id=$1",
    ).bind(project).bind(task).bind(Uuid::parse_str(receipt.body["command_id"].as_str().unwrap()).unwrap())
        .bind("a".repeat(40)).fetch_one(pool).await.unwrap();
    assert!(
        untouched,
        "a denied resume must preserve the pin, audit and loop"
    );
    limit(180).await;
    let allowed = api(resume, &body).await;
    assert_eq!(allowed.status, 200, "{}", allowed.text);
    sqlx::query(
        "UPDATE budget_reservations SET expires_at=now() WHERE task_id=$1 AND status='active'",
    )
    .bind(task)
    .execute(pool)
    .await
    .unwrap();
    let expired = api(
        format!("/api/v1/tasks/{task}/verify-existing"),
        &body["verify_existing"],
    )
    .await;
    assert_eq!(expired.status, 409, "{}", expired.text);
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM budget_reservations WHERE task_id=$1")
            .bind(task)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(count, 1, "an old pin cannot replace an expired admission");
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn verify_existing_atomic_resume_rolls_back_invalid_stale_and_contended_pins() {
    let Some(db) = migrated_test_db_or_skip("adopt-atomic").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (session, project, task, other, body) = paused_admission(&app, "adopt-atomic").await;
    let url = format!("/api/v1/projects/{project}/loop/resume");
    let command: Uuid = sqlx::query_scalar("SELECT id FROM worker_commands WHERE task_id=$1")
        .bind(task)
        .fetch_one(pool)
        .await
        .unwrap();
    let reservation: Uuid = sqlx::query_scalar(
        "SELECT id FROM budget_reservations WHERE task_id=$1 AND status='active'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    for (field, invalid) in [
        ("expected_revision", json!(5)),
        ("commit_sha", json!("dev")),
        ("evidence_ref", json!("ticket:0")),
        ("branch", json!("custom")),
    ] {
        let mut bad = body.clone();
        bad["verify_existing"][field] = invalid;
        let denied = send_json(
            &app,
            Method::POST,
            &url,
            session.mutation_headers(),
            Some(&bad),
        )
        .await;
        assert!(denied.status.is_client_error(), "{}", denied.text);
    }
    let mut unscoped = body.clone();
    unscoped.as_object_mut().unwrap().remove("only_task_id");
    let mut null = body.clone();
    null["verify_existing"] = json!(null);
    for bad in [unscoped, null] {
        let denied = send_json(
            &app,
            Method::POST,
            &url,
            session.mutation_headers(),
            Some(&bad),
        )
        .await;
        assert!(denied.status.is_client_error(), "{}", denied.text);
    }
    for (sql, id) in [
        (
            "SELECT id FROM worker_commands WHERE id=$1 FOR UPDATE",
            command,
        ),
        ("SELECT id FROM tasks WHERE id=$1 FOR UPDATE", task),
        (
            "SELECT project_id FROM project_loops WHERE project_id=$1 FOR UPDATE",
            project,
        ),
    ] {
        let mut competing = pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .execute(competing.as_mut())
            .await
            .unwrap();
        let denied = tokio::time::timeout(
            Duration::from_secs(3),
            send_json(
                &app,
                Method::POST,
                &url,
                session.mutation_headers(),
                Some(&body),
            ),
        )
        .await
        .expect("admission must not wait on a worker or supervisor while holding the project");
        competing.rollback().await.unwrap();
        assert_eq!(denied.status, 409, "{}", denied.text);
    }
    let before: (String, i64, Option<Uuid>, i64, i64) = sqlx::query_as(
        "SELECT state, revision, only_task_id,
         (SELECT count(*) FROM worker_commands WHERE project_id=$1 AND status='queued' AND payload='{}'::jsonb),
         (SELECT count(*) FROM audit_events WHERE project_id=$1 AND action='task.verify_existing')
         FROM project_loops WHERE project_id=$1",
    ).bind(project).fetch_one(pool).await.unwrap();
    assert_eq!(before, ("paused".to_owned(), 2, None, 2, 0));
    let resume = send_json(
        &app,
        Method::POST,
        &url,
        session.mutation_headers(),
        Some(&body),
    )
    .await;
    assert_eq!(resume.status, 200, "{}", resume.text);
    let after: (String, i64, Uuid, String, i64) = sqlx::query_as(
        "SELECT state, revision, only_task_id, (SELECT payload->>'verify_existing_sha' FROM worker_commands WHERE id=$2),
         (SELECT count(*) FROM budget_reservations WHERE id=$3 AND task_id=$4 AND status='active')
         FROM project_loops WHERE project_id=$1",
    ).bind(project).bind(command).bind(reservation).bind(task).fetch_one(pool).await.unwrap();
    assert_eq!(after, ("active".to_owned(), 3, task, "a".repeat(40), 1));
    let legacy = p3_04_support::seed_worker(pool, "legacy-restricted").await;
    let queue = QueueService::new(pool.clone());
    let claim = atrium_server::queue::ClaimContext {
        worker_id: legacy,
        allowed_project_ids: vec![project],
        supported_kinds: vec![atrium_server::queue::CommandKind::RunTask],
        available_slots: 1,
        now: OffsetDateTime::now_utc(),
    };
    assert!(queue.claim_next(&claim).await.unwrap().is_none());
    sqlx::query("UPDATE workers SET capability_tags=ARRAY['verify-existing-v1'] WHERE id=$1")
        .bind(legacy)
        .execute(pool)
        .await
        .unwrap();
    let claimed = queue.claim_next(&claim).await.unwrap().unwrap();
    assert_eq!(claimed.command.id, command);
    assert_eq!(
        claimed.command.payload["verify_existing_sha"],
        "a".repeat(40)
    );
    assert!(queue.claim_next(&claim).await.unwrap().is_none());
    let untouched: (String, i32, bool) = sqlx::query_as(
        "SELECT t.status, t.attempts_used, c.payload='{}'::jsonb FROM tasks t JOIN worker_commands c ON t.id=c.task_id WHERE t.id=$1"
    ).bind(other).fetch_one(pool).await.unwrap();
    assert_eq!(untouched, ("ready".to_owned(), 0, true));
}

#[tokio::test]
async fn verify_existing_pins_the_verify_command_and_target_across_claim() {
    let Some(db) = migrated_test_db_or_skip("adopt-project").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let queue = QueueService::new(pool.clone());
    for (slug, edited) in [
        (
            "adopt-verify-command",
            "UPDATE projects SET verify_command='git status' WHERE id=$1",
        ),
        (
            "adopt-target-branch",
            "UPDATE projects SET default_branch='staging' WHERE id=$1",
        ),
    ] {
        let (session, project, task, _, body) = paused_admission(&app, slug).await;
        let resume = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/loop/resume"),
            session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(resume.status, 200, "{}", resume.text);
        sqlx::query(sqlx::AssertSqlSafe(edited))
            .bind(project)
            .execute(pool)
            .await
            .unwrap();
        let worker_id = p3_04_support::seed_worker(pool, slug).await;
        sqlx::query("UPDATE workers SET capability_tags=ARRAY['verify-existing-v1'] WHERE id=$1")
            .bind(worker_id)
            .execute(pool)
            .await
            .unwrap();
        let claim = atrium_server::queue::ClaimContext {
            worker_id,
            allowed_project_ids: vec![project],
            supported_kinds: vec![atrium_server::queue::CommandKind::RunTask],
            available_slots: 1,
            now: OffsetDateTime::now_utc(),
        };
        assert!(queue.claim_next(&claim).await.unwrap().is_none(), "{slug}");
        let stored: (String, i32, String, i64, i64) = sqlx::query_as(
            "SELECT status,attempts_used,needs_attention_reason,
             (SELECT count(*) FROM runs WHERE task_id=$1),
             (SELECT count(*) FROM budget_reservations WHERE task_id=$1 AND status='active')
             FROM tasks WHERE id=$1",
        )
        .bind(task)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            stored,
            (
                "blocked".to_owned(),
                0,
                "verify_existing_changed".to_owned(),
                0,
                0
            )
        );
    }
}

#[tokio::test]
async fn verify_existing_uses_versioned_manager_authority_and_waits_for_the_reviewer() {
    let Some(db) = migrated_test_db_or_skip("adopt-authority").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (_, project, task, _, body) = paused_admission(&app, "adopt-authority").await;
    let owner: Uuid = sqlx::query_scalar("SELECT created_by FROM projects WHERE id=$1")
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
    let url = format!("/api/v1/projects/{project}/loop/resume");
    let scopes = [
        "project:write",
        "task:read",
        "task:write",
        "task:queue",
        "task:review",
    ];
    let pat = create_pat(pool, owner, &[project], &scopes, false, "verify-manager").await;
    let narrow = create_pat(
        pool,
        owner,
        &[project],
        &scopes[..4],
        false,
        "verify-narrow",
    )
    .await;
    let held = send_json(
        &app,
        Method::POST,
        &url,
        bearer_headers(&narrow),
        Some(&body),
    )
    .await;
    assert_eq!(held.status, 403, "{}", held.text);
    let update = async |role: &str| {
        sqlx::query("UPDATE project_memberships SET role=$3 WHERE project_id=$1 AND account_id=$2")
            .bind(project)
            .bind(owner)
            .bind(role)
            .execute(pool)
            .await
            .unwrap();
    };
    update("member").await;
    let denied = send_json(&app, Method::POST, &url, bearer_headers(&pat), Some(&body)).await;
    assert_eq!(denied.status, 403, "{}", denied.text);
    update("manager").await;
    let resumed = send_json(&app, Method::POST, &url, bearer_headers(&pat), Some(&body)).await;
    assert_eq!(resumed.status, 200, "{}", resumed.text);
    let stale = send_json(&app, Method::POST, &url, bearer_headers(&pat), Some(&body)).await;
    assert_eq!(stale.status, 409, "{}", stale.text);
    let worker_id = p3_04_support::seed_worker(pool, "adopt-models").await;
    let queue = QueueService::new(pool.clone());
    let claim = atrium_server::queue::ClaimContext {
        worker_id,
        allowed_project_ids: vec![project],
        supported_kinds: vec![atrium_server::queue::CommandKind::RunTask],
        available_slots: 1,
        now: OffsetDateTime::now_utc(),
    };
    let available = async |models: serde_json::Value| {
        sqlx::query("UPDATE workers SET capability_tags=ARRAY['verify-existing-v1'],capabilities=$2 WHERE id=$1")
            .bind(worker_id).bind(json!({"opencode":{"models":models}})).execute(pool).await.unwrap();
    };
    available(json!([S02_AGENT_MODEL, "other/expensive"])).await;
    assert!(queue.claim_next(&claim).await.unwrap().is_none());
    let pending: (String,i32,i64,i64,i64,i64) = sqlx::query_as(
        "SELECT status,attempts_used,
         (SELECT count(*) FROM runs WHERE task_id=$1),
         (SELECT count(*) FROM budget_reservations WHERE task_id=$1 AND status='active'),
         (SELECT count(*) FROM model_availability_pauses WHERE task_id=$1 AND role_key='reviewer' AND status='active'),
         (SELECT count(*) FROM spend_ledger WHERE task_id=$1) FROM tasks WHERE id=$1"
    ).bind(task).fetch_one(pool).await.unwrap();
    assert_eq!(pending, ("ready".to_owned(), 0, 0, 1, 1, 0));
    available(json!([S02_AGENT_MODEL, S02_REVIEWER_MODEL])).await;
    let claimed = queue.claim_next(&claim).await.unwrap().unwrap();
    assert_eq!(
        claimed.command.payload["verify_existing_sha"],
        "a".repeat(40)
    );
    let run = claimed.run.unwrap();
    assert_eq!(run.reviewer_model.as_deref(), Some(S02_REVIEWER_MODEL));
    assert!(run.escalation_model.is_none());
    let resolved: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM model_availability_pauses WHERE task_id=$1 AND status='resolved'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(resolved, 1);
}

#[tokio::test]
async fn verify_existing_edited_task_releases_only_its_unclaimed_run_estimate() {
    let Some(db) = migrated_test_db_or_skip("adopt-revision").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task_for_worker(pool, "adopt-revision").await;
    add_membership(pool, project, owner, "manager", owner).await;
    let session = login(&app, "adopt-revision@at-s02-e2e.test").await;
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task}/verify-existing"),
        session.mutation_headers(),
        Some(
            &json!({"expected_revision":1,"commit_sha":"b".repeat(40),"evidence_ref":"ticket:567"}),
        ),
    )
    .await;
    assert_eq!(response.status, 200, "{}", response.text);
    let separate = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO budget_reservations (id, project_id, task_id, reservation_key, cost_micros, tokens, created_at, updated_at)
         VALUES ($1, $2, $3, 'independent:review', 50, 20, now(), now())",
    ).bind(separate).bind(project).bind(task).execute(pool).await.unwrap();
    sqlx::query("UPDATE tasks SET title='New revision',revision=revision+1 WHERE id=$1")
        .bind(task)
        .execute(pool)
        .await
        .unwrap();
    let worker_id = p3_04_support::seed_worker(pool, "pin-edited").await;
    sqlx::query("UPDATE workers SET capability_tags=ARRAY['verify-existing-v1'] WHERE id=$1")
        .bind(worker_id)
        .execute(pool)
        .await
        .unwrap();
    let claim = atrium_server::queue::ClaimContext {
        worker_id,
        allowed_project_ids: vec![project],
        supported_kinds: vec![atrium_server::queue::CommandKind::RunTask],
        available_slots: 1,
        now: OffsetDateTime::now_utc(),
    };
    assert!(
        QueueService::new(pool.clone())
            .claim_next(&claim)
            .await
            .unwrap()
            .is_none()
    );
    let result: (String, i32, String, String, i64) = sqlx::query_as(
        "SELECT status, attempts_used, (SELECT status FROM worker_commands WHERE task_id=$1),
         (SELECT status FROM budget_reservations WHERE id=$2),
         (SELECT count(*) FROM budget_reservations WHERE task_id=$1 AND status='active' AND id<>$2)
         FROM tasks WHERE id=$1",
    )
    .bind(task)
    .bind(separate)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        result,
        (
            "blocked".to_owned(),
            0,
            "cancelled".to_owned(),
            "active".to_owned(),
            0
        )
    );
}

#[tokio::test]
async fn verify_existing_admission_guards_and_legacy_worker() {
    let Some(db) = migrated_test_db_or_skip("adopt-guards").await else {
        return;
    };
    let pool = db.pool();
    let version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(pool)
        .await
        .unwrap();
    eprintln!("verify-existing PostgreSQL: {version}");
    let app = TestApp::new(&db);
    let (owner, project, task) = seed_project_task_for_worker(pool, "adopt-guards").await;
    add_membership(pool, project, owner, "manager", owner).await;
    let session = login(&app, "adopt-guards@at-s02-e2e.test").await;
    let url = format!("/api/v1/tasks/{task}/verify-existing");
    let request =
        || async {
            let revision: i64 = sqlx::query_scalar("SELECT revision FROM tasks WHERE id=$1")
                .bind(task)
                .fetch_one(pool)
                .await
                .unwrap();
            send_json(&app,Method::POST,&url,session.mutation_headers(),Some(&json!({
            "expected_revision":revision,"commit_sha":"a".repeat(40),"evidence_ref":"ticket:123"
        }))).await
        };
    for (kind, status, role) in [
        ("audit", "ready", "programmer"),
        ("visual_task", "ready", "programmer"),
        ("implementation", "ready", "orchestrator"),
        ("implementation", "blocked", "programmer"),
    ] {
        sqlx::query("UPDATE tasks SET kind=$1,status=$2,role_key=$3 WHERE id=$4")
            .bind(kind)
            .bind(status)
            .bind(role)
            .bind(task)
            .execute(pool)
            .await
            .unwrap();
        let response = request().await;
        assert_eq!(response.status, 409, "{}", response.text);
    }
    sqlx::query("UPDATE tasks SET status='backlog',pending_approver_id=$2 WHERE id=$1")
        .bind(task)
        .bind(owner)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(request().await.status, 409);
    sqlx::query("UPDATE tasks SET pending_approver_id=NULL WHERE id=$1")
        .bind(task)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO project_loops(project_id,state) VALUES($1,'paused') ON CONFLICT(project_id) DO UPDATE SET state='paused'").bind(project).execute(pool).await.unwrap();
    assert_eq!(request().await.status, 409);
    sqlx::query("UPDATE project_loops SET state='active' WHERE project_id=$1")
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    let dep = seed_task(pool, project, "prerequisite").await;
    sqlx::query("UPDATE tasks SET parent_id=$1 WHERE id=$2")
        .bind(task)
        .bind(dep)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(request().await.status, 409);
    sqlx::query("UPDATE tasks SET parent_id=NULL WHERE id=$1")
        .bind(dep)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO task_dependencies(task_id,depends_on_task_id,project_id) VALUES($1,$2,$3)",
    )
    .bind(task)
    .bind(dep)
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(request().await.status, 409);
    sqlx::query("UPDATE tasks SET status='done' WHERE id=$1")
        .bind(dep)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE tasks SET attempts_used=max_attempts WHERE id=$1")
        .bind(task)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(request().await.status, 409);
    sqlx::query("UPDATE tasks SET attempts_used=0 WHERE id=$1")
        .bind(task)
        .execute(pool)
        .await
        .unwrap();
    for (cap, allowed) in [(1, false), (10_000, true)] {
        BudgetLimitService::new(pool.clone())
            .replace_limits(
                project,
                &ReplaceBudgetLimitsInput {
                    project_limit: BudgetLimit::new(Some(cap), None),
                    daily_limit: BudgetLimit::new(Some(10_000), None),
                    task_limits: Vec::new(),
                    expected_revision: None,
                    if_match: None,
                },
                OffsetDateTime::now_utc(),
                None,
                &BudgetActor::system(),
            )
            .await
            .unwrap();
        if !allowed {
            assert!(request().await.status.is_client_error());
            let count: i64 =
                sqlx::query_scalar("SELECT count(*) FROM worker_commands WHERE task_id=$1")
                    .bind(task)
                    .fetch_one(pool)
                    .await
                    .unwrap();
            assert_eq!(count, 0);
        }
    }
    let response = request().await;
    assert_eq!(response.status, 200, "{}", response.text);
    let worker_id = p3_04_support::seed_worker(pool, "legacy").await;
    let queue = QueueService::new(pool.clone());
    let claim = atrium_server::queue::ClaimContext {
        worker_id,
        allowed_project_ids: vec![project],
        supported_kinds: vec![atrium_server::queue::CommandKind::RunTask],
        available_slots: 1,
        now: OffsetDateTime::now_utc(),
    };
    assert!(queue.claim_next(&claim).await.unwrap().is_none());
    sqlx::query("UPDATE workers SET capability_tags=ARRAY['verify-existing-v1'] WHERE id=$1")
        .bind(worker_id)
        .execute(pool)
        .await
        .unwrap();
    let claimed = queue.claim_next(&claim).await.unwrap().unwrap();
    let settings = &claimed.command.payload["verification_settings"];
    assert!(settings.as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(request().await.status, 409);
    let changed = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}"),
        session.mutation_headers(),
        Some(&json!({"verify_command":"git status --porcelain"})),
    )
    .await;
    assert_eq!(changed.status, 409, "{}", changed.text);
    queue
        .recover_expired(claim.now + time::Duration::minutes(10))
        .await
        .unwrap();
    let (payload,revision,attempts):(serde_json::Value,i64,i32)=sqlx::query_as(
        "SELECT c.payload,t.revision,t.attempts_used FROM tasks t JOIN worker_commands c ON c.task_id=t.id WHERE t.id=$1 AND c.status='queued'"
    ).bind(task).fetch_one(pool).await.unwrap();
    assert_eq!(payload["verify_existing_sha"], "a".repeat(40));
    assert_eq!(&payload["verification_settings"], settings);
    assert_eq!(payload["inherited"], true);
    assert_eq!(payload["ready_revision"], revision);
    assert_eq!(attempts, 0);
}

#[derive(Default)]
struct QuotaProbe {
    replies: Mutex<Vec<(u16, [u8; 32])>>,
}

impl QuotaProbe {
    async fn forward(
        &self,
        request: axum::extract::Request,
        next: axum::middleware::Next,
        pool: &PgPool,
    ) -> axum::response::Response {
        use atrium_contracts::quota::{Edge, Report};
        use sha2::{Digest, Sha256};

        if !request.uri().path().ends_with("/quota") {
            return next.run(request).await;
        }
        let (parts, body) = request.into_parts();
        let bytes = axum::body::to_bytes(body, 8192).await.unwrap();
        let report: Report = serde_json::from_slice(&bytes).unwrap();
        let digest = Sha256::digest(&bytes).into();
        let request = axum::extract::Request::from_parts(parts, bytes.into());
        if report.edge != Edge::After {
            return next.run(request).await;
        }
        // A key-share lock permits the authentication timestamp update, but
        // conflicts with the final FOR UPDATE NOWAIT on the token. Exercise
        // the independent project grant check on the next delivery.
        let attempt = self.replies.lock().unwrap().len();
        let response = if attempt < 2 {
            let mut lock = pool.begin().await.unwrap();
            let sql = if attempt == 0 {
                "SELECT id FROM agent_tokens WHERE worker_id IS NOT NULL FOR KEY SHARE"
            } else {
                "SELECT project_id FROM agent_token_projects FOR UPDATE"
            };
            sqlx::query(sql).fetch_one(lock.as_mut()).await.unwrap();
            let response = next.run(request).await;
            let edges: Vec<bool> =
                sqlx::query_scalar("SELECT after_phase FROM subscription_quota WHERE run_id=$1")
                    .bind(report.run_id)
                    .fetch_all(lock.as_mut())
                    .await
                    .unwrap();
            lock.commit().await.unwrap();
            assert_eq!(edges, [false], "a busy grant must roll back the insert");
            response
        } else {
            next.run(request).await
        };
        self.replies
            .lock()
            .unwrap()
            .push((response.status().as_u16(), digest));
        response
    }

    fn assert_replayed(&self) {
        let replies = self.replies.lock().unwrap();
        let statuses: Vec<_> = replies.iter().map(|(status, _)| *status).collect();
        assert!(
            statuses.starts_with(&[409, 409]),
            "quota replies: {statuses:?}"
        );
        assert_eq!(statuses.last(), Some(&200), "{statuses:?}");
        assert!(statuses[..statuses.len() - 1].iter().all(|s| *s == 409));
        assert!(replies.iter().all(|(_, hash)| *hash == replies[0].1));
    }
}

async fn exercise(slug: &str) {
    let Some(db) = migrated_test_db_or_skip(slug).await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task_for_worker(pool, slug).await;
    add_membership(pool, project, owner, "manager", owner).await;
    let session = login(&app, &format!("{slug}@at-s02-e2e.test")).await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let fixture = WorkerFixture::new(project, &token);
    let repo = fixture.repo_root.join(project.to_string());
    let git =
        |args: &[&str]| run_fixture_git(&repo, args, &fixture.root.join("h"), &fixture.tmp_root);
    let branch = format!("atrium/task-{task}");
    git(&["checkout", "-b", &branch]);
    fs::write(repo.join("implementation.txt"), "existing\n").unwrap();
    git(&["add", "implementation.txt"]);
    if slug == "adopt-missing-model" {
        // 300 KiB of changed-file metadata, within the Git query cap but too
        // large for the result envelope. Keep individual components short.
        let nested = repo
            .join("large")
            .join("節".repeat(64))
            .join("項".repeat(64));
        fs::create_dir_all(&nested).unwrap();
        for i in 0..800 {
            fs::write(nested.join(format!("{i:04}.txt")), "x\n").unwrap();
        }
        git(&["add", "large"]);
    }
    git(&["commit", "-m", "Existing implementation"]);
    let sha = fs::read_to_string(repo.join(".git/refs/heads").join(&branch))
        .unwrap()
        .trim()
        .to_owned();
    git(&["checkout", "dev"]);
    let url = format!("/api/v1/tasks/{task}/verify-existing");
    let revision: i64 = sqlx::query_scalar("SELECT revision::bigint FROM tasks WHERE id=$1")
        .bind(task)
        .fetch_one(pool)
        .await
        .unwrap();
    let body = json!({"expected_revision":revision,"commit_sha":sha,"evidence_ref":"ticket:123"});
    if slug == "adopt-verify" {
        sqlx::query(
            "UPDATE projects SET verify_command='git ls-files --error-unmatch missing.txt' WHERE id=$1",
        )
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    }
    let pat = create_pat(pool, owner, &[project], &["task:queue"], false, "narrow").await;
    for headers in [
        session.read_headers(),
        bearer_headers(&pat),
        bearer_headers(&token),
    ] {
        let response = send_json(&app, Method::POST, &url, headers, Some(&body)).await;
        assert!(
            matches!(response.status.as_u16(), 401 | 403),
            "{}",
            response.text
        );
    }
    if slug == "adopt-resume" {
        let pause = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/loop/pause"),
            session.mutation_headers(),
            Some(&json!({"expected_revision":1})),
        )
        .await;
        assert_eq!(pause.status, 200, "{}", pause.text);
        seed_task(pool, project, "No unrelated work").await;
        sqlx::query("UPDATE projects SET review_policy='full_autonomy', verify_command='git ls-files --error-unmatch implementation.txt' WHERE id=$1")
            .bind(project).execute(pool).await.unwrap();
        let queued = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/tasks/{task}/queue"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(queued.status, 200, "{}", queued.text);
    }
    if slug == "adopt-ok" {
        sqlx::query("UPDATE projects SET review_policy='full_autonomy', verify_command='git ls-files --error-unmatch implementation.txt' WHERE id=$1")
            .bind(project).execute(pool).await.unwrap();
        let scopes = ["project:write", "task:write", "task:queue", "task:review"];
        for (index, scope) in scopes.iter().enumerate() {
            let subset: Vec<_> = scopes.iter().copied().filter(|s| s != scope).collect();
            let token = create_pat(
                pool,
                owner,
                &[project],
                &subset,
                false,
                &format!("missing-{index}"),
            )
            .await;
            let denied = send_json(
                &app,
                Method::POST,
                &url,
                bearer_headers(&token),
                Some(&body),
            )
            .await;
            assert_eq!(denied.status, 403, "{}", denied.text);
        }
        let readonly = create_pat(pool, owner, &[project], &scopes, true, "read-only").await;
        let denied = send_json(
            &app,
            Method::POST,
            &url,
            bearer_headers(&readonly),
            Some(&body),
        )
        .await;
        assert_eq!(denied.status, 403, "{}", denied.text);
        let other = seed_project(pool, "other-adopt", owner).await;
        let unrelated = create_pat(pool, owner, &[other], &scopes, false, "other").await;
        let denied = send_json(
            &app,
            Method::POST,
            &url,
            bearer_headers(&unrelated),
            Some(&body),
        )
        .await;
        assert_eq!(denied.status, 404, "{}", denied.text);
        for (field, invalid) in [
            ("commit_sha", json!("dev")),
            ("commit_sha", json!(format!("{sha} "))),
            ("commit_sha", json!("0".repeat(40))),
            ("verify_command", json!("arbitrary")),
            ("branch", json!("other")),
            ("evidence_ref", json!("https://example.test/?secret=foo")),
            ("expected_revision", json!(revision + 1)),
        ] {
            let mut bad = body.clone();
            bad[field] = invalid;
            let response = send_json(
                &app,
                Method::POST,
                &url,
                session.mutation_headers(),
                Some(&bad),
            )
            .await;
            assert!(response.status.is_client_error(), "{}", response.text);
        }
        for field in ["expected_revision", "commit_sha", "evidence_ref"] {
            let mut bad = body.clone();
            bad.as_object_mut().unwrap().remove(field);
            let denied = send_json(
                &app,
                Method::POST,
                &url,
                session.mutation_headers(),
                Some(&bad),
            )
            .await;
            assert!(denied.status.is_client_error());
        }
        let member = seed_account(pool, "member@adopt.test", "member").await;
        add_membership(pool, project, member, "member", owner).await;
        let unprivileged = login(&app, "member@adopt.test").await;
        let response = send_json(
            &app,
            Method::POST,
            &url,
            unprivileged.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(response.status, 403);
        let queued = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/tasks/{task}/queue"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(queued.status, 200, "{}", queued.text);
    }
    let quota_probe = Arc::new(QuotaProbe::default());
    let mut router = app.router.clone();
    if slug == "adopt-quota" {
        let probe = quota_probe.clone();
        let db_pool = pool.clone();
        router = router.layer(axum::middleware::from_fn(move |request, next| {
            let probe = probe.clone();
            let db_pool = db_pool.clone();
            async move { probe.forward(request, next, &db_pool).await }
        }));
    }
    let server = LiveServer::spawn(router).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut previous = None;
    if slug == "adopt-resume" {
        let response = client
            .post(format!(
                "{}/api/v1/projects/{project}/loop/resume",
                server.url
            ))
            .headers(session.mutation_headers())
            .json(&json!({
                "expected_revision":2, "only_task_id":task,
                "deadline_at":p3_04_support::wire_timestamp_from_now(1800),
                "verify_existing":body,
            }))
            .send()
            .await
            .unwrap();
        let status = response.status();
        let result = response.json::<serde_json::Value>().await.unwrap();
        assert_eq!(status, 200, "{result}");
        assert_eq!(result["only_task_id"], task.to_string());
        assert_eq!(result["state"], "active");
    }
    for replay in [false, true] {
        let response = client
            .post(format!("{}{url}", server.url))
            .headers(session.mutation_headers())
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = response.status();
        let result = response.json::<serde_json::Value>().await.unwrap();
        assert_eq!(status, 200, "{result}");
        assert_eq!(result["replayed"], replay || slug == "adopt-resume");
        let id = Uuid::parse_str(result["command_id"].as_str().unwrap()).unwrap();
        if let Some(first) = previous.replace(id) {
            assert_eq!(first, id);
        }
    }
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id=$1 AND action='task.verify_existing'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(audits, 1);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands WHERE task_id=$1")
        .bind(task)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    if slug == "adopt-wrong" {
        git(&["branch", "-f", &branch, "dev"]);
    }
    if slug == "adopt-stale" {
        git(&["commit", "--allow-empty", "-m", "advance default"]);
    }
    if slug == "adopt-dirty" {
        git(&["checkout", &branch]);
        fs::write(repo.join("scratch.txt"), "do not touch").unwrap();
    }
    let decision = if slug == "adopt-review" {
        json!({"verdict":"reject","summary":"Not correct.","findings":[],"feedback":"Missing a test."}).to_string()
    } else {
        approve_json()
    };
    let mut script = s02_reviewer_script(decision).with_usage(10, 4, 17);
    if slug == "adopt-edit" {
        script = script.with_file_edit("implementation.txt", "reviewer mutation\n");
    }
    if slug == "adopt-missing-model" {
        script = script.with_available_models(["other/expensive"]);
    }
    let fake = Arc::new(FakeRuntime::with_scripts(vec![script]));
    let runtime = WorkerRuntime::new(
        fixture.config_with_lease_ttl(&server.url, "15000"),
        Arc::new(AtriumExecutor::with_runtime(fake.clone())),
    )
    .unwrap();
    let stop = Cancellation::new();
    let shutdown = stop.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(shutdown).await });
    if !matches!(
        slug,
        "adopt-ok"
            | "adopt-swap"
            | "adopt-quota"
            | "adopt-resume"
            | "adopt-check"
            | "adopt-postcheck"
            | "adopt-advanced"
            | "adopt-recovery"
    ) {
        wait_status(pool, task, "blocked").await;
        stop.cancel(CommandCancelReason::Shutdown);
        worker.await.unwrap().unwrap();
        assert_eq!(
            fake.recorded().sessions.len(),
            usize::from(matches!(slug, "adopt-review" | "adopt-edit"))
        );
        let rows: Vec<(String, serde_json::Value)> =
            sqlx::query_as("SELECT status,result FROM worker_commands WHERE task_id=$1")
                .bind(task)
                .fetch_all(pool)
                .await
                .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "failed");
        let held: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM budget_reservations WHERE task_id=$1 AND status='active'",
        )
        .bind(task)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(held, 0);
        if slug == "adopt-review" {
            assert_eq!(rows[0].1["result"]["reviewer"]["verdict"], "reject");
        }
        if slug == "adopt-verify" {
            assert_eq!(rows[0].1["result"]["verify"]["exit_code"], 1);
        }
        if slug == "adopt-missing-model" {
            assert_eq!(rows[0].1["result"]["verify"]["exit_code"], 0);
            let result = &rows[0].1["result"];
            assert!(result["changed_files"].as_array().unwrap().len() < 801);
            assert_eq!(
                result["failure"]["diagnostics"]["model_session_started"],
                false
            );
            assert_eq!(
                rows[0].1["result"]["failure"]["reason"],
                "reviewer_config_failed"
            );
            assert!(fake.recorded().prompts.is_empty());
        }
        let expected = if matches!(slug, "adopt-review" | "adopt-edit") {
            vec![("reviewer_usage".to_owned(), 17, 10, 4, true, true)]
        } else {
            Vec::new()
        };
        assert_eq!(ledger_rows(pool, project).await, expected);
        if slug == "adopt-dirty" {
            assert_eq!(
                fs::read_to_string(repo.join("scratch.txt")).unwrap(),
                "do not touch"
            );
        }
        return;
    }
    wait_status(pool, task, "review").await;
    let (run,head,result): (Uuid,String,serde_json::Value) = sqlx::query_as(
        "SELECT r.id,r.head_commit,c.result FROM runs r JOIN worker_commands c ON c.run_id=r.id WHERE r.task_id=$1 AND r.status='waiting_for_approval'"
    ).bind(task).fetch_one(pool).await.unwrap();
    assert_eq!(sha, head);
    assert_eq!(result["result"]["verify"]["exit_code"], 0);
    assert_eq!(result["result"]["reviewer"]["verdict"], "approve");
    assert_eq!(fake.recorded().sessions.len(), 1);
    assert_eq!(
        fake.recorded().sessions[0].model.as_deref(),
        Some(S02_REVIEWER_MODEL)
    );
    assert!(result["result"]["agent"]["session_id"].is_null());
    assert!(result["result"]["agent"]["stats"]["ai_usage"]["agent"].is_null());
    let quota: Vec<(bool,bool,String)> = sqlx::query_as(
        "SELECT after_phase,orchestration,model FROM subscription_quota WHERE run_id=$1 ORDER BY after_phase"
    ).bind(run).fetch_all(pool).await.unwrap();
    if slug == "adopt-quota" {
        quota_probe.assert_replayed();
    }
    assert_eq!(
        quota,
        [
            (false, false, S02_REVIEWER_MODEL.into()),
            (true, false, S02_REVIEWER_MODEL.into())
        ]
    );
    if slug == "adopt-check" {
        sqlx::query("UPDATE projects SET verify_command='git status' WHERE id=$1")
            .bind(project)
            .execute(pool)
            .await
            .unwrap();
        let denied = client
            .post(format!("{}/api/v1/runs/{run}/review", server.url))
            .headers(session.mutation_headers())
            .json(&json!({"decision":"approve"}))
            .send()
            .await
            .unwrap();
        assert_eq!(denied.status(), 409, "{}", denied.text().await.unwrap());
        let saved: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM review_decisions WHERE run_id=$1 AND source='human'),
             (SELECT count(*) FROM worker_commands WHERE run_id=$1 AND kind='merge_run')",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(saved, (0, 0));
        stop.cancel(CommandCancelReason::Shutdown);
        worker.await.unwrap().unwrap();
        return;
    }
    if matches!(
        slug,
        "adopt-swap" | "adopt-postcheck" | "adopt-advanced" | "adopt-recovery"
    ) {
        sqlx::query("UPDATE project_loops SET state='paused' WHERE project_id=$1")
            .bind(project)
            .execute(pool)
            .await
            .unwrap();
    }
    let response = client
        .post(format!("{}/api/v1/runs/{run}/review", server.url))
        .headers(session.mutation_headers())
        .json(&json!({"decision":"approve"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "{}", response.text().await.unwrap());
    if matches!(slug, "adopt-postcheck" | "adopt-recovery") {
        stop.cancel(CommandCancelReason::Shutdown);
        worker.await.unwrap().unwrap();
        if slug == "adopt-postcheck" {
            sqlx::query("UPDATE projects SET verify_command='git status' WHERE id=$1")
                .bind(project)
                .execute(pool)
                .await
                .unwrap();
        }
        sqlx::query("UPDATE project_loops SET state='active' WHERE project_id=$1")
            .bind(project)
            .execute(pool)
            .await
            .unwrap();
        let worker_id = p3_04_support::seed_worker(pool, "pin-edited-after-approval").await;
        let claim = atrium_server::queue::ClaimContext {
            worker_id,
            allowed_project_ids: vec![project],
            supported_kinds: vec![atrium_server::queue::CommandKind::MergeRun],
            available_slots: 1,
            now: OffsetDateTime::now_utc(),
        };
        let queue = QueueService::new(pool.clone());
        assert!(
            queue.claim_next(&claim).await.unwrap().is_none(),
            "legacy worker received pinned merge"
        );
        sqlx::query("UPDATE workers SET capability_tags=ARRAY['verify-existing-v1'] WHERE id=$1")
            .bind(worker_id)
            .execute(pool)
            .await
            .unwrap();
        if slug == "adopt-recovery" {
            let first = queue.claim_next(&claim).await.unwrap().unwrap();
            for body in [
                json!({"verify_command":"git status"}),
                json!({"default_branch":"staging"}),
            ] {
                let changed = client
                    .patch(format!("{}/api/v1/projects/{project}", server.url))
                    .headers(session.mutation_headers())
                    .json(&body)
                    .send()
                    .await
                    .unwrap();
                assert_eq!(changed.status(), 409, "{}", changed.text().await.unwrap());
            }
            let saved:(String,String,String) = sqlx::query_as(
                "SELECT p.default_branch, p.verify_command, d.policy_snapshot->>'verification_settings'
                 FROM projects p JOIN tasks t ON t.project_id=p.id JOIN review_decisions d ON d.task_id=t.id
                 WHERE d.run_id=$1 AND d.source='human'"
            ).bind(run).fetch_one(pool).await.unwrap();
            assert_eq!(saved.0, "dev");
            assert_ne!(saved.1, "git status");
            assert_eq!(first.command.payload["verification_settings"], saved.2);
            let now = claim.now + time::Duration::minutes(10);
            queue.recover_expired(now).await.unwrap();
            let takeover = atrium_server::queue::ClaimContext { now, ..claim };
            assert!(
                queue.claim_next(&takeover).await.unwrap().is_none(),
                "recovery must not revive an offline worker"
            );
            support::idle_heartbeat(&queue, worker_id, now).await;
            let retry = queue.claim_next(&takeover).await.unwrap().unwrap();
            assert_ne!(retry.command.id, first.command.id);
            assert_eq!(retry.command.run_id, Some(run));
            assert_eq!(retry.command.payload, first.command.payload);
            // After a lost lease an old backup can contain a different
            // verification setting. Invalidating the pin does not tell us
            // whether the previous worker already moved the branch.
            let expired = retry.lease_expires_at;
            let report = queue.recover_expired(expired).await.unwrap();
            assert!(report.recovered_commands[0].new_command_id.is_some());
            sqlx::query("UPDATE projects SET verify_command='git status' WHERE id=$1")
                .bind(project)
                .execute(pool)
                .await
                .unwrap();
            support::idle_heartbeat(&queue, worker_id, expired).await;
            let after_restore = atrium_server::queue::ClaimContext {
                now: expired,
                ..takeover
            };
            assert!(queue.claim_next(&after_restore).await.unwrap().is_none());
            let reconciled: bool = sqlx::query_scalar(
                "SELECT t.status='blocked' AND t.needs_attention_reason='merge_reconciliation_required'
                    AND r.status='failed' AND r.merge_commit IS NULL AND r.head_commit=$2
                    AND r.verify_exit_code=0 AND t.infra_attempts=2
                    AND (SELECT count(*) FROM review_decisions WHERE run_id=r.id AND source='human' AND verdict='approve')=1
                    AND EXISTS(SELECT FROM events WHERE run_id=r.id AND payload->>'event_type'='merge.failed'
                        AND payload->>'attention_reason'=t.needs_attention_reason)
                    AND NOT EXISTS(SELECT FROM worker_commands WHERE run_id=r.id AND status IN ('queued','claimed','running'))
                 FROM runs r JOIN tasks t ON t.id=r.task_id WHERE r.id=$1",
            ).bind(run).bind(&sha).fetch_one(pool).await.unwrap();
            assert!(
                reconciled,
                "A previous merge lease requires a branch check after a settings change"
            );
            assert!(!repo.join("implementation.txt").exists());
            return;
        }
        assert!(
            QueueService::new(pool.clone())
                .claim_next(&claim)
                .await
                .unwrap()
                .is_none()
        );
        let saved: (String, String, String, String, i64) = sqlx::query_as(
            "SELECT t.status,t.needs_attention_reason,r.status,c.status,
             (SELECT count(*) FROM review_decisions WHERE run_id=$1 AND source='human')
             FROM runs r JOIN tasks t ON r.task_id=t.id JOIN worker_commands c ON c.run_id=r.id
             WHERE r.id=$1 AND c.kind='merge_run'",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            saved,
            (
                "blocked".into(),
                "verify_existing_changed".into(),
                "failed".into(),
                "cancelled".into(),
                1
            )
        );
        assert!(!repo.join("implementation.txt").exists());
        return;
    }
    if matches!(slug, "adopt-swap" | "adopt-advanced") {
        let approved:String=sqlx::query_scalar("SELECT policy_snapshot->>'approved_head' FROM review_decisions WHERE run_id=$1 AND source='human'")
            .bind(run).fetch_one(pool).await.unwrap();
        assert_eq!(approved, sha);
        if slug == "adopt-swap" {
            git(&["checkout", &branch]);
            fs::write(repo.join("implementation.txt"), "unreviewed\n").unwrap();
            git(&["commit", "-am", "unreviewed follow-up"]);
            git(&["checkout", "dev"]);
        } else {
            fs::write(repo.join("independent.txt"), "other work\n").unwrap();
            git(&["add", "independent.txt"]);
            git(&["commit", "-m", "unrelated change after verification"]);
        }
        let before = fs::read(repo.join(".git/refs/heads/dev")).unwrap();
        sqlx::query("UPDATE project_loops SET state='active' WHERE project_id=$1")
            .bind(project)
            .execute(pool)
            .await
            .unwrap();
        wait_status(pool, task, "blocked").await;
        assert!(!repo.join("implementation.txt").exists());
        assert_eq!(fs::read(repo.join(".git/refs/heads/dev")).unwrap(), before);
        stop.cancel(CommandCancelReason::Shutdown);
        worker.await.unwrap().unwrap();
        return;
    }
    wait_status(pool, task, "blocked").await;
    let merged: (String,String,String) = sqlx::query_as(
        "SELECT r.status,r.merge_commit,d.policy_snapshot->>'approved_head' FROM runs r JOIN review_decisions d ON d.run_id=r.id AND d.source='human' WHERE r.id=$1"
    ).bind(run).fetch_one(pool).await.unwrap();
    assert_eq!(merged.0, "succeeded");
    assert_eq!(merged.2, sha);
    git(&["merge-base", "--is-ancestor", &merged.1, "dev"]);
    assert_eq!(
        ledger_rows(pool, project).await,
        vec![("reviewer_usage".to_owned(), 17, 10, 4, true, true)]
    );
    git(&["merge-base", "--is-ancestor", &sha, "dev"]);
    let actual = fs::read_to_string(repo.join("implementation.txt")).unwrap();
    assert_eq!(actual, "existing\n");
    let attested: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM review_decisions d JOIN runs r ON r.id=d.run_id
         WHERE d.task_id=$1 AND d.source='reviewer_agent' AND d.verdict='approve'
         AND d.policy_snapshot->'independent_review'='true'::jsonb
         AND d.policy_snapshot->>'approved_head'=r.head_commit
         AND d.policy_snapshot->>'approved_base'=r.base_commit)",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        attested,
        "adopted head must retain its separate reviewer approval"
    );
    accept_checked_merge(&app, project, task, &merged.1, &actual).await;
    if slug == "adopt-resume" {
        SupervisorService::new(pool.clone())
            .tick(OffsetDateTime::now_utc())
            .await
            .unwrap();
        let after: (String, Uuid, i64, i32) = sqlx::query_as(
            "SELECT l.state, l.only_task_id, (SELECT count(*) FROM worker_commands WHERE project_id=$1 AND task_id<>$2),
             t.attempts_used FROM project_loops l JOIN tasks t ON t.project_id=l.project_id WHERE l.project_id=$1 AND t.id<>$2"
        ).bind(project).bind(task).fetch_one(pool).await.unwrap();
        assert_eq!(after, ("paused".to_owned(), task, 0, 0));
    }
    stop.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
}
