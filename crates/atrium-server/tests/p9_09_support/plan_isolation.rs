//! A single invalid study must not roll back other work in the supervisor transaction.
use super::*;

// Measure an actual single-character plan. All generated IDs have fixed width.
async fn boundary_brief(
    app: &TestApp,
    project: Uuid,
    member: &p207::Session,
    extra: usize,
) -> String {
    sqlx::query("UPDATE projects SET description=repeat('design ',250) WHERE id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let response = create_study(app, member, project, "Boundary", Some("x")).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let base: i32 = sqlx::query_scalar(
        "SELECT octet_length(payload::text)-1 FROM design_generation_jobs WHERE id=$1",
    )
    .bind(serde_json::from_value::<Uuid>(response.body["generation_job_id"].clone()).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let bytes = 65_536 + extra - usize::try_from(base).unwrap();
    let brief = "🟦".repeat(bytes / 4) + &"x".repeat(bytes % 4);
    assert!(brief.chars().count() <= 16_000);
    brief
}

#[tokio::test]
async fn oversized_jsonb_is_validation_and_rolls_back_the_whole_http_request() {
    let Some(db) = migrated_test_db_or_skip("generation_jsonb").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, _, member, ..) = p406::seed_design_project(&app).await;
    let over = boundary_brief(&app, project, &member, 1).await;
    let attempted = create_study(&app, &member, project, "Boundary", Some(&over)).await;
    attempted.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(attempted.text.contains("64 KiB"));
    for table in ["design_studies", "design_rounds", "design_generation_jobs"] {
        assert_eq!(capture::count_rows(&app.pool, table).await, 1);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn model_overflow_stops_only_that_plan_without_a_reservation_or_an_attempt() {
    let Some(db) = migrated_test_db_or_skip("generation_pin_limit").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, _, member, ..) = p406::seed_design_project(&app).await;
    let exact = boundary_brief(&app, project, &member, 0).await;
    let large = create_study(&app, &member, project, "Boundary", Some(&exact)).await;
    assert_eq!(large.status, StatusCode::OK, "{}", large.text);
    let study: Uuid = serde_json::from_value(large.body["id"].clone()).unwrap();
    let job: Uuid = serde_json::from_value(large.body["generation_job_id"].clone()).unwrap();
    let good = create_study(&app, &member, project, "Following", Some("Preview")).await;
    assert_eq!(good.status, StatusCode::OK);
    sqlx::query(
        "UPDATE roles SET model='example/studio#high' WHERE project_id=$1 AND key='designer'",
    )
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    tick(&app).await;
    tick(&app).await;
    let jobs = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/generations"),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(jobs.status, StatusCode::OK);
    let failed = &jobs.body["items"][0];
    assert_eq!(failed["state"], "failed");
    assert_eq!(failed["failure_class"], "configuration");
    assert_eq!(failed["failure_code"], "generation_payload_too_large");
    assert_eq!(failed["retryable"], false);
    assert_eq!(failed["attempt"], 0);
    assert_eq!(failed["infrastructure_attempts"], 0);
    assert_eq!(failed["task_attempts"], 0);
    assert!(failed["command_id"].is_null());
    assert_eq!(
        sqlx::query_scalar::<_, i32>(
            "SELECT octet_length(payload::text) FROM design_generation_jobs WHERE id=$1"
        )
        .bind(job)
        .fetch_one(&app.pool)
        .await
        .unwrap(),
        65_536
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM budget_reservations WHERE design_generation_job_id=$1"
        )
        .bind(job)
        .fetch_one(&app.pool)
        .await
        .unwrap(),
        0
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM events WHERE type='design.generation_failed' AND payload->>'job_id'=$1")
        .bind(job.to_string()).fetch_one(&app.pool).await.unwrap(), 1);
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 2);
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT payload->>'model' FROM worker_commands WHERE payload->>'study_id'=$1"
        )
        .bind(good.body["id"].as_str().unwrap())
        .fetch_one(&app.pool)
        .await
        .unwrap(),
        "example/studio#high"
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn invalid_recovery_plan_does_not_repeat_or_hold_another_study() {
    let Some(db) = migrated_test_db_or_skip("generation_bad_recovery").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, _, member, ..) = p406::seed_design_project(&app).await;
    let broken = create_study(&app, &member, project, "Legacy", Some("Original")).await;
    let id: Uuid = serde_json::from_value(broken.body["id"].clone()).unwrap();
    sqlx::query("DELETE FROM design_generation_jobs WHERE study_id=$1")
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE design_studies SET brief=repeat('🟦',16000) WHERE id=$1")
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE projects SET description=repeat('design ',250) WHERE id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let good = create_study(&app, &member, project, "Following", Some("Preview")).await;
    tick(&app).await;
    tick(&app).await;
    let detail = send_json(
        &app,
        Method::GET,
        &p406::study_url(project, id),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK);
    assert_eq!(detail.body["state"], "generation_failed");
    assert_eq!(detail.body["generation_failure_class"], "configuration");
    assert_eq!(detail.body["generation_retryable"], false);
    assert_eq!(
        detail.body["generation_failure_code"],
        "generation_plan_invalid"
    );
    assert!(detail.body["generation_job_id"].is_null());
    assert_eq!(
        detail.body["brief"].as_str().unwrap().chars().count(),
        16_000
    );
    assert_eq!(
        detail.body["revision"].as_u64().unwrap(),
        broken.body["revision"].as_u64().unwrap() + 1
    );
    assert_eq!(
        capture::count_rows(&app.pool, "design_generation_jobs").await,
        1
    );
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 1);
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT payload->>'study_id' FROM worker_commands")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        good.body["id"]
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM events WHERE type='design.study_updated' AND payload->>'study_id'=$1")
        .bind(id.to_string()).fetch_one(&app.pool).await.unwrap(), 1);
    let activity = send_json(
        &app,
        Method::GET,
        &p406::design_url(project, "/activity"),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(activity.status, StatusCode::OK);
    assert_eq!(activity.body["counts"]["failed"], 1);
    let item = activity.body["studies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["study_id"] == json!(id))
        .unwrap();
    assert_eq!(item["failed"], true);
    assert_eq!(item["failure_code"], "generation_plan_invalid");
    assert_eq!(item["failure_class"], "configuration");
    assert_eq!(item["retryable"], false);
    assert!(item["latest_job_id"].is_null());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn waiting_for_a_study_does_not_prevent_worker_budget_settlement() {
    let Some(db) = migrated_test_db_or_skip("generation_study_project_lock").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let (study, job, _) = start_claimed_design_generation(
        &app,
        &member,
        project,
        "Competing publisher",
        &token,
        worker,
    )
    .await;
    // Completion and dispatch both own the study when taking the project
    // budget lock. An HTTP writer waiting for that study cannot own the
    // project lock at the same time.
    let mut publisher = app.pool.begin().await.unwrap();
    let revision: i64 =
        sqlx::query_scalar("SELECT revision FROM design_studies WHERE id=$1 FOR UPDATE")
            .bind(study)
            .fetch_one(publisher.as_mut())
            .await
            .unwrap();
    let path = study_child_url(project, study, &format!("/generations/{job}/cancel"));
    let body = json!({"expected_revision":revision});
    let cancel = send_json(
        &app,
        Method::POST,
        &path,
        member.mutation_headers(),
        Some(&body),
    );
    let finish = async {
        wait_for_lock_wait(
            &app.pool,
            "FROM design_studies",
            Some(false),
            "pending study cancellation",
        )
        .await;
        sqlx::query("SELECT id FROM projects WHERE id=$1 FOR NO KEY UPDATE NOWAIT")
            .bind(project)
            .fetch_one(publisher.as_mut())
            .await
            .expect("settlement must still be able to acquire the budget lock");
        publisher.commit().await.unwrap();
    };
    let (accepted, ()) = tokio::join!(cancel, finish);
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    assert_eq!(accepted.body["study"]["revision"], revision + 1);
    let state: (String, String, i64) = sqlx::query_as(
        "SELECT j.state,c.status,(SELECT count(*) FROM budget_reservations
           WHERE design_generation_job_id=j.id AND status='active')
         FROM design_generation_jobs j JOIN worker_commands c ON c.id=j.command_id WHERE j.id=$1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(state, ("cancelled".into(), "cancelled".into(), 0));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_revoked_writer_cannot_cancel_after_waiting_for_the_study() {
    let Some(db) = migrated_test_db_or_skip("generation_cancel_membership").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, account, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let first = create_study(&app, &member, project, "Editing", Some("Keep this study")).await;
    let study: Uuid = serde_json::from_value(first.body["id"].clone()).unwrap();
    let job: Uuid = serde_json::from_value(first.body["generation_job_id"].clone()).unwrap();
    let mut editing = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM design_studies WHERE id=$1 FOR UPDATE")
        .bind(study)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let path = study_child_url(project, study, &format!("/generations/{job}/cancel"));
    let body = json!({"expected_revision":first.body["revision"]});
    let cancel = send_json(
        &app,
        Method::POST,
        &path,
        member.mutation_headers(),
        Some(&body),
    );
    let revoke = async {
        wait_for_lock_wait(
            &app.pool,
            "FROM design_studies",
            Some(false),
            "pending cancellation",
        )
        .await;
        sqlx::query("DELETE FROM project_memberships WHERE project_id=$1 AND account_id=$2")
            .bind(project)
            .bind(account)
            .execute(editing.as_mut())
            .await
            .unwrap();
        editing.commit().await.unwrap();
    };
    let (rejected, ()) = tokio::join!(cancel, revoke);
    assert_eq!(rejected.status, StatusCode::NOT_FOUND);
    let state: (String, i64) = sqlx::query_as(
        "SELECT j.state,s.revision FROM design_generation_jobs j JOIN design_studies s ON j.study_id=s.id WHERE j.id=$1"
    ).bind(job).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        state,
        ("queued".into(), first.body["revision"].as_i64().unwrap())
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn worker_claim_checks_the_newest_round_after_waiting_for_the_study() {
    let Some(db) = migrated_test_db_or_skip("generation_claim_wait_round").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let created = create_study(&app, &member, project, "Race", Some("Old round")).await;
    let study: Uuid = serde_json::from_value(created.body["id"].clone()).unwrap();
    tick(&app).await;
    let mut editing = app.pool.begin().await.unwrap();
    let revision: i64 =
        sqlx::query_scalar("SELECT revision FROM design_studies WHERE id=$1 FOR UPDATE")
            .bind(study)
            .fetch_one(editing.as_mut())
            .await
            .unwrap();
    let publish_round = async {
        wait_for_lock_wait(
            &app.pool,
            "FROM design_studies",
            Some(false),
            "pending claim",
        )
        .await;
        // Keep the parent revision unchanged so the round check alone must
        // invalidate the lease. A subquery on the locking SELECT is too old.
        sqlx::query(
            "INSERT INTO design_rounds(id,study_id,round_number,brief_snapshot)
              VALUES(gen_random_uuid(),$1,2,'New round')",
        )
        .bind(study)
        .execute(editing.as_mut())
        .await
        .unwrap();
        editing.commit().await.unwrap();
    };
    let ((status, _, _), ()) = tokio::join!(claim_generation(&app, &token, worker), publish_round);
    assert_eq!(status, StatusCode::NO_CONTENT);
    let unchanged: bool = sqlx::query_scalar(
        "SELECT s.revision=$2 AND j.state='cancelled' AND j.attempt=0
         AND c.status='cancelled' AND c.worker_id IS NULL AND r.brief_snapshot='New round'
         AND NOT EXISTS (SELECT FROM budget_reservations
           WHERE design_generation_job_id=j.id AND status='active')
         FROM design_studies s JOIN design_rounds r ON r.study_id=s.id AND r.round_number=2
         JOIN design_generation_jobs j ON j.study_id=s.id
         JOIN worker_commands c ON c.id=j.command_id WHERE s.id=$1",
    )
    .bind(study)
    .bind(revision)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(unchanged);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_locked_study_does_not_block_supervisor_dispatch_for_another_study() {
    check_busy_dispatch("SELECT id FROM design_studies WHERE id=$1 FOR UPDATE").await;
}

#[tokio::test]
async fn a_locked_round_does_not_stall_dispatch_or_leak_a_reservation() {
    check_busy_dispatch("SELECT id FROM design_rounds WHERE study_id=$1 FOR UPDATE").await;
}

#[tokio::test]
async fn a_busy_model_lookup_cannot_fail_a_study_or_prevent_an_explicit_selection() {
    let Some(db) = migrated_test_db_or_skip("generation_busy_model").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, other, owner, ..) = p406::seed_design_project(&app).await;
    sqlx::query("UPDATE roles SET model='test/explicit' WHERE project_id=$1 AND key='designer'")
        .bind(other)
        .execute(&app.pool)
        .await
        .unwrap();
    let one = create_study(&app, &owner, project, "Default", Some("Editing")).await;
    let two = create_study(&app, &owner, other, "Explicit", Some("Ready")).await;
    assert_eq!(one.status, StatusCode::OK);
    assert_eq!(two.status, StatusCode::OK);
    let mut editing = app.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE instance_role_model_defaults IN ACCESS EXCLUSIVE MODE")
        .execute(editing.as_mut())
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), tick(&app))
        .await
        .expect("unrelated dispatch");
    let status: (String, i32, bool, i64) = sqlx::query_as(
        "SELECT state, attempt, command_id IS NULL AND failure_code IS NULL,
                (SELECT count(*) FROM budget_reservations WHERE project_id=$1)
           FROM design_generation_jobs WHERE project_id=$1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(status, ("queued".to_owned(), 0, true, 0));
    let model: String =
        sqlx::query_scalar("SELECT payload->>'model' FROM worker_commands WHERE project_id=$1")
            .bind(other)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(model, "test/explicit");
    editing.rollback().await.unwrap();
    tick(&app).await;
    for table in ["worker_commands", "budget_reservations"] {
        assert_eq!(capture::count_rows(&app.pool, table).await, 2);
    }
    db.cleanup().await.unwrap();
}

async fn check_busy_dispatch(lock: &'static str) {
    let Some(db) = migrated_test_db_or_skip("generation_dispatch_skip_study").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, _, member, ..) = p406::seed_design_project(&app).await;
    let one = create_study(&app, &member, project, "Busy", Some("Editing")).await;
    let two = create_study(&app, &member, project, "Next", Some("Ready")).await;
    let study: Uuid = serde_json::from_value(one.body["id"].clone()).unwrap();
    let mut editing = app.pool.begin().await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(lock))
        .bind(study)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), tick(&app))
        .await
        .expect("unrelated dispatch");
    let dispatched: Vec<String> = sqlx::query_scalar(
        "SELECT payload->>'study_id' FROM worker_commands WHERE kind='design.generate'",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(dispatched, [two.body["id"].as_str().unwrap()]);
    assert_eq!(
        capture::count_rows(&app.pool, "budget_reservations").await,
        1
    );
    let unchanged: bool = sqlx::query_scalar(
        "SELECT j.command_id IS NULL AND j.attempt=0 AND j.state='queued'
           AND j.study_revision=s.revision AND s.generation_state='queued'
           AND NOT EXISTS(SELECT FROM audit_events a WHERE a.target_id=j.id
               AND a.action='design.generate.dispatched')
         FROM design_generation_jobs j JOIN design_studies s ON s.id=j.study_id WHERE s.id=$1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(unchanged, "busy dispatch must preserve the study and job");
    editing.rollback().await.unwrap();
    tick(&app).await;
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 2);
    assert_eq!(
        capture::count_rows(&app.pool, "budget_reservations").await,
        2
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn editing_or_cancelling_cannot_wait_on_a_worker_while_holding_the_study() {
    let Some(db) = migrated_test_db_or_skip("generation_busy_command").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let (study, job, _) = start_claimed_design_generation(
        &app,
        &member,
        project,
        "Competing cancellation",
        &token,
        worker,
    )
    .await;
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM design_studies WHERE id=$1")
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let cancel = async || {
        send_json(
            &app,
            Method::POST,
            &study_child_url(project, study, &format!("/generations/{job}/cancel")),
            member.mutation_headers(),
            Some(&json!({"expected_revision":revision})),
        )
        .await
    };
    for kind in ["command", "job", "budget"] {
        let mut lease = app.pool.begin().await.unwrap();
        // A worker can already own the command or job. Another settlement
        // can also hold the project's budget lock when a writer arrives.
        let lock = match kind {
            "job" => "SELECT id FROM design_generation_jobs WHERE id=$1 FOR UPDATE",
            "budget" => {
                "SELECT id FROM projects WHERE id=(SELECT project_id FROM design_generation_jobs WHERE id=$1) FOR NO KEY UPDATE"
            }
            _ => {
                "SELECT id FROM worker_commands WHERE id=(SELECT command_id FROM design_generation_jobs WHERE id=$1) FOR UPDATE"
            }
        };
        sqlx::query(sqlx::AssertSqlSafe(lock))
            .bind(job)
            .fetch_one(lease.as_mut())
            .await
            .unwrap();
        let limit = std::time::Duration::from_secs(3);
        let denied = tokio::time::timeout(limit, cancel())
            .await
            .expect("cancel must yield to the lease");
        denied.assert_error(StatusCode::CONFLICT, "conflict");
        let edit = tokio::time::timeout(
            limit,
            p406::update_brief(
                &app,
                &member,
                project,
                study,
                json!({"expected_revision":revision,"brief":"A different brief"}),
                None,
            ),
        )
        .await
        .expect("brief edit must yield to the lease");
        edit.assert_error(StatusCode::CONFLICT, "conflict");
        if kind == "job" {
            let approval = tokio::time::timeout(
                limit,
                p406::approve_brief(
                    &app,
                    &member,
                    project,
                    study,
                    Some(revision.try_into().unwrap()),
                ),
            )
            .await
            .expect("brief approval must yield to the generation worker");
            approval.assert_error(StatusCode::CONFLICT, "conflict");
            assert_eq!(capture::count_rows(&app.pool, "design_decisions").await, 0);
        }
        let unchanged: bool = sqlx::query_scalar(
            "SELECT s.revision=$2 AND j.state='running' AND c.status='running'
            AND (SELECT count(*) FROM budget_reservations
              WHERE design_generation_job_id=j.id AND status='active')=1
            FROM design_studies s JOIN design_generation_jobs j ON j.study_id=s.id
            JOIN worker_commands c ON c.id=j.command_id WHERE j.id=$1",
        )
        .bind(job)
        .bind(revision)
        .fetch_one(lease.as_mut())
        .await
        .unwrap();
        assert!(unchanged);
        lease.rollback().await.unwrap();
    }
    let accepted = cancel().await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    assert_eq!(accepted.body["job"]["state"], "cancelled");
    assert_eq!(accepted.body["study"]["revision"], revision + 1);
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn generation_join_and_replay_cannot_read_the_worker_claim_with_write_only_scope() {
    let Some(db) = migrated_test_db_or_skip("generation_replay_claim").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, member_id, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let first = create_study(&app, &member, project, "Join", Some("Generate once")).await;
    let study = serde_json::from_value(first.body["id"].clone()).unwrap();
    tick(&app).await;
    let path = study_child_url(project, study, "/generations");
    let join = async |headers, key: &str| {
        send_json(
            &app,
            Method::POST,
            &path,
            with_idempotency(headers, key),
            Some(&json!({})),
        )
        .await
    };
    let joined = join(member.mutation_headers(), "checked").await;
    assert_eq!(joined.status, StatusCode::OK, "{}", joined.text);
    assert_eq!(joined.body["job"]["state"], "queued");
    let pat = p207::create_pat(
        &app.pool,
        member_id,
        &[project],
        &["design:write"],
        false,
        "write-only",
    )
    .await;
    let (status, _, text) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    for key in ["checked", "new"] {
        join(p406::pat_headers(&pat), key)
            .await
            .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }
    let replay = join(member.mutation_headers(), "checked").await;
    assert_eq!(
        replay.body["study"]["revision"],
        joined.body["study"]["revision"]
    );
    assert_eq!(replay.body["job"]["state"], "running");
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(
        capture::count_rows(&app.pool, "design_generation_idempotency_keys").await,
        1
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn stale_generation_cancellation_cannot_take_over_a_newer_study() {
    let Some(db) = migrated_test_db_or_skip("generation_cancel_superseded").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, _, member, ..) = p406::seed_design_project(&app).await;
    let created = create_study(
        &app,
        &member,
        project,
        "Keep newer revision",
        Some("Original brief"),
    )
    .await;
    let study: Uuid = serde_json::from_value(created.body["id"].clone()).unwrap();
    let job = created.body["generation_job_id"].as_str().unwrap();
    let revision: i64 = sqlx::query_scalar(
        "UPDATE design_studies SET state='draft',status='draft',
        revision=revision+1,brief='Newer brief' WHERE id=$1 RETURNING revision",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let cancelled = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, &format!("/generations/{job}/cancel")),
        member.mutation_headers(),
        Some(&json!({"expected_revision":revision})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::CONFLICT, "{}", cancelled.text);
    tick(&app).await;
    let current: (String, String, i64, String) = sqlx::query_as(
        "SELECT s.state,s.brief,s.revision,j.state
        FROM design_studies s JOIN design_generation_jobs j ON j.study_id=s.id WHERE s.id=$1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        current,
        (
            "draft".into(),
            "Newer brief".into(),
            revision,
            "cancelled".into()
        )
    );
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn activity_reports_a_missing_plan_over_history_and_distinguishes_cancellation() {
    let Some(db) = migrated_test_db_or_skip("generation_history_activity").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let created = create_study(&app, &member, project, "Current", Some("Original brief")).await;
    let study = serde_json::from_value(created.body["id"].clone()).unwrap();
    let previous = fail_generation_infrastructure(&app, &token, worker, study).await;
    let activity = async || {
        let response = send_json(
            &app,
            Method::GET,
            &p406::design_url(project, "/activity"),
            member.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    };
    let before = activity().await;
    assert_eq!(before["counts"]["failed"], 1);
    assert_eq!(before["studies"][0]["retryable"], true);
    assert_eq!(before["studies"][0]["latest_job_id"], json!(previous));
    // Simulate an interrupted upgrade with a current brief and no plan. The
    // previous attempt remains in job history with its own diagnostic.
    sqlx::query("UPDATE design_studies SET state='generating',status='brief_ready',brief=repeat('🟦',16000),
        generation_job_id=NULL,generation_state=NULL,revision=revision+1 WHERE id=$1")
        .bind(study).execute(&app.pool).await.unwrap();
    sqlx::query("UPDATE projects SET description=repeat('design ',250) WHERE id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    tick(&app).await;
    let after = activity().await;
    let item = &after["studies"][0];
    assert_eq!(item["failure_code"], "generation_plan_invalid");
    assert_eq!(item["failure_class"], "configuration");
    assert_eq!(item["retryable"], false);
    assert!(item["latest_job_id"].is_null());
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 1);
    let cancel = create_study(
        &app,
        &member,
        project,
        "Cancelled",
        Some("Current but cancelled"),
    )
    .await;
    let second = serde_json::from_value(cancel.body["id"].clone()).unwrap();
    let job = cancel.body["generation_job_id"].as_str().unwrap();
    let cancelled = send_json(
        &app,
        Method::POST,
        &study_child_url(project, second, &format!("/generations/{job}/cancel")),
        member.mutation_headers(),
        Some(&json!({"expected_revision":cancel.body["revision"]})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    let final_state = activity().await;
    assert_eq!(final_state["counts"]["failed"], 1);
    let item = final_state["studies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["study_id"] == json!(second))
        .unwrap();
    assert_eq!(item["latest_job_state"], "cancelled");
    assert_eq!(item["failed"], false);
    assert!(item["failure_code"].is_null());
    assert_eq!(item["retryable"], false);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn invalid_saved_plans_preserve_evidence_and_allow_a_fresh_plan() {
    let Some(db) = migrated_test_db_or_skip("generation_bad_plan").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, _, member, ..) = p406::seed_design_project(&app).await;
    let mut broken = Vec::new();
    for kind in [
        "limits",
        "job_id",
        "unreadable",
        "changed",
        "deep",
        "bad_manifest",
    ] {
        let response = create_study(&app, &member, project, kind, Some("Keep this brief")).await;
        assert_eq!(response.status, StatusCode::OK);
        let id: Uuid = serde_json::from_value(response.body["id"].clone()).unwrap();
        let job: Uuid = serde_json::from_value(response.body["generation_job_id"].clone()).unwrap();
        let mut plan: Value =
            sqlx::query_scalar("SELECT payload FROM design_generation_jobs WHERE id=$1")
                .bind(job)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        match kind {
            "limits" => plan["limits"]["wall_timeout_ms"] = json!(0),
            "job_id" => plan["job_id"] = json!(Uuid::now_v7()),
            "changed" => plan["annotations"] = json!(["Not the original notes"]),
            "bad_manifest" => {
                sqlx::query("UPDATE design_generation_jobs SET result_manifest='{}' WHERE id=$1")
                    .bind(job)
                    .execute(&app.pool)
                    .await
                    .unwrap();
            }
            "deep" => {
                for _ in 0..140 {
                    plan = json!({"nested":plan});
                }
            }
            _ => plan = json!({"unknown_version": 1}),
        }
        let hash = if matches!(kind, "limits" | "job_id") {
            use sha2::{Digest, Sha256};
            Some(format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&plan).unwrap())
            ))
        } else {
            None
        };
        sqlx::query("UPDATE design_generation_jobs SET payload=$2, plan_hash=coalesce($3,plan_hash) WHERE id=$1")
            .bind(job).bind(&plan).bind(hash).execute(&app.pool).await.unwrap();
        broken.push((id, job, plan, kind));
    }
    let good = create_study(&app, &member, project, "Valid", Some("Still usable")).await;
    tick(&app).await;
    tick(&app).await;
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 1);
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT payload->>'study_id' FROM worker_commands")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        good.body["id"]
    );
    for (id, job, plan, kind) in broken {
        let detail = send_json(
            &app,
            Method::GET,
            &p406::study_url(project, id),
            member.read_headers(),
            None,
        )
        .await;
        assert_eq!(detail.status, StatusCode::OK);
        assert_eq!(detail.body["state"], "generation_failed", "{kind}");
        assert_eq!(detail.body["generation_failure_class"], "configuration");
        assert_eq!(detail.body["generation_retryable"], false);
        assert_eq!(detail.body["brief"], "Keep this brief");
        let (unchanged, attempts, commands): (bool, i32, bool) = sqlx::query_as(
            "SELECT payload=$2,attempt,command_id IS NOT NULL FROM design_generation_jobs WHERE id=$1 AND state='failed'")
            .bind(job).bind(&plan).fetch_one(&app.pool).await.unwrap();
        assert_eq!((unchanged, attempts, commands), (true, 0, false));
        let list = study_child_url(project, id, "/generations");
        let previous = send_json(&app, Method::GET, &list, member.read_headers(), None).await;
        assert_eq!(previous.status, StatusCode::OK);
        if matches!(kind, "unreadable" | "deep" | "bad_manifest") {
            assert_eq!(
                detail.body["generation_failure_code"],
                "generation_plan_unreadable"
            );
            let archived = send_json(
                &app,
                Method::GET,
                &format!("{list}/{job}"),
                member.read_headers(),
                None,
            )
            .await;
            assert_eq!(archived.status, StatusCode::CONFLICT);
            assert!(!archived.text.contains("unknown_version"));
        } else {
            assert_eq!(
                previous.body["items"][0]["failure_code"],
                "generation_plan_invalid"
            );
        }
        let fresh = send_json(
            &app,
            Method::POST,
            &list,
            member.mutation_headers(),
            Some(&json!({"expected_revision":detail.body["revision"]})),
        )
        .await;
        assert_eq!(fresh.status, StatusCode::OK, "{}", fresh.text);
        assert_ne!(fresh.body["job"]["id"], json!(job));
        assert_eq!(fresh.body["job"]["state"], "queued");
    }
    tick(&app).await;
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 7);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn occupied_command_key_cannot_abort_the_tick_or_dispatch_twice() {
    let Some(db) = migrated_test_db_or_skip("generation_command_conflict").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, _, member, ..) = p406::seed_design_project(&app).await;
    let first = create_study(&app, &member, project, "Earlier", Some("Old plan")).await;
    let id: Uuid = serde_json::from_value(first.body["generation_job_id"].clone()).unwrap();
    // A previous cancellation kept the pre-claim key. Never reuse that command.
    sqlx::query(
        "INSERT INTO worker_commands(id,project_id,kind,status,idempotency_key,payload,created_at,finished_at,updated_at)
         SELECT $2,project_id,'design.generate','cancelled','design.generate:'||id::text||':attempt:1',
                payload,now(),now(),now() FROM design_generation_jobs WHERE id=$1")
        .bind(id).bind(Uuid::now_v7()).execute(&app.pool).await.unwrap();
    let next = create_study(&app, &member, project, "Following", Some("Preview")).await;
    tick(&app).await;
    tick(&app).await;
    let current: (String, i32, bool) =
        sqlx::query_as("SELECT state, attempt, retryable FROM design_generation_jobs WHERE id=$1")
            .bind(id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(current, ("failed".into(), 0, false));
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 2);
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT payload->>'study_id' FROM worker_commands WHERE status='queued'"
        )
        .fetch_one(&app.pool)
        .await
        .unwrap(),
        next.body["id"]
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM budget_reservations WHERE status='active' AND design_generation_job_id=$1")
        .bind(id).fetch_one(&app.pool).await.unwrap(), 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn recovery_skips_an_entire_page_of_source_bound_studies_and_keeps_a_missing_round_repairable()
 {
    let Some(db) = migrated_test_db_or_skip("generation_recovery_fairness").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    for _ in 0..50 {
        let (id, _) = legacy_draft(&app, project, manager, "Requires a user").await;
        sqlx::query("UPDATE design_studies SET state='generating',status='brief_ready',created_at=now()-interval '1 hour' WHERE id=$1")
            .bind(id).execute(&app.pool).await.unwrap();
    }
    let broken = create_study(&app, &member, project, "No round", Some("Generate me")).await;
    let id: Uuid = serde_json::from_value(broken.body["id"].clone()).unwrap();
    let healthy = create_study(&app, &member, project, "Recover", Some("New preview")).await;
    sqlx::query("DELETE FROM design_generation_jobs WHERE project_id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM design_rounds WHERE study_id=$1")
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    tick(&app).await;
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT payload->>'study_id' FROM worker_commands")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        healthy.body["id"]
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM design_studies WHERE task_id IS NOT NULL AND state='generating' AND revision=1 AND generation_job_id IS NULL")
        .fetch_one(&app.pool).await.unwrap(), 50);
    let detail = send_json(
        &app,
        Method::GET,
        &p406::study_url(project, id),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK);
    assert_eq!(detail.body["state"], "generation_failed");
    assert!(detail.body["active_round_id"].is_null());
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM audit_events WHERE project_id=$1 AND action='design.generate.recovery_failed'")
        .bind(project).fetch_one(&app.pool).await.unwrap(), 1);
    let fresh = send_json(
        &app,
        Method::POST,
        &study_child_url(project, id, "/generations"),
        member.mutation_headers(),
        Some(&json!({"expected_revision":detail.body["revision"]})),
    )
    .await;
    assert_eq!(fresh.status, StatusCode::OK, "{}", fresh.text);
    assert_eq!(fresh.body["job"]["state"], "queued");
    assert_eq!(
        fresh.body["job"]["round_id"],
        fresh.body["study"]["active_round_id"]
    );
    tick(&app).await;
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 2);
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT round_number FROM design_rounds WHERE study_id=$1")
            .bind(id)
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        1
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn claim_quarantines_corrupt_commands_and_plans_before_issuing_a_lease() {
    let Some(db) = migrated_test_db_or_skip("generation_bad_claim").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    for kind in [
        "broken_command",
        "unreadable",
        "mismatch",
        "illegal_limit",
        "edited",
        "oversized_key",
        "unrelated_key",
        "issued_attempt",
    ] {
        let created = create_study(&app, &member, project, kind, Some("Keep this brief")).await;
        let job: Uuid = serde_json::from_value(created.body["generation_job_id"].clone()).unwrap();
        tick(&app).await;
        let (command, mut plan): (Uuid, Value) =
            sqlx::query_as("SELECT command_id,payload FROM design_generation_jobs WHERE id=$1")
                .bind(job)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        match kind {
            "oversized_key" | "unrelated_key" | "issued_attempt" => {
                sqlx::query(
                    "UPDATE worker_commands SET
                    idempotency_key=CASE $2 WHEN 'oversized_key' THEN repeat('x',257)
                        WHEN 'unrelated_key' THEN 'design.generate:'||id::text||':attempt:1'
                        ELSE idempotency_key END,
                    attempt=CASE WHEN $2='issued_attempt' THEN 1 ELSE 0 END WHERE id=$1",
                )
                .bind(command)
                .bind(kind)
                .execute(&app.pool)
                .await
                .unwrap();
            }
            "broken_command" | "unreadable" => plan = json!({"unsupported":1}),
            "mismatch" => plan["study_title"] = json!("Another title"),
            "illegal_limit" => plan["limits"]["max_artifacts"] = json!(201),
            _ => plan["limits"]["wall_timeout_ms"] = json!(30_001),
        }
        if matches!(
            kind,
            "broken_command" | "mismatch" | "illegal_limit" | "edited"
        ) {
            sqlx::query("UPDATE worker_commands SET payload=$2 WHERE id=$1")
                .bind(command)
                .bind(&plan)
                .execute(&app.pool)
                .await
                .unwrap();
        }
        if matches!(kind, "unreadable" | "illegal_limit" | "edited") {
            sqlx::query("UPDATE design_generation_jobs SET payload=$2 WHERE id=$1")
                .bind(job)
                .bind(&plan)
                .execute(&app.pool)
                .await
                .unwrap();
        }
        let (status, _, _) = claim_generation(&app, &token, worker).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{kind}");
        let state: (String,String,i32,String,bool) = sqlx::query_as(
            "SELECT j.state,j.failure_code,j.attempt,c.status,c.lease_id IS NULL FROM design_generation_jobs j JOIN worker_commands c ON j.command_id=c.id WHERE j.id=$1")
            .bind(job).fetch_one(&app.pool).await.unwrap();
        let code = if kind == "unreadable" {
            "generation_plan_unreadable"
        } else {
            "generation_plan_invalid"
        };
        assert_eq!(
            state,
            ("failed".into(), code.into(), 0, "cancelled".into(), true),
            "{kind}"
        );
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM budget_reservations WHERE status='active' AND design_generation_job_id=$1")
            .bind(job).fetch_one(&app.pool).await.unwrap(),0);
    }
    let healthy = create_study(&app, &member, project, "Next", Some("Healthy preview")).await;
    tick(&app).await;
    let (status, body, text) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(body["command"]["payload"]["study_id"], healthy.body["id"]);
    assert_eq!(design_budget_events(&app, project).await, (0, 0));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn generation_rejects_a_missing_preview_blob_and_accounts_once() {
    let Some(db) = migrated_test_db_or_skip("generation_lost_blob").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let (_, job, command) =
        start_claimed_design_generation(&app, &member, project, "Lost preview", &token, worker)
            .await;
    let uploads = upload_variant_previews(&app, &token, &command).await;
    let result = manifest_result(
        &command,
        &uploads,
        &"a".repeat(40),
        &format!("atrium/task-design-{job}"),
        &"b".repeat(40),
    );
    let key: String = sqlx::query_scalar("SELECT storage_key FROM artifacts WHERE id=$1")
        .bind(Uuid::parse_str(uploads[0]["id"].as_str().unwrap()).unwrap())
        .fetch_one(&app.pool)
        .await
        .unwrap();
    std::fs::remove_file(app.artifact_root.join(key)).unwrap();
    for _ in 0..2 {
        let response = submit_design_result(
            &app,
            &token,
            worker,
            &command,
            "succeeded",
            Some(result.clone()),
            None,
            Some(json!({"input_tokens":30,"output_tokens":10,"cost_micros":20})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    assert_eq!(design_budget_events(&app, project).await, (1, 1));
    assert_eq!(capture::count_rows(&app.pool, "design_variants").await, 0);
    let failed: bool = sqlx::query_scalar(
        "SELECT j.state='failed' AND j.failure_class='infrastructure' AND j.failure_code='artifact_io_failed'
         AND j.infrastructure_attempts=1 AND j.task_attempts=0 AND c.status='failed'
         AND c.result->>'status'='succeeded' FROM design_generation_jobs j
         JOIN worker_commands c ON j.command_id=c.id WHERE j.id=$1")
        .bind(job).fetch_one(&app.pool).await.unwrap();
    assert!(failed);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn unreadable_plan_after_claim_keeps_real_usage_and_never_approves_previews() {
    let Some(db) = migrated_test_db_or_skip("generation_bad_result").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let (_, job, command) =
        start_claimed_design_generation(&app, &member, project, "Lost plan", &token, worker).await;
    let uploads = upload_variant_previews(&app, &token, &command).await;
    let result = manifest_result(
        &command,
        &uploads,
        &"a".repeat(40),
        &format!("atrium/task-design-{job}"),
        &"b".repeat(40),
    );
    sqlx::query("UPDATE design_generation_jobs SET payload='{}' WHERE id=$1")
        .bind(job)
        .execute(&app.pool)
        .await
        .unwrap();
    for _ in 0..2 {
        let response = submit_design_result(
            &app,
            &token,
            worker,
            &command,
            "succeeded",
            Some(result.clone()),
            None,
            Some(json!({"input_tokens":30,"output_tokens":10,"cost_micros":20})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    assert_eq!(design_budget_events(&app, project).await, (1, 1));
    let state: (String,String,String,i32) = sqlx::query_as(
        "SELECT j.state,j.failure_code,c.status,j.task_attempts FROM design_generation_jobs j JOIN worker_commands c ON j.command_id=c.id WHERE j.id=$1")
        .bind(job).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        state,
        (
            "failed".into(),
            "generation_plan_unreadable".into(),
            "failed".into(),
            0
        )
    );
    assert_eq!(capture::count_rows(&app.pool, "design_variants").await, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn corrupted_plan_after_claim_cannot_turn_a_worker_error_into_a_task_attempt() {
    let Some(db) = migrated_test_db_or_skip("generation_bad_plan_and_error").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let (_, job, command) =
        start_claimed_design_generation(&app, &member, project, "Edited plan", &token, worker)
            .await;
    sqlx::query("UPDATE design_generation_jobs SET payload=jsonb_set(payload,'{brief}','\"Another brief\"') WHERE id=$1")
        .bind(job).execute(&app.pool).await.unwrap();
    let error = json!({"code":"build_failed","classification":"task","retryable":true,
        "message":"Build did not finish.","details":{}});
    for _ in 0..2 {
        let response = submit_design_result(
            &app,
            &token,
            worker,
            &command,
            "failed",
            None,
            Some(error.clone()),
            Some(json!({"input_tokens":30,"output_tokens":10,"cost_micros":20})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    let state: (String,String,i32,i32,bool) = sqlx::query_as(
        "SELECT failure_code,failure_class,task_attempts,infrastructure_attempts,retryable FROM design_generation_jobs WHERE id=$1")
        .bind(job).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        state,
        (
            "generation_plan_invalid".into(),
            "configuration".into(),
            0,
            0,
            false
        )
    );
    tick(&app).await;
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 1);
    assert_eq!(design_budget_events(&app, project).await, (1, 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn mixed_worker_can_render_when_the_first_generation_requires_another_model() {
    let Some(db) = migrated_test_db_or_skip("generation_mixed_render").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &["worker:register", "worker:claim"],
    )
    .await;
    let kinds = ["design.generate", "design.render"];
    let worker = register_worker_with_kinds(&app, &token, "mixed-preview", &kinds).await;
    sqlx::query("UPDATE roles SET model='example/special' WHERE project_id=$1 AND key='designer'")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let first = create_study(
        &app,
        &member,
        project,
        "Wait",
        Some("Needs a different worker"),
    )
    .await;
    tick(&app).await;
    let second = create_study(&app, &member, project, "Render", Some("Brief")).await;
    let study = serde_json::from_value(second.body["id"].clone()).unwrap();
    let render = request_render(
        &app,
        member.mutation_headers(),
        project,
        study,
        &p406::render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev"),
        None,
    )
    .await;
    assert_eq!(render.status, StatusCode::OK, "{}", render.text);
    let (status, body, _) = claim_worker_with_kinds(&app, &token, worker, &kinds).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["command"]["command_id"],
        render.body["job"]["command_id"]
    );
    assert_eq!(body["command"]["kind"], "design.render");
    let untouched: (String, i32) =
        sqlx::query_as("SELECT state,attempt FROM design_generation_jobs WHERE id=$1")
            .bind(serde_json::from_value::<Uuid>(first.body["generation_job_id"].clone()).unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(untouched, ("queued".into(), 0));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn stale_generation_workers_are_excluded_from_diagnostics_and_claims() {
    let Some(db) = migrated_test_db_or_skip("generation_worker_stale").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let first = create_study(
        &app,
        &member,
        project,
        "Wait",
        Some("Requires current build"),
    )
    .await;
    let study = serde_json::from_value(first.body["id"].clone()).unwrap();
    sqlx::query("UPDATE workers SET stale_build=true,capability_tags=ARRAY['explicit-model-required-v1'] WHERE id=$1")
        .bind(worker).execute(&app.pool).await.unwrap();
    tick(&app).await;
    let list = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/generations"),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        list.body["items"][0]["metadata"]["availability"]["generation"],
        "no_generation_worker"
    );
    assert_eq!(list.body["items"][0]["state"], "queued");
    sqlx::query("UPDATE workers SET capability_tags='{}' WHERE id=$1")
        .bind(worker)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    sqlx::query("UPDATE workers SET stale_build=false WHERE id=$1")
        .bind(worker)
        .execute(&app.pool)
        .await
        .unwrap();
    let (status, body, _) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["command"]["payload"]["study_id"], first.body["id"]);
    assert_eq!(body["command"]["attempt"], 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_lowered_worker_capacity_blocks_a_second_designer_until_a_slot_is_free() {
    let Some(db) = migrated_test_db_or_skip("generation_worker_capacity").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let (_, _, first) =
        start_claimed_design_generation(&app, &member, project, "Working", &token, worker).await;
    sqlx::query("UPDATE workers SET capacity_slots=3,capacity_override=1 WHERE id=$1")
        .bind(worker)
        .execute(&app.pool)
        .await
        .unwrap();
    let second = create_study(&app, &member, project, "Wait", Some("Respect worker limit")).await;
    tick(&app).await;
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    let closed =
        submit_design_result(&app, &token, worker, &first, "cancelled", None, None, None).await;
    assert_eq!(closed.status, StatusCode::OK, "{}", closed.text);
    let (status, body, _) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["command"]["payload"]["study_id"], second.body["id"]);
    assert_eq!(body["command"]["attempt"], 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn retry_checks_plan_integrity_before_reusing_a_failed_generation() {
    let Some(db) = migrated_test_db_or_skip("generation_retry_integrity").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    for (mutation, code) in [
        ("edited", "generation_plan_invalid"),
        ("unreadable", "generation_plan_unreadable"),
    ] {
        let created = create_study(&app, &member, project, mutation, Some("Preserve me")).await;
        let study = serde_json::from_value(created.body["id"].clone()).unwrap();
        let job = fail_generation_infrastructure(&app, &token, worker, study).await;
        let revision: i64 = sqlx::query_scalar(
            "UPDATE design_generation_jobs SET payload=CASE WHEN $2 THEN '{}'::jsonb
                ELSE jsonb_set(payload,'{limits,wall_timeout_ms}','15000') END
             WHERE id=$1 RETURNING study_revision",
        )
        .bind(job)
        .bind(mutation == "unreadable")
        .fetch_one(&app.pool)
        .await
        .unwrap();
        let path = study_child_url(project, study, &format!("/generations/{job}/retry"));
        let post = async |rev: i64| {
            send_json(
                &app,
                Method::POST,
                &path,
                member.mutation_headers(),
                Some(&json!({"expected_revision":rev})),
            )
            .await
        };
        post(revision - 1)
            .await
            .assert_error(StatusCode::CONFLICT, "revision_conflict");
        let retry = post(revision).await;
        assert_eq!(retry.status, StatusCode::CONFLICT, "{}", retry.text);
        let detail = send_json(
            &app,
            Method::GET,
            &p406::study_url(project, study),
            member.read_headers(),
            None,
        )
        .await;
        assert_eq!(detail.body["state"], "generation_failed");
        assert_eq!(detail.body["generation_failure_code"], code);
        assert_eq!(detail.body["generation_retryable"], false);
        assert_eq!(detail.body["brief"], "Preserve me");
        let snapshot: (i32, i32, i32, bool, String) = sqlx::query_as(
            "SELECT attempt,infrastructure_attempts,task_attempts,retryable,failure_class
             FROM design_generation_jobs WHERE id=$1 AND state='failed'",
        )
        .bind(job)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert_eq!(snapshot, (1, 1, 0, false, "configuration".into()));
        tick(&app).await;
    }
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 2);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn replay_of_an_explicit_generation_retry_preserves_revision_and_budget() {
    let Some(db) = migrated_test_db_or_skip("generation_retry_replay").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, member_id, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let first = create_study(&app, &member, project, "Retry", "Same plan".into()).await;
    let study = serde_json::from_value(first.body["id"].clone()).unwrap();
    let job = fail_generation_infrastructure(&app, &token, worker, study).await;
    let path = study_child_url(project, study, &format!("/generations/{job}/retry"));
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM design_studies WHERE id=$1")
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let key = "retry-generation";
    let retry = async |headers: HeaderMap, rev: i64| {
        send_json(
            &app,
            Method::POST,
            &path,
            with_idempotency(headers, key),
            Some(&json!({"expected_revision":rev})),
        )
        .await
    };
    let (left, right) = tokio::join!(
        retry(member.mutation_headers(), revision),
        retry(member.mutation_headers(), revision)
    );
    for response in [&left, &right] {
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["study"]["revision"], revision + 1);
        assert_eq!(response.body["job"]["id"], json!(job));
        assert_eq!(response.body["job"]["state"], "queued");
    }
    assert_ne!(left.body["replayed"], right.body["replayed"]);
    fail_generation_infrastructure(&app, &token, worker, study).await;
    let replay = retry(member.mutation_headers(), revision).await;
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body["job"]["state"], "failed");
    assert_eq!(replay.body["job"]["infrastructure_attempts"], 2);
    // The explicit retry, the supervisor's dispatch and the failure each advance the revision.
    let current: i64 = sqlx::query_scalar("SELECT revision FROM design_studies WHERE id=$1")
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(current, revision + 3);
    assert_eq!(replay.body["study"]["revision"], current);
    retry(member.mutation_headers(), current)
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    let pat = p207::create_pat(
        &app.pool,
        member_id,
        &[project],
        &["design:write"],
        false,
        "retry-write",
    )
    .await;
    retry(p406::pat_headers(&pat), revision)
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 2);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM budget_reservations WHERE status='active'"
        )
        .fetch_one(&app.pool)
        .await
        .unwrap(),
        0
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn closed_schedule_without_a_loop_row_cannot_starve_recovery_or_dispatch() {
    let Some(db) = migrated_test_db_or_skip("generation_closed_page").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, closed, open, owner, _, member, ..) =
        p406::seed_design_project(&app).await;
    for i in 0..51 {
        let response = create_study(
            &app,
            &member,
            closed,
            &format!("Outside schedule {i}"),
            Some("Wait"),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        if i == 0 {
            sqlx::query("DELETE FROM design_generation_jobs WHERE project_id=$1")
                .bind(closed)
                .execute(&app.pool)
                .await
                .unwrap();
        }
    }
    sqlx::query(
        "UPDATE design_generation_jobs SET created_at=now()-interval '1 hour' WHERE project_id=$1",
    )
    .bind(closed)
    .execute(&app.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO project_schedules(project_id,enabled,timezone,windows) VALUES($1,true,'UTC','[]')")
        .bind(closed).execute(&app.pool).await.unwrap();
    // Old projects can have a schedule before the optional loop row is initialized.
    sqlx::query("DELETE FROM project_loops WHERE project_id=$1")
        .bind(closed)
        .execute(&app.pool)
        .await
        .unwrap();
    let eligible = create_study(&app, &owner, open, "Other project", Some("Ready now")).await;
    assert_eq!(eligible.status, StatusCode::OK, "{}", eligible.text);
    tick(&app).await;
    let dispatched: Vec<String> = sqlx::query_scalar(
        "SELECT payload->>'study_id' FROM worker_commands WHERE kind='design.generate'",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(dispatched, vec![eligible.body["id"].as_str().unwrap()]);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM design_generation_jobs WHERE project_id=$1"
        )
        .bind(closed)
        .fetch_one(&app.pool)
        .await
        .unwrap(),
        50
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM budget_reservations WHERE project_id=$1"
        )
        .bind(closed)
        .fetch_one(&app.pool)
        .await
        .unwrap(),
        0
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn generation_replay_is_bound_to_the_author_and_both_revision_preconditions() {
    let Some(db) = migrated_test_db_or_skip("generation_action_identity").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, member_id, _, _, _, project, _, _, manager, member, ..) =
        p406::seed_design_project(&app).await;
    let first = create_study(&app, &member, project, "Retry", "Same plan".into()).await;
    let study = serde_json::from_value(first.body["id"].clone()).unwrap();
    let path = study_child_url(project, study, "/generations");
    let post = async |headers: HeaderMap, expected: u64, if_match: u64| {
        send_json(
            &app,
            Method::POST,
            &path,
            with_idempotency(
                p406::with_if_match(headers, &if_match.to_string()),
                "studio-start",
            ),
            Some(&json!({"expected_revision":expected})),
        )
        .await
    };
    let revision = first.body["revision"].as_u64().unwrap();
    let accepted = post(member.mutation_headers(), revision, revision).await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    tick(&app).await;
    let replay = post(member.mutation_headers(), revision, revision).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["job"]["id"], first.body["generation_job_id"]);
    assert_eq!(replay.body["replayed"], true);
    post(member.mutation_headers(), revision + 1, revision)
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    post(member.mutation_headers(), revision, revision + 1)
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    post(manager.mutation_headers(), revision, revision)
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    let pat = p207::create_pat(
        &app.pool,
        member_id,
        &[project],
        &["design:write"],
        false,
        "write-only",
    )
    .await;
    post(p406::pat_headers(&pat), revision, revision)
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    // A pre-upgrade key has no record of the original conditional headers.
    // Only the original account with read access can recover it, unconditionally.
    let legacy = json!({"project_id":project,"study_id":study,"variant_count":3});
    let hash = p406::sha256_prefixed(&serde_json::to_vec(&legacy).unwrap());
    sqlx::query("UPDATE design_generation_idempotency_keys SET request_hash=$1,response_revision=NULL WHERE project_id=$2")
        .bind(&hash[7..]).bind(project).execute(&app.pool).await.unwrap();
    let old = async |headers| {
        send_json(
            &app,
            Method::POST,
            &path,
            with_idempotency(headers, "studio-start"),
            Some(&json!({})),
        )
        .await
    };
    assert_eq!(old(member.mutation_headers()).await.body["replayed"], true);
    old(manager.mutation_headers())
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    old(p406::pat_headers(&pat))
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    post(member.mutation_headers(), revision + 5, revision + 5)
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 1);
    assert_eq!(
        capture::count_rows(&app.pool, "design_generation_jobs").await,
        1
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn expired_generation_lease_cannot_revive_an_old_revision_or_a_corrupted_plan() {
    let Some(db) = migrated_test_db_or_skip("generation_stale_expiry").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let (old, old_job, _) =
        start_claimed_design_generation(&app, &member, project, "Old revision", &token, worker)
            .await;
    let revision:i64=sqlx::query_scalar(
        "UPDATE design_studies SET state='draft',status='draft',brief='New revision',revision=revision+1,
         generation_job_id=NULL,generation_state=NULL WHERE id=$1 RETURNING revision")
        .bind(old).fetch_one(&app.pool).await.unwrap();
    sqlx::query("UPDATE worker_commands SET lease_expires_at=now()-interval '1 minute' WHERE status='running'")
        .execute(&app.pool).await.unwrap();
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    let detail = send_json(
        &app,
        Method::GET,
        &p406::study_url(project, old),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.body["state"], "draft");
    assert_eq!(detail.body["revision"], revision);
    assert_eq!(detail.body["brief"], "New revision");
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT state FROM design_generation_jobs WHERE id=$1")
            .bind(old_job)
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        "cancelled"
    );
    let (_, broken, _) =
        start_claimed_design_generation(&app, &member, project, "Bad plan", &token, worker).await;
    sqlx::query("UPDATE design_generation_jobs SET payload='{}' WHERE id=$1")
        .bind(broken)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE worker_commands SET lease_expires_at=now()-interval '1 minute' WHERE status='running'")
        .execute(&app.pool).await.unwrap();
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    let state:(String,String,i32,i32,bool)=sqlx::query_as(
        "SELECT failure_class,failure_code,infrastructure_attempts,task_attempts,retryable FROM design_generation_jobs WHERE id=$1")
        .bind(broken).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        state,
        (
            "configuration".into(),
            "generation_plan_unreadable".into(),
            0,
            0,
            false
        )
    );
    tick(&app).await;
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 2);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM budget_reservations WHERE status='active'"
        )
        .fetch_one(&app.pool)
        .await
        .unwrap(),
        0
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_result_for_an_outdated_study_revision_cannot_restore_an_old_failure() {
    let Some(db) = migrated_test_db_or_skip("generation_stale_result").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let (study, job, command) = start_claimed_design_generation(
        &app,
        &member,
        project,
        "Edited during generation",
        &token,
        worker,
    )
    .await;
    let revision:i64=sqlx::query_scalar(
        "UPDATE design_studies SET state='draft',status='draft',brief='Changed',revision=revision+1,
         generation_job_id=NULL,generation_state=NULL WHERE id=$1 RETURNING revision")
        .bind(study).fetch_one(&app.pool).await.unwrap();
    for _ in 0..2 {
        let result = submit_design_result(
            &app,
            &token,
            worker,
            &command,
            "failed",
            None,
            Some(
                json!({"code":"worker_offline","classification":"infrastructure","retryable":true,
                "message":"Connection lost.","details":{}}),
            ),
            Some(json!({"input_tokens":30,"output_tokens":10,"cost_micros":20})),
        )
        .await;
        assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    }
    let detail = send_json(
        &app,
        Method::GET,
        &p406::study_url(project, study),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.body["state"], "draft");
    assert_eq!(detail.body["revision"], revision);
    assert!(detail.body["generation_job_id"].is_null());
    let snapshot:(String,i32,i32,bool,String)=sqlx::query_as(
        "SELECT j.state,j.infrastructure_attempts,j.task_attempts,j.retryable,c.status FROM design_generation_jobs j
         JOIN worker_commands c ON c.id=j.command_id WHERE j.id=$1")
        .bind(job).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        snapshot,
        ("cancelled".into(), 0, 0, false, "cancelled".into())
    );
    assert_eq!(design_budget_events(&app, project).await, (1, 1));
    db.cleanup().await.unwrap();
}
