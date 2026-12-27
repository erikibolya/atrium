//! A linked generation shares capacity with the task but has a separate queue.
use super::*;
use atrium_server::budgets::TaskBudgetLimitRecord;

/// A price change can reconcile pending studies and reservations. Even an
/// old command reporting late usage must wait before taking the current job.
pub(super) async fn during_price_edit<T>(
    pool: &PgPool,
    job: Uuid,
    action: impl std::future::Future<Output = T>,
) -> T {
    let mut edit = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM projects WHERE id=(SELECT project_id FROM design_generation_jobs WHERE id=$1) FOR SHARE")
        .bind(job).fetch_one(edit.as_mut()).await.unwrap();
    tokio::pin!(action);
    tokio::select! {
        _=&mut action => panic!("design settlement did not serialize with project pricing"),
        ()=wait_for_lock_wait(pool,"FROM projects",Some(false),"design settlement project lock") => {}
    }
    sqlx::query("SELECT id FROM design_generation_jobs WHERE id=$1 FOR UPDATE NOWAIT")
        .bind(job)
        .fetch_one(edit.as_mut())
        .await
        .expect("settlement locked generation before project");
    sqlx::query("SELECT id FROM design_studies WHERE id=(SELECT study_id FROM design_generation_jobs WHERE id=$1) FOR UPDATE NOWAIT")
        .bind(job).fetch_one(edit.as_mut()).await.expect("settlement locked study before project");
    sqlx::query(
        "SELECT id FROM budget_reservations WHERE design_generation_job_id=$1 FOR UPDATE NOWAIT",
    )
    .bind(job)
    .fetch_one(edit.as_mut())
    .await
    .expect("settlement locked budget before project");
    edit.commit().await.unwrap();
    action.await
}

async fn link_study(app: &TestApp, project: Uuid, study: Uuid) -> Uuid {
    let task = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, role_key, status)
                 VALUES ($1,$2,'Linked preview','programmer','backlog')",
    )
    .bind(task)
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE design_studies SET task_id=$1 WHERE id=$2")
        .bind(task)
        .bind(study)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE design_generation_jobs SET task_id=$1 WHERE study_id=$2")
        .bind(task)
        .bind(study)
        .execute(&app.pool)
        .await
        .unwrap();
    task
}

async fn assert_unstarted(app: &TestApp, study: Uuid) {
    let untouched: bool = sqlx::query_scalar(
        "SELECT t.status='backlog' AND t.attempts_used=0 AND j.state='queued'
             AND j.command_id IS NULL AND j.attempt=0 AND j.task_attempts=0 AND j.infrastructure_attempts=0
             AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
             AND NOT EXISTS(SELECT FROM budget_waits WHERE task_id=t.id)
             AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status<>'cancelled')
         FROM design_generation_jobs j JOIN tasks t ON t.id=j.task_id WHERE j.study_id=$1",
    ).bind(study).fetch_one(&app.pool).await.unwrap();
    assert!(untouched);
}

