use super::{
    Method, Row, StatusCode, Uuid, capture, claim_worker_with_kinds,
    configure_priced_design_budget, create_agent_token, json, migrated_test_db_or_skip, p406,
    register_worker_with_kinds, request_render, sample_variant, send_json, study_child_url,
    submit_design_result, tick,
};

#[tokio::test]
async fn manual_render_cannot_bypass_a_required_capture_on_replay_retry_or_claim() {
    let Some(db) = migrated_test_db_or_skip("capture_render_required").await else {
        return;
    };
    let app = capture::default_app(&db);
    let (_, manager, _, _, _, _, project, _, _, session, ..) =
        p406::seed_design_project(&app).await;
    let upload = capture::upload_capture(
        &app,
        project,
        &session.mutation_headers(),
        &capture::screenshot_metadata(320, 200, vec![]),
        Some(&capture::png_bytes(320, 200, 0)),
        None,
        None,
        "required.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
    let source = &upload.body["capture"];
    let asset: Uuid = serde_json::from_value(source["media"]["artifact_id"].clone()).unwrap();
    let created = send_json(
        &app,
        Method::POST,
        &p406::design_url(project, "/studies"),
        session.mutation_headers(),
        Some(
            &json!({"title":"Required source","brief":"Keep this design",
            "source_capture":{"capture_id":source["id"],"round_id":source["round_id"]}}),
        ),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = serde_json::from_value(created.body["id"].clone()).unwrap();
    let plan = p406::render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
    let expire = async |expired: bool| {
        sqlx::query("UPDATE artifacts SET retention_until=CASE WHEN $2 THEN now()-interval '1 minute' ELSE NULL END WHERE id=$1")
            .bind(asset).bind(expired).execute(&app.pool).await.unwrap();
    };
    let render = async |headers| {
        request_render(&app, headers, project, study, &plan, Some("capture-render")).await
    };
    let pat = super::p207::create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:write", "design:read"],
        false,
        "design-only",
    )
    .await;
    render(p406::pat_headers(&pat))
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    expire(true).await;
    assert_eq!(
        render(session.mutation_headers()).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 0);
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT state FROM design_generation_jobs WHERE study_id=$1"
        )
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .unwrap(),
        "queued"
    );
    expire(false).await;
    let first = render(session.mutation_headers()).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let job = first.body["job"]["id"].as_str().unwrap();
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &[
            "worker:register",
            "worker:claim",
            "worker:result",
            "worker:lease",
        ],
    )
    .await;
    let worker =
        register_worker_with_kinds(&app, &token, "capture-renderer", &["design.render"]).await;
    let command = p406::claim_design_render(&app, &token, worker).await;
    let failed = p406::send_command_result(
        &app,
        &token,
        worker,
        &command,
        "failed",
        None,
        Some(
            json!({"code":"sandbox_start_failed","classification":"infrastructure","retryable":true,
            "message":"Sandbox not available.","details":{}}),
        ),
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    let retry = async || {
        send_json(
            &app,
            Method::POST,
            &study_child_url(project, study, &format!("/renders/{job}/retry")),
            super::with_idempotency(session.mutation_headers(), "capture-render-retry"),
            Some(&json!({})),
        )
        .await
    };
    expire(true).await;
    assert_eq!(
        render(session.mutation_headers()).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(retry().await.status, StatusCode::NOT_FOUND);
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 1);
    expire(false).await;
    assert_eq!(retry().await.status, StatusCode::OK);
    expire(true).await;
    assert_eq!(retry().await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        claim_worker_with_kinds(&app, &token, worker, &["design.render"])
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let closed:bool=sqlx::query_scalar("SELECT j.state='failed' AND j.failure_class='configuration'
        AND j.failure_code='capture_unavailable' AND NOT j.retryable AND j.task_attempts=0 AND j.infrastructure_attempts=1
        AND c.status='cancelled' AND c.worker_id IS NULL AND s.state='brief_approved'
        AND s.brief='Keep this design' FROM design_render_jobs j JOIN worker_commands c ON c.id=j.command_id
        JOIN design_studies s ON j.study_id=s.id WHERE j.id::text=$1")
        .bind(job).fetch_one(&app.pool).await.unwrap();
    assert!(closed);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_capture_expiring_after_claim_blocks_publication_and_keeps_the_usage_receipt() {
    expire_capture_after_claim(Delivery::WorkerError).await;
}

#[tokio::test]
async fn expired_capture_rejects_an_otherwise_complete_result_and_replays_its_receipt() {
    expire_capture_after_claim(Delivery::Success).await;
}

#[tokio::test]
async fn expired_capture_during_lease_recovery_settles_only_late_usage() {
    expire_capture_after_claim(Delivery::LostLease).await;
}

#[derive(Clone, Copy, PartialEq)]
enum Delivery {
    Success,
    WorkerError,
    LostLease,
}

async fn expire_capture_after_claim(delivery: Delivery) {
    let name = match delivery {
        Delivery::Success => "capture_lost_during_success",
        Delivery::WorkerError => "capture_lost_during_generation",
        Delivery::LostLease => "capture_lost_during_lease_recovery",
    };
    let Some(db) = migrated_test_db_or_skip(name).await else {
        return;
    };
    let app = capture::default_app(&db);
    let (_, manager, _, _, _, _, project, _, owner, ..) = p406::seed_design_project(&app).await;
    configure_priced_design_budget(&app.pool, project).await;
    let upload = capture::upload_capture(
        &app,
        project,
        &owner.mutation_headers(),
        &capture::screenshot_metadata(320, 200, vec![]),
        Some(&capture::png_bytes(320, 200, 0)),
        None,
        None,
        "required.png",
        Some("image/png"),
    )
    .await;
    let source = &upload.body["capture"];
    let asset: Uuid = serde_json::from_value(source["media"]["artifact_id"].clone()).unwrap();
    let created = send_json(
        &app,
        Method::POST,
        &p406::design_url(project, "/studies"),
        owner.mutation_headers(),
        Some(
            &json!({"title":"Required source","brief":"Still available at claim",
            "source_capture":{"capture_id":source["id"],"round_id":source["round_id"]}}),
        ),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let (token, worker) = super::register_generation_worker_token(&app, manager, project).await;
    tick(&app).await;
    let (status, body, text) = super::claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = &body["command"];
    let usage = json!({"input_tokens":30,"output_tokens":10,"cost_micros":20});
    let (outcome, result, error) = if delivery == Delivery::WorkerError {
        let error = json!({"code":"timeout","classification":"infrastructure","retryable":true,
            "message":"Timed out after starting the model","details":{"ai_usage":{"design_generation":{
            "input_tokens":30,"output_tokens":10,"cost_micros":20,"cost_known":true,"tokens_known":true}}}});
        ("failed", None, Some(error))
    } else {
        let job = command["payload"]["job_id"].as_str().unwrap();
        let uploads = super::upload_variant_previews(&app, &token, command).await;
        let result = super::manifest_result(
            command,
            &uploads,
            &"a".repeat(40),
            &format!("atrium/task-design-{job}"),
            &"b".repeat(40),
        );
        ("succeeded", Some(result), None)
    };
    sqlx::query("UPDATE artifacts SET retention_until=now()-interval '1 minute' WHERE id=$1")
        .bind(asset)
        .execute(&app.pool)
        .await
        .unwrap();
    if delivery == Delivery::LostLease {
        sqlx::query("UPDATE worker_commands SET lease_expires_at=now()-interval '1 minute' WHERE status='running'")
            .execute(&app.pool).await.unwrap();
        assert_eq!(
            super::claim_generation(&app, &token, worker).await.0,
            StatusCode::NO_CONTENT
        );
        assert_eq!(capture::count_rows(&app.pool, "spend_ledger").await, 0);
        let released: bool =
            sqlx::query_scalar("SELECT status='released' FROM budget_reservations")
                .fetch_one(&app.pool)
                .await
                .unwrap();
        assert!(released);
    }
    for submission in 0..2 {
        let reported = submit_design_result(
            &app,
            &token,
            worker,
            command,
            outcome,
            result.clone(),
            error.clone(),
            result.as_ref().map(|_| usage.clone()),
        )
        .await;
        if delivery == Delivery::LostLease {
            reported.assert_error(StatusCode::CONFLICT, "lease_lost");
        } else {
            assert_eq!(reported.status, StatusCode::OK, "{}", reported.text);
            assert_eq!(
                reported.header("x-atrium-idempotent-replay") == Some("true"),
                submission == 1
            );
        }
    }
    let saved: (String, String) =
        sqlx::query_as("SELECT status,result->>'status' FROM worker_commands")
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(saved.0, "failed");
    assert_eq!(
        saved.1,
        if delivery == Delivery::Success {
            "succeeded"
        } else {
            "failed"
        }
    );
    let status:(String,String,i32,i32,bool)=sqlx::query_as(
        "SELECT failure_class,failure_code,infrastructure_attempts,task_attempts,retryable FROM design_generation_jobs")
        .fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        status,
        (
            "configuration".into(),
            "capture_unavailable".into(),
            0,
            0,
            false
        )
    );
    let usage: Vec<(i64, i64, i64)> =
        sqlx::query_as("SELECT tokens_in,tokens_out,cost_micros FROM spend_ledger")
            .fetch_all(&app.pool)
            .await
            .unwrap();
    assert_eq!(usage, vec![(30, 10, 20)]);
    assert_eq!(super::design_budget_events(&app, project).await, (1, 1));
    let closed: bool = sqlx::query_scalar(
        "SELECT s.state='generation_failed' AND s.brief='Still available at claim'
        AND s.generation_failure_code='capture_unavailable' AND r.state='failed'
        AND NOT EXISTS (SELECT FROM budget_reservations WHERE status='active')
        FROM design_studies s JOIN design_rounds r ON r.study_id=s.id",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(closed);
    tick(&app).await;
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 1);
    assert_eq!(capture::count_rows(&app.pool, "design_variants").await, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn cancel_capture_task_with_claimed_generation() {
    cancel_capture("design.generate", true, false).await;
}

#[tokio::test]
async fn cancel_capture_task_with_claimed_render() {
    cancel_capture("design.render", true, false).await;
}

#[tokio::test]
async fn cancel_capture_task_before_generation_dispatch() {
    cancel_capture("design.generate", false, false).await;
}

#[tokio::test]
async fn task_cancellation_stops_superseded_work_without_rewriting_later_edits() {
    for kind in ["design.generate", "design.render"] {
        cancel_capture(kind, true, true).await;
    }
}

async fn cancel_capture(kind: &str, claim: bool, superseded: bool) {
    let Some(db) = migrated_test_db_or_skip("cancel_capture_design").await else {
        return;
    };
    let app = capture::default_app(&db);
    let (_, manager, _, _, _, _, project, _, session, ..) = p406::seed_design_project(&app).await;
    configure_priced_design_budget(&app.pool, project).await;
    let uploaded = capture::upload_capture(
        &app,
        project,
        &session.mutation_headers(),
        &capture::screenshot_metadata(320, 200, vec![]),
        Some(&capture::png_bytes(320, 200, 0)),
        None,
        None,
        "study.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(uploaded.status, StatusCode::OK, "{}", uploaded.text);
    let capture = uploaded.body["capture"]["id"].as_str().unwrap();
    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{capture}/task"),
        session.mutation_headers(),
        Some(&json!({"title":"Study from screenshot","kind":"design_study"})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let task = Uuid::parse_str(created.body["task"]["id"].as_str().unwrap()).unwrap();
    let study: Uuid = sqlx::query_scalar("SELECT id FROM design_studies WHERE task_id=$1")
        .bind(task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let approved = p406::approve_brief(&app, &session, project, study, None).await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    let generation = kind == "design.generate";
    let requested = if generation {
        send_json(
            &app,
            Method::POST,
            &study_child_url(project, study, "/generations"),
            session.mutation_headers(),
            Some(&json!({"variant_count":2})),
        )
        .await
    } else {
        request_render(
            &app,
            session.mutation_headers(),
            project,
            study,
            &p406::render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev"),
            None,
        )
        .await
    };
    assert_eq!(requested.status, StatusCode::OK, "{}", requested.text);
    let job = Uuid::parse_str(requested.body["job"]["id"].as_str().unwrap()).unwrap();
    if !claim {
        let cancelled = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/tasks/{task}/cancel"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
        tick(&app).await;
        let state: (String, bool, Option<Uuid>, i64) = sqlx::query_as(
            "SELECT state,retryable,command_id,(SELECT count(*) FROM worker_commands WHERE task_id=$2) \
             FROM design_generation_jobs WHERE id=$1",
        ).bind(job).bind(task).fetch_one(&app.pool).await.unwrap();
        assert_eq!(state, ("cancelled".into(), false, None, 0));
        db.cleanup().await.unwrap();
        return;
    }
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &[
            "worker:register",
            "worker:claim",
            "worker:lease",
            "worker:events",
            "worker:result",
        ],
    )
    .await;
    let worker = register_worker_with_kinds(&app, &token, "capture-worker", &[kind]).await;
    tick(&app).await;
    let (status, body, text) = claim_worker_with_kinds(&app, &token, worker, &[kind]).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = &body["command"];
    assert_eq!(command["kind"], kind);
    let id = Uuid::parse_str(command["command_id"].as_str().unwrap()).unwrap();
    let original:(String,i64)=sqlx::query_as(
        "SELECT r.state,s.revision FROM design_rounds r JOIN design_studies s ON s.id=r.study_id WHERE s.id=$1")
        .bind(study).fetch_one(&app.pool).await.unwrap();
    if superseded {
        sqlx::query("UPDATE design_studies SET revision=revision+1, state='draft',status='draft',brief='New brief'
            WHERE id=$1").bind(study).execute(&app.pool).await.unwrap();
    }
    let mut revision = None;
    for _ in 0..2 {
        let cancelled = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/tasks/{task}/cancel"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
        assert_eq!(cancelled.body["task"]["status"], "cancelled");
        assert_eq!(cancelled.body["task"]["attempts_used"], 0);
        let current = cancelled.body["task"]["revision"].as_i64().unwrap();
        assert_eq!(*revision.get_or_insert(current), current);
    }
    tick(&app).await;
    let row = sqlx::query(
        "SELECT c.id, c.status, c.lease_token_hash IS NOT NULL AS retained, s.state AS study_state, \
         j.id AS job, j.state, j.retryable, j.task_attempts, j.infrastructure_attempts, \
         r.state AS round_state FROM worker_commands c \
         JOIN design_studies s ON s.task_id=c.task_id AND s.project_id=c.project_id \
         JOIN (SELECT id,study_id,round_id,command_id,state,retryable,task_attempts,infrastructure_attempts FROM design_generation_jobs \
               UNION ALL SELECT id,study_id,round_id,command_id,state,retryable,task_attempts,infrastructure_attempts FROM design_render_jobs) j \
           ON j.study_id=s.id AND j.command_id=c.id JOIN design_rounds r ON r.id=j.round_id AND r.study_id=s.id \
         WHERE c.task_id=$1 AND s.id=$2"
    ).bind(task).bind(study).fetch_all(&app.pool).await.unwrap();
    assert_eq!(row.len(), 1);
    let row = &row[0];
    assert_eq!(row.get::<Uuid, _>("id"), id);
    assert_eq!(row.get::<Uuid, _>("job"), job);
    assert_eq!(row.get::<String, _>("status"), "cancelled");
    assert_eq!(row.get::<String, _>("state"), "cancelled");
    if superseded {
        let current: (String, i64) =
            sqlx::query_as("SELECT brief,revision FROM design_studies WHERE id=$1")
                .bind(study)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        assert_eq!(current, ("New brief".into(), original.1 + 1), "{kind}");
        assert_eq!(row.get::<String, _>("round_state"), original.0);
    } else {
        assert_eq!(row.get::<String, _>("round_state"), "failed");
    }
    assert_eq!(
        row.get::<String, _>("study_state"),
        if superseded {
            "draft"
        } else if generation {
            "generation_failed"
        } else {
            "brief_approved"
        }
    );
    assert!(!row.get::<bool, _>("retryable"));
    assert_eq!(row.get::<i32, _>("task_attempts"), 0);
    assert_eq!(row.get::<i32, _>("infrastructure_attempts"), 0);
    assert_eq!(row.get::<bool, _>("retained"), generation);
    assert_eq!(
        claim_worker_with_kinds(&app, &token, worker, &[kind])
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    if generation {
        let reservation: String = sqlx::query_scalar(
            "SELECT status FROM budget_reservations WHERE design_generation_job_id=$1",
        )
        .bind(job)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert_eq!(reservation, "released");
        let error = json!({"code":"cancelled","classification":"infrastructure","retryable":false,
            "message":"cancelled after model started","details":{"ai_usage":{"design_generation":{
                "input_tokens":30,"output_tokens":10,"cost_micros":20,"cost_known":true,"tokens_known":true}}}});
        let mut wrong = command.clone();
        wrong["lease_token"] = json!(Uuid::now_v7().to_string());
        let denied = submit_design_result(
            &app,
            &token,
            worker,
            &wrong,
            "failed",
            None,
            Some(error.clone()),
            None,
        )
        .await;
        assert_ne!(denied.status, StatusCode::OK);
        let charged: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM spend_ledger WHERE design_generation_job_id=$1)",
        )
        .bind(job)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert!(!charged);
        for _ in 0..2 {
            let late = submit_design_result(
                &app,
                &token,
                worker,
                command,
                "failed",
                None,
                Some(error.clone()),
                None,
            )
            .await;
            assert_ne!(late.status, StatusCode::OK);
        }
        let usage: Vec<(i64,i64,i64)> = sqlx::query_as(
            "SELECT tokens_in,tokens_out,cost_micros FROM spend_ledger WHERE design_generation_job_id=$1")
            .bind(job).fetch_all(&app.pool).await.unwrap();
        assert_eq!(usage, vec![(30, 10, 20)]);
    }
    db.cleanup().await.unwrap();
}
