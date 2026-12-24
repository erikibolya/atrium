use super::{
    Method, Row, StatusCode, Uuid, capture, claim_worker_with_kinds,
    configure_priced_design_budget, create_agent_token, json, migrated_test_db_or_skip, p406,
    register_worker_with_kinds, request_render, sample_variant, send_json, study_child_url,
    submit_design_result, tick,
};

#[tokio::test]
async fn cancel_capture_task_with_claimed_generation() {
    cancel_capture("design.generate", true).await;
}

#[tokio::test]
async fn cancel_capture_task_with_claimed_render() {
    cancel_capture("design.render", true).await;
}

#[tokio::test]
async fn cancel_capture_task_before_generation_dispatch() {
    cancel_capture("design.generate", false).await;
}

async fn cancel_capture(kind: &str, claim: bool) {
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
    assert_eq!(row.get::<String, _>("round_state"), "failed");
    assert_eq!(
        row.get::<String, _>("study_state"),
        if generation {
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