#[tokio::test]
async fn linked_generation_reports_the_task_limit_and_rechecks_it_at_claim() {
    let Some(db) = migrated_test_db_or_skip("design_linked_limit").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    configure_priced_design_budget(&app.pool, project).await;
    let created = create_study(
        &app,
        &member,
        project,
        "Task budget",
        Some("Allow one preview."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = serde_json::from_value(created.body["id"].clone()).unwrap();
    let task = link_study(&app, project, study).await;
    let set_limit = async |tokens| {
        BudgetLimitService::new(app.pool.clone())
            .replace_limits(
                project,
                &ReplaceBudgetLimitsInput {
                    project_limit: BudgetLimit::new(Some(120), None),
                    daily_limit: BudgetLimit::new(Some(120), None),
                    task_limits: vec![TaskBudgetLimitRecord {
                        task_id: task,
                        limit: BudgetLimit::new(None, Some(tokens)),
                    }],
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
    let diagnostic = async || {
        let response = send_json(
            &app,
            Method::GET,
            &study_child_url(project, study, "/generations"),
            member.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["items"][0]["metadata"]["availability"]["generation"].clone()
    };
    set_limit(59).await;
    tick(&app).await;
    assert_eq!(diagnostic().await, "task_budget_exhausted");
    assert_unstarted(&app, study).await;
    set_limit(60).await;
    assert_eq!(diagnostic().await, "awaiting_claim");
    tick(&app).await;
    assert_eq!(diagnostic().await, "awaiting_claim");
    assert_eq!(
        assert_single_active_capacity(&app.pool, project, 60)
            .await
            .2,
        Some(task)
    );
    set_limit(59).await;
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(diagnostic().await, "task_budget_exhausted");
    assert_unstarted(&app, study).await;
    set_limit(60).await;
    tick(&app).await;
    let (status, body, text) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(body["command"]["task_id"], json!(task));
    assert_eq!(
        assert_single_active_capacity(&app.pool, project, 60)
            .await
            .2,
        Some(task)
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_busy_linked_task_defers_only_its_preview() {
    let Some(db) = migrated_test_db_or_skip("design_linked_busy").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    configure_priced_design_budget(&app.pool, project).await;
    let held = create_study(
        &app,
        &member,
        project,
        "Moving team",
        Some("Wait for the final model."),
    )
    .await;
    let study = serde_json::from_value(held.body["id"].clone()).unwrap();
    let task = link_study(&app, project, study).await;
    let free = create_study(
        &app,
        &member,
        project,
        "Independent",
        Some("Start right away."),
    )
    .await;
    assert_eq!(free.status, StatusCode::OK, "{}", free.text);
    let mut moving = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE")
        .bind(task)
        .fetch_one(moving.as_mut())
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(3), tick(&app))
        .await
        .expect("a linked task edit stalled the entire supervisor");
    assert_unstarted(&app, study).await;
    let (status, body, text) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(body["command"]["payload"]["study_id"], free.body["id"]);
    moving.commit().await.unwrap();
    tick(&app).await;
    let admitted: bool = sqlx::query_scalar(
        "SELECT c.status='queued' AND c.attempt=0 AND b.status='active' AND b.cost_micros=60
         FROM design_generation_jobs j JOIN worker_commands c ON c.id=j.command_id
         JOIN budget_reservations b ON b.design_generation_job_id=j.id WHERE j.study_id=$1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(admitted);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_claim_skips_a_busy_linked_task_without_losing_its_reservation() {
    let Some(db) = migrated_test_db_or_skip("design_claim_busy").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    configure_priced_design_budget(&app.pool, project).await;
    let held = create_study(&app, &member, project, "Moving", Some("Wait for the move.")).await;
    let study = serde_json::from_value(held.body["id"].clone()).unwrap();
    let task = link_study(&app, project, study).await;
    let free = create_study(
        &app,
        &member,
        project,
        "Independent",
        Some("Start right away."),
    )
    .await;
    tick(&app).await;
    sqlx::query("UPDATE worker_commands SET priority=999999 WHERE task_id=$1")
        .bind(task)
        .execute(&app.pool)
        .await
        .unwrap();
    let mut moving = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE")
        .bind(task)
        .fetch_one(moving.as_mut())
        .await
        .unwrap();
    let (status, body, text) = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        claim_generation(&app, &token, worker),
    )
    .await
    .expect("claim waited for a task already locked for editing");
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(body["command"]["payload"]["study_id"], free.body["id"]);
    let waiting: bool = sqlx::query_scalar(
        "SELECT c.status='queued' AND c.attempt=0 AND c.claimed_at IS NULL
          AND j.state='queued' AND j.attempt=0 AND b.status='active' AND b.cost_micros=60
         FROM design_generation_jobs j JOIN worker_commands c ON c.id=j.command_id
         JOIN budget_reservations b ON b.design_generation_job_id=j.id WHERE j.study_id=$1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(waiting);
    moving.commit().await.unwrap();
    let second = create_agent_token(
        &app.pool,
        manager,
        project,
        &["worker:register", "worker:claim"],
    )
    .await;
    let id =
        register_worker_with_kinds(&app, &second, "second-preview", &["design.generate"]).await;
    let (status, body, text) = claim_generation(&app, &second, id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(body["command"]["task_id"], json!(task));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_generation_claim_cannot_revive_a_hold_that_expired_while_waiting() {
    let Some(db) = migrated_test_db_or_skip("delayed_design_hold").await else {
        return;
    };
    let fixture = seed_design_budget_race_fixture(&db, "Delayed reservation").await;
    let pool = &fixture.app.pool;
    let expires = fixture.base + Duration::seconds(5);
    set_active_design_reservation_expiry(&fixture.app, fixture.job, expires).await;
    let mut edit = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM budget_reservations WHERE design_generation_job_id=$1 FOR UPDATE")
        .bind(fixture.job)
        .fetch_one(edit.as_mut())
        .await
        .unwrap();
    let pending = claim_generation(&fixture.app, &fixture.token, fixture.worker_id);
    tokio::pin!(pending);
    tokio::select! {
        _=&mut pending => panic!("worker skipped the reservation lock"),
        ()=wait_for_lock_wait(pool,"FROM budget_reservations",Some(false),"generation hold") => {}
    }
    fixture.clock.set(expires + Duration::seconds(1));
    edit.rollback().await.unwrap();
    assert_eq!(
        pending.await.0,
        StatusCode::NO_CONTENT,
        "worker renewed a lapsed hold"
    );
    assert_eq!(
        claim_generation(&fixture.app, &fixture.token, fixture.worker_id)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let closed: bool = sqlx::query_scalar(
        "SELECT c.attempt=0 AND c.status='cancelled' AND b.status='released'
          AND b.released_reason='expired' AND b.expires_at=$2 AND j.attempt=0 AND j.state='queued'
          FROM worker_commands c JOIN budget_reservations b ON b.project_id=c.project_id
          JOIN design_generation_jobs j ON j.id=b.design_generation_job_id WHERE c.id=$1",
    )
    .bind(fixture.command_id)
    .bind(expires)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(closed);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn running_generation_requires_the_issued_attempt_for_events_renewal_and_uploads() {
    let Some(db) = migrated_test_db_or_skip("live_design_attempt").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let (_, _, command) =
        start_claimed_design_generation(&app, &member, project, "Running", &token, worker).await;
    p406::check_attempt_binding(&app, &token, worker, &command).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn late_generation_usage_requires_the_original_attempt_and_reservation() {
    check_late_generation_usage(false).await;
}

#[tokio::test]
async fn late_generation_usage_survives_a_stale_command_pointer_on_the_running_retry() {
    check_late_generation_usage(true).await;
}

async fn check_late_generation_usage(stale_pointer: bool) {
    let Some(db) = migrated_test_db_or_skip("late_design_attempt").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let (study, job, original) =
        start_claimed_design_generation(&app, &member, project, "Late", &token, worker).await;
    let id: Uuid = serde_json::from_value(original["command_id"].clone()).unwrap();
    let key = original["idempotency_key"].as_str().unwrap();
    sqlx::query(
        "UPDATE worker_commands SET lease_expires_at=now()-interval '1 minute' WHERE id=$1",
    )
    .bind(id)
    .execute(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    tick(&app).await;
    let (code, body, text) = claim_generation(&app, &token, worker).await;
    assert_eq!(code, StatusCode::OK, "{text}");
    assert_eq!(body["command"]["attempt"], 2);
    let active: Uuid = serde_json::from_value(body["command"]["command_id"].clone()).unwrap();
    if stale_pointer {
        sqlx::query("UPDATE design_generation_jobs SET command_id=$2 WHERE id=$1")
            .bind(job)
            .bind(id)
            .execute(&app.pool)
            .await
            .unwrap();
    }
    let unrelated = create_study(
        &app,
        &member,
        project,
        "Unrelated",
        Some("Independent study"),
    )
    .await;
    let other: Uuid = serde_json::from_value(unrelated.body["generation_job_id"].clone()).unwrap();
    let report =
        async || {
            let response=submit_design_result(&app,&token,worker,&original,"failed",None,
            Some(json!({"code":"lease_expired","classification":"infrastructure","retryable":true,
                "message":"Late report","details":{}})),
            Some(json!({"input_tokens":40,"output_tokens":10,"cost_micros":25}))).await;
            response.assert_error(StatusCode::CONFLICT, "lease_lost");
        };
    let edit = async |n: i32, k: &str| {
        sqlx::query("UPDATE worker_commands SET attempt=$2,idempotency_key=$3 WHERE id=$1")
            .bind(id)
            .bind(n)
            .bind(k)
            .execute(&app.pool)
            .await
            .unwrap();
    };
    let ledger = async || {
        sqlx::query_as::<_, (Uuid, i32, i64)>(
            "SELECT design_generation_job_id,attempt,cost_micros FROM spend_ledger",
        )
        .fetch_all(&app.pool)
        .await
        .unwrap()
    };
    let retry = async || {
        sqlx::query_scalar::<_,Value>(
        "SELECT jsonb_build_array(j.state,j.attempt,j.command_id,c.lease_id,b.id,b.status,b.updated_at)
         FROM design_generation_jobs j JOIN worker_commands c ON c.id=$2 AND c.status='running'
          JOIN budget_reservations b ON b.design_generation_job_id=j.id AND b.status='active'
         WHERE j.id=$1 AND b.reservation_key='design-generate:'||j.id::text||':command:'||c.id::text"
    ).bind(job).bind(active).fetch_one(&app.pool).await.unwrap()
    };
    let before = retry().await;
    for (attempt, bad_key) in [
        (1, format!("{key}:obsolete")),
        (1, format!("design.generate:{other}:attempt:1")),
        (0, key.to_string()),
        (7, format!("design.generate:{job}:attempt:7")),
    ] {
        edit(attempt, &bad_key).await;
        report().await;
        assert!(
            ledger().await.is_empty(),
            "misattributed spend for {bad_key}"
        );
        assert_eq!(before, retry().await);
    }
    edit(1, key).await;
    // Both command columns can agree on the wrong attempt. The original
    // claim receipt remains bound to attempt one, even during attempt two.
    let active_key = body["command"]["idempotency_key"].as_str().unwrap();
    sqlx::query("UPDATE worker_commands SET idempotency_key='renamed-retry' WHERE id=$1")
        .bind(active)
        .execute(&app.pool)
        .await
        .unwrap();
    edit(2, active_key).await;
    report().await;
    assert!(
        ledger().await.is_empty(),
        "a late result cannot move to the retry's attempt"
    );
    assert_eq!(before, retry().await);
    edit(1, key).await;
    sqlx::query("UPDATE worker_commands SET idempotency_key=$2 WHERE id=$1")
        .bind(active)
        .bind(active_key)
        .execute(&app.pool)
        .await
        .unwrap();
    let old_key:String = sqlx::query_scalar(
        "SELECT reservation_key FROM budget_reservations WHERE design_generation_job_id=$1 AND status='released'"
    ).bind(job).fetch_one(&app.pool).await.unwrap();
    sqlx::query("UPDATE budget_reservations SET reservation_key='different-command' WHERE reservation_key=$1")
        .bind(&old_key).execute(&app.pool).await.unwrap();
    report().await;
    assert_eq!(ledger().await, Vec::<(Uuid, i32, i64)>::new());
    assert_eq!(design_budget_events(&app, project).await, (0, 0));
    sqlx::query("UPDATE budget_reservations SET reservation_key=$1 WHERE reservation_key='different-command'")
        .bind(&old_key).execute(&app.pool).await.unwrap();
    for _ in 0..2 {
        report().await;
        assert_eq!(ledger().await, vec![(job, 1, 25)]);
        assert_eq!(design_budget_events(&app, project).await, (1, 1));
        assert_eq!(before, retry().await);
    }
    if stale_pointer {
        let revision: i64 =
            sqlx::query_scalar("SELECT study_revision FROM design_generation_jobs WHERE id=$1")
                .bind(job)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        let stopped = send_json(
            &app,
            Method::POST,
            &study_child_url(project, study, &format!("/generations/{job}/cancel")),
            member.mutation_headers(),
            Some(&json!({"expected_revision":revision})),
        )
        .await;
        assert_eq!(stopped.status, StatusCode::OK, "{}", stopped.text);
        assert_eq!(stopped.body["job"]["command_id"], json!(active));
        let receipts: bool = sqlx::query_scalar(
            "SELECT a.status='failed' AND a.result->>'server_recovered'='true'
                AND b.status='cancelled' AND b.lease_token_hash IS NOT NULL
                AND NOT EXISTS (SELECT FROM budget_reservations WHERE status='active')
             FROM worker_commands a JOIN worker_commands b ON b.id=$2 WHERE a.id=$1",
        )
        .bind(id)
        .bind(active)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert!(receipts);
        report().await;
        assert_eq!(ledger().await, vec![(job, 1, 25)]);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_generation_claim_rechecks_the_current_worker_grant_and_drain() {
    delayed_claim("design.generate", None).await;
}

#[tokio::test]
async fn delayed_render_claim_rechecks_the_current_worker_grant_and_drain() {
    delayed_claim("design.render", None).await;
}

#[tokio::test]
async fn delayed_generation_heartbeat_requests_cancellation_when_access_changes() {
    delayed_claim("design.generate", Some(worker_claim::Delivery::Heartbeat)).await;
}

#[tokio::test]
async fn delayed_generation_renewal_must_not_revive_a_lapsed_reservation() {
    delayed_claim(
        "design.generate",
        Some(worker_claim::Delivery::ExpiringHold),
    )
    .await;
}

#[tokio::test]
async fn delayed_generation_completion_expiring_during_settlement_only_accounts_once() {
    delayed_claim("design.generate", Some(worker_claim::Delivery::PaidResult)).await;
}

#[tokio::test]
async fn delayed_generation_settlement_requires_the_original_grant_even_after_lease_loss() {
    delayed_claim("design.generate", Some(worker_claim::Delivery::PaidGrant)).await;
}

#[tokio::test]
async fn delayed_generation_renewal_needs_current_project_and_lease() {
    delayed_claim("design.generate", Some(worker_claim::Delivery::Renewal)).await;
}

#[tokio::test]
async fn delayed_render_renewal_needs_current_project_and_lease() {
    delayed_claim("design.render", Some(worker_claim::Delivery::Renewal)).await;
}

#[tokio::test]
async fn delayed_generation_events_need_current_project_and_lease() {
    delayed_claim("design.generate", Some(worker_claim::Delivery::Events)).await;
}

#[tokio::test]
async fn delayed_render_events_need_current_project_and_lease() {
    delayed_claim("design.render", Some(worker_claim::Delivery::Events)).await;
}

#[tokio::test]
async fn delayed_generation_result_needs_current_project_and_lease() {
    delayed_claim("design.generate", Some(worker_claim::Delivery::Result)).await;
}

#[tokio::test]
async fn delayed_render_result_needs_current_project_and_lease() {
    delayed_claim("design.render", Some(worker_claim::Delivery::Result)).await;
}

async fn delayed_claim(kind: &str, delivery: Option<worker_claim::Delivery>) {
    let Some(db) = migrated_test_db_or_skip("delayed_preview_grant").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 1024 * 1024, clock.clone());
    let (owner, _, _, _, _, _, project, _, session, ..) = p406::seed_design_project(&app).await;
    let token = create_agent_token(
        &app.pool,
        owner,
        project,
        &[
            "worker:register",
            "worker:claim",
            "worker:lease",
            "worker:events",
            "worker:result",
            "worker:heartbeat",
        ],
    )
    .await;
    let worker = register_worker_with_kinds(&app, &token, "delayed-designer", &[kind]).await;
    let study = create_study(
        &app,
        &session,
        project,
        "Private study",
        Some("Check authorization."),
    )
    .await;
    assert_eq!(study.status, StatusCode::OK, "{}", study.text);
    if kind == "design.render" {
        let id = serde_json::from_value(study.body["id"].clone()).unwrap();
        let manual = request_render(
            &app,
            session.mutation_headers(),
            project,
            id,
            &p406::render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev"),
            None,
        )
        .await;
        assert_eq!(manual.status, StatusCode::OK, "{}", manual.text);
    }
    tick(&app).await;
    if let Some(delivery) = delivery {
        let (status, body, _) = claim_worker_with_kinds(&app, &token, worker, &[kind]).await;
        assert_eq!(status, StatusCode::OK);
        worker_claim::delayed_delivery(
            &app.pool,
            &clock,
            worker,
            &body["command"],
            delivery,
            async |path, body| {
                let response =
                    send_json(&app, Method::POST, path, worker_headers(&token), Some(body)).await;
                (response.status, response.body)
            },
        )
        .await;
        db.cleanup().await.unwrap();
        return;
    }
    let command = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE kind=$1 AND project_id=$2 AND status='queued'",
    )
    .bind(kind)
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    worker_claim::check(&app.pool, &clock, project, worker, command, async || {
        let (status, _, text) = claim_worker_with_kinds(&app, &token, worker, &[kind]).await;
        assert!(
            matches!(status, StatusCode::OK | StatusCode::NO_CONTENT),
            "{text}"
        );
        status == StatusCode::OK
    })
    .await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn shared_generation_worker_skips_locks_without_cancelling_a_funded_command() {
    check_shared_claim("design.generate").await;
}

#[tokio::test]
async fn shared_render_worker_skips_locks_without_cancelling_a_manual_preview() {
    check_shared_claim("design.render").await;
}

async fn check_shared_claim(kind: &str) {
    let Some(db) = migrated_test_db_or_skip("design_shared_claim").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (owner, _, _, _, _, _, project, other, session, ..) = p406::seed_design_project(&app).await;
    let token = p406::create_agent_token_for_projects(
        &app.pool,
        owner,
        &[project, other],
        &["worker:register", "worker:claim"],
    )
    .await;
    let worker = register_worker_with_kinds(&app, &token, "shared-designer", &[kind]).await;
    sqlx::query("UPDATE workers SET capacity_slots=8 WHERE id=$1")
        .bind(worker)
        .execute(&app.pool)
        .await
        .unwrap();
    let enqueue = async |scope: Uuid, title: &str| {
        let study = create_study(&app, &session, scope, title, Some("Render one preview.")).await;
        assert_eq!(study.status, StatusCode::OK, "{}", study.text);
        let id: Uuid = serde_json::from_value(study.body["id"].clone()).unwrap();
        if kind == "design.render" {
            let manual = request_render(
                &app,
                session.mutation_headers(),
                scope,
                id,
                &p406::render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev"),
                None,
            )
            .await;
            assert_eq!(manual.status, StatusCode::OK, "{}", manual.text);
        }
        tick(&app).await;
        sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM worker_commands
            WHERE kind=$1 AND project_id=$2 AND status='queued'",
        )
        .bind(kind)
        .bind(scope)
        .fetch_one(&app.pool)
        .await
        .unwrap()
    };
    let first = enqueue(project, "Higher priority").await;
    sqlx::query("UPDATE worker_commands SET priority=999999 WHERE id=$1")
        .bind(first)
        .execute(&app.pool)
        .await
        .unwrap();
    let mut locks = vec![
        "SELECT id FROM design_studies WHERE project_id=$1 FOR UPDATE",
        "SELECT id FROM projects WHERE id=$1 FOR NO KEY UPDATE",
        "SELECT project_id FROM project_loops WHERE project_id=$1 FOR UPDATE",
        "SELECT id FROM design_rounds WHERE study_id IN (SELECT id FROM design_studies WHERE project_id=$1) FOR UPDATE",
    ];
    if kind == "design.generate" {
        locks.push("SELECT id FROM design_generation_jobs WHERE project_id=$1 FOR UPDATE");
        locks.push("SELECT id FROM budget_reservations WHERE project_id=$1 FOR UPDATE");
    } else {
        locks.push("SELECT id FROM design_render_jobs WHERE project_id=$1 FOR UPDATE");
    }
    for (i, sql) in locks.into_iter().enumerate() {
        let available = enqueue(other, &format!("Independent {i}")).await;
        let mut editing = app.pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(project)
            .fetch_one(editing.as_mut())
            .await
            .unwrap();
        let (status, body, text) = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            claim_worker_with_kinds(&app, &token, worker, &[kind]),
        )
        .await
        .unwrap_or_else(|_| panic!("worker waited on {sql}"));
        assert_eq!(
            status,
            StatusCode::OK,
            "worker ignored available work under {sql}: {text}"
        );
        assert_eq!(
            body["command"]["command_id"],
            json!(available),
            "worker raced {sql}"
        );
        let held:(bool,i64)=sqlx::query_as(
            "SELECT status='queued' AND attempt=0 AND lease_id IS NULL,
                (SELECT count(*) FROM budget_reservations b WHERE b.project_id=c.project_id AND b.status='active')
             FROM worker_commands c WHERE id=$1",
        ).bind(first).fetch_one(editing.as_mut()).await.unwrap();
        assert_eq!(held, (true, i64::from(kind == "design.generate")));
        editing.rollback().await.unwrap();
    }
    let (status, body, text) = claim_worker_with_kinds(&app, &token, worker, &[kind]).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(body["command"]["command_id"], json!(first));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn expiry_moves_past_a_full_page_of_busy_studies_with_the_same_deadline() {
    let Some(db) = migrated_test_db_or_skip("design_expiry_page").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    sqlx::query("UPDATE workers SET capacity_slots=26 WHERE id=$1")
        .bind(worker)
        .execute(&app.pool)
        .await
        .unwrap();
    for i in 0..26 {
        let created = create_study(
            &app,
            &member,
            project,
            &format!("Preview {i}"),
            Some("Generate."),
        )
        .await;
        assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    }
    tick(&app).await;
    for _ in 0..26 {
        let (status, _, text) = claim_generation(&app, &token, worker).await;
        assert_eq!(status, StatusCode::OK, "{text}");
    }
    let now = OffsetDateTime::now_utc();
    let expired =
        sqlx::query("UPDATE worker_commands SET lease_expires_at=$1 WHERE status='running'")
            .bind(now - Duration::seconds(1))
            .execute(&app.pool)
            .await
            .unwrap();
    assert_eq!(expired.rows_affected(), 26);
    let mut editing = app.pool.begin().await.unwrap();
    let busy: Vec<Uuid> = sqlx::query_scalar(
        "SELECT j.command_id FROM design_studies s JOIN design_generation_jobs j ON j.study_id=s.id
         ORDER BY j.command_id LIMIT 25 FOR UPDATE OF s",
    )
    .fetch_all(editing.as_mut())
    .await
    .unwrap();
    assert_eq!(busy.len(), 25);
    let queue = atrium_server::queue::QueueService::new(app.pool.clone());
    tokio::time::timeout(
        std::time::Duration::from_secs(8),
        queue.recover_expired(now),
    )
    .await
    .expect("sweep did not advance beyond the busy page")
    .unwrap();
    let counts = async || {
        sqlx::query_as::<_,(i64,i64,i64)>(
            "SELECT count(*) FILTER(WHERE c.status='running' AND j.state='running' AND c.id=ANY($1)
                         AND c.result IS NULL AND j.infrastructure_attempts=0 AND b.status='active'),
                    count(*) FILTER(WHERE c.status='failed' AND j.state='failed' AND c.result->>'server_recovered'='true'
                         AND j.infrastructure_attempts=1 AND b.status='released' AND b.released_reason='expired'),
                    sum(j.task_attempts)
             FROM worker_commands c JOIN design_generation_jobs j ON j.command_id=c.id
             JOIN budget_reservations b ON b.design_generation_job_id=j.id",
        ).bind(&busy).fetch_one(&app.pool).await.unwrap()
    };
    assert_eq!(counts().await, (25, 1, 0));
    editing.commit().await.unwrap();
    let (one, two) = tokio::join!(queue.recover_expired(now), queue.recover_expired(now));
    one.unwrap();
    two.unwrap();
    assert_eq!(counts().await, (0, 26, 0));
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 26);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_full_page_of_unfunded_previews_cannot_starve_another_project() {
    let Some(db) = migrated_test_db_or_skip("design_budget_page").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, held, open, owner, _, member, ..) =
        p406::seed_design_project(&app).await;
    configure_priced_design_budget(&app.pool, held).await;
    BudgetLimitService::new(app.pool.clone())
        .replace_limits(
            held,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(59), None),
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
    for i in 0..50 {
        let waiting = create_study(
            &app,
            &member,
            held,
            &format!("Needs capacity {i}"),
            Some("Wait."),
        )
        .await;
        assert_eq!(waiting.status, StatusCode::OK, "{}", waiting.text);
    }
    sqlx::query(
        "UPDATE design_generation_jobs SET created_at=now()-interval '1 hour' WHERE project_id=$1",
    )
    .bind(held)
    .execute(&app.pool)
    .await
    .unwrap();
    let free = create_study(&app, &owner, open, "Other project", Some("Ready now")).await;
    assert_eq!(free.status, StatusCode::OK, "{}", free.text);
    tick(&app).await;
    let issued: Vec<String> = sqlx::query_scalar(
        "SELECT payload->>'study_id' FROM worker_commands WHERE kind='design.generate'",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(issued, vec![free.body["id"].as_str().unwrap()]);
    let waiting: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_generation_jobs j WHERE j.project_id=$1 AND j.state='queued'
         AND j.command_id IS NULL AND j.attempt=0 AND NOT EXISTS(
             SELECT FROM budget_reservations WHERE design_generation_job_id=j.id)",
    )
    .bind(held)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(waiting, 50);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn bounded_dispatch_resumes_after_distinct_task_limits_and_wraps_under_new_arrivals() {
    let Some(db) = migrated_test_db_or_skip("design_dispatch_cursor").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, _, member, ..) = p406::seed_design_project(&app).await;
    configure_priced_design_budget(&app.pool, project).await;
    let mut limits = vec![];
    let mut studies = vec![];
    for i in 0..100 {
        let held = create_study(&app, &member, project, &format!("Held {i}"), Some("Wait.")).await;
        assert_eq!(held.status, StatusCode::OK, "{}", held.text);
        let study = serde_json::from_value(held.body["id"].clone()).unwrap();
        studies.push(study);
        limits.push(TaskBudgetLimitRecord {
            task_id: link_study(&app, project, study).await,
            limit: BudgetLimit::new(None, Some(59)),
        });
    }
    let set_limits = async |task_limits| {
        BudgetLimitService::new(app.pool.clone())
            .replace_limits(
                project,
                &ReplaceBudgetLimitsInput {
                    project_limit: BudgetLimit::default(),
                    daily_limit: BudgetLimit::default(),
                    task_limits,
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
    set_limits(limits.clone()).await;
    // Equal timestamps exercise the id tie-breaker. Each tick uses a new
    // service instance and can examine at most 100 ordinary candidates.
    sqlx::query(
        "UPDATE design_generation_jobs SET created_at=now()-interval '1 hour' WHERE project_id=$1",
    )
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    let free = create_study(&app, &member, project, "Tail", Some("Dispatch me.")).await;
    assert_eq!(free.status, StatusCode::OK);
    let issued = async || {
        sqlx::query_scalar::<_, String>(
            "SELECT payload->>'study_id' FROM worker_commands WHERE kind='design.generate'
             ORDER BY created_at, id",
        )
        .fetch_all(&app.pool)
        .await
        .unwrap()
    };
    tick(&app).await;
    assert!(
        issued().await.is_empty(),
        "one tick scanned more than 100 pending jobs"
    );
    let first = studies[0];
    assert_unstarted(&app, first).await;
    limits.remove(0);
    set_limits(limits).await;
    let later = create_study(
        &app,
        &member,
        project,
        "New arrival",
        Some("Wait for turn."),
    )
    .await;
    assert_eq!(later.status, StatusCode::OK);
    tick(&app).await;
    assert_eq!(issued().await, [free.body["id"].as_str().unwrap()]);
    tick(&app).await;
    let commands = issued().await;
    assert!(commands.contains(&first.to_string()));
    assert_eq!(commands.len(), 2);
    tick(&app).await;
    let commands = issued().await;
    assert!(commands.contains(&later.body["id"].as_str().unwrap().to_owned()));
    assert_eq!(commands.len(), 3);
    let totals: (i64, i64, i64) = sqlx::query_as(
        "SELECT count(*),sum(cost_micros)::bigint,count(DISTINCT design_generation_job_id)
         FROM budget_reservations WHERE project_id=$1 AND status='active'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(totals, (3, 180, 3));
    assert_unstarted(&app, studies[99]).await;
    db.cleanup().await.unwrap();
}
