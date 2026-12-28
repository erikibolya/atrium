//! Agent and manual renderer timeouts are independent, including during recovery.
use super::*;
use atrium_contracts::worker::{DEFAULT_AGENT_TIMEOUT_MS, MAX_AGENT_TIMEOUT_MS};
use atrium_server::supervisor::SupervisorConfig;

async fn agent_setting(app: &TestApp, project: Uuid, value: Value) {
    sqlx::query(
        "UPDATE projects SET settings=jsonb_set(settings,'{agent_timeout_ms}',$2) WHERE id=$1",
    )
    .bind(project)
    .bind(value)
    .execute(&app.pool)
    .await
    .unwrap();
}

async fn saved_job(app: &TestApp, id: Uuid) -> (String, Value) {
    sqlx::query_as("SELECT plan_hash,payload FROM design_generation_jobs WHERE id=$1")
        .bind(id)
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn automatic_generation_freezes_the_agent_limit_and_a_new_request_reads_the_new_setting() {
    let Some(db) = migrated_test_db_or_skip("design_limit").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let new_study = create_study(&app, &member, project, "Limits", Some("Large preview")).await;
    assert_eq!(new_study.status, StatusCode::OK, "{}", new_study.text);
    let study = serde_json::from_value(new_study.body["id"].clone()).unwrap();
    let original = serde_json::from_value(new_study.body["generation_job_id"].clone()).unwrap();
    let plan = saved_job(&app, original).await;
    assert_eq!(
        plan.1["limits"]["wall_timeout_ms"],
        DEFAULT_AGENT_TIMEOUT_MS
    );
    assert_eq!(plan.1["limits"]["max_artifacts"], 200);
    agent_setting(&app, project, json!(1_234_567)).await;
    assert_eq!(
        fail_generation_infrastructure(&app, &token, worker, study).await,
        original
    );
    let original_command: Value = sqlx::query_scalar(
        "SELECT c.payload FROM worker_commands c JOIN design_generation_jobs j ON j.command_id=c.id WHERE j.id=$1")
        .bind(original).fetch_one(&app.pool).await.unwrap();
    assert_eq!(original_command["limits"], plan.1["limits"]);
    let retry = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, &format!("/generations/{original}/retry")),
        member.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    assert_eq!(retry.body["job"]["limits"], plan.1["limits"]);
    assert_eq!(
        fail_generation_infrastructure(&app, &token, worker, study).await,
        original
    );
    assert_eq!(saved_job(&app, original).await, plan);
    let requested = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        member.mutation_headers(),
        Some(&json!({"variant_count":2})),
    )
    .await;
    assert_eq!(requested.status, StatusCode::OK, "{}", requested.text);
    assert_eq!(
        requested.body["job"]["limits"]["wall_timeout_ms"],
        1_234_567
    );
    let fresh = serde_json::from_value(requested.body["job"]["id"].clone()).unwrap();
    assert_ne!(original, fresh);
    assert_eq!(
        saved_job(&app, fresh).await.1["limits"],
        requested.body["job"]["limits"]
    );
    agent_setting(&app, project, json!(180_000)).await;
    tick(&app).await;
    let (status, body, text) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(body["command"]["payload"]["job_id"], json!(fresh));
    assert_eq!(
        body["command"]["payload"]["limits"],
        requested.body["job"]["limits"]
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn invalid_overrides_fall_back_to_the_server_and_manual_render_stays_at_three_minutes() {
    let Some(db) = migrated_test_db_or_skip("design_limit_cap").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, _, member, ..) = p406::seed_design_project(&app).await;
    for (value, expected) in [
        (json!(0), DEFAULT_AGENT_TIMEOUT_MS),
        (json!("900000"), DEFAULT_AGENT_TIMEOUT_MS),
        (json!(MAX_AGENT_TIMEOUT_MS + 1), DEFAULT_AGENT_TIMEOUT_MS),
        (json!(1), 1),
        (json!(MAX_AGENT_TIMEOUT_MS), MAX_AGENT_TIMEOUT_MS),
    ] {
        agent_setting(&app, project, value.clone()).await;
        let new_study = create_study(&app, &member, project, "Timeout", Some("Preview")).await;
        assert_eq!(new_study.status, StatusCode::OK, "{}", new_study.text);
        let study = serde_json::from_value(new_study.body["id"].clone()).unwrap();
        let job = serde_json::from_value(new_study.body["generation_job_id"].clone()).unwrap();
        assert_eq!(
            saved_job(&app, job).await.1["limits"]["wall_timeout_ms"],
            expected,
            "{value}"
        );
        let mut render =
            p406::render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
        render.limits.as_mut().unwrap().wall_timeout_ms = 180_001;
        let denied = request_render(
            &app,
            member.mutation_headers(),
            project,
            study,
            &render,
            None,
        )
        .await;
        denied.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(denied.text.contains("/limits/wall_timeout_ms"));
        assert_eq!(
            capture::count_rows(&app.pool, "design_render_jobs").await,
            0
        );
    }
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn supervisor_recovers_missing_jobs_with_the_configured_server_timeout() {
    let Some(db) = migrated_test_db_or_skip("design_limit_supervisor").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, _, member, ..) = p406::seed_design_project(&app).await;
    let created = create_study(&app, &member, project, "Recovery", Some("Preview")).await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study: Uuid = serde_json::from_value(created.body["id"].clone()).unwrap();
    sqlx::query("DELETE FROM design_generation_jobs WHERE study_id=$1")
        .bind(study)
        .execute(&app.pool)
        .await
        .unwrap();
    let config = atrium_server::ServerConfig::from_lookup(|var| match var {
        atrium_server::config::DATABASE_URL_ENV => Some(db.url().to_owned()),
        atrium_server::config::AGENT_TIMEOUT_MS_ENV => Some("1200123".to_owned()),
        _ => None,
    })
    .unwrap();
    let service = SupervisorService::with_config(
        app.pool.clone(),
        SupervisorConfig::from_server_config(&config),
    );
    service.tick(OffsetDateTime::now_utc()).await.unwrap();
    let listed = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/generations"),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
    assert_eq!(listed.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        listed.body["items"][0]["limits"]["wall_timeout_ms"],
        1_200_123
    );
    db.cleanup().await.expect("cleanup");
}
