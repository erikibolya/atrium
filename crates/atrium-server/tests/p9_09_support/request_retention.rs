//! A screenshot can expire while a human request is waiting for its last write.
//! Exercise the public endpoints, including which idempotency receipts survive.
use super::*;
use support::db::{during_write, expire_during_write};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Create,
    Join,
    Generate,
    RetryGeneration,
    Render,
    RetryRender,
    Cancel,
    Edit,
    Comment,
}

#[tokio::test]
async fn capture_expiring_during_creation_rolls_back_the_study_and_receipt() {
    delayed_request(Action::Create).await;
}

#[tokio::test]
async fn capture_expiring_during_join_cannot_acknowledge_the_job() {
    delayed_request(Action::Join).await;
}

#[tokio::test]
async fn capture_expiring_during_generation_request_keeps_the_failed_attempt() {
    delayed_request(Action::Generate).await;
}

#[tokio::test]
async fn capture_expiring_during_generation_retry_keeps_the_failed_attempt() {
    delayed_request(Action::RetryGeneration).await;
}

#[tokio::test]
async fn capture_expiring_during_manual_render_keeps_the_original_generation() {
    delayed_request(Action::Render).await;
}

#[tokio::test]
async fn capture_expiring_during_render_retry_cannot_create_a_second_command() {
    delayed_request(Action::RetryRender).await;
}

#[tokio::test]
async fn delayed_generation_cancel_requires_the_original_active_session() {
    delayed_request(Action::Cancel).await;
}

#[tokio::test]
async fn delayed_brief_edit_cannot_cancel_generation_after_logout() {
    delayed_request(Action::Edit).await;
}

#[tokio::test]
async fn delayed_study_comment_requires_the_original_active_session() {
    delayed_request(Action::Comment).await;
}

async fn snapshot(pool: &PgPool) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_array(
            (SELECT jsonb_agg(to_jsonb(s) ORDER BY id) FROM design_studies s),
            (SELECT jsonb_agg(to_jsonb(r) ORDER BY id) FROM design_rounds r),
            (SELECT jsonb_agg(to_jsonb(j) ORDER BY id) FROM design_generation_jobs j),
            (SELECT jsonb_agg(to_jsonb(j) ORDER BY id) FROM design_render_jobs j),
            (SELECT jsonb_agg(jsonb_build_array(id,status,attempt) ORDER BY id) FROM worker_commands),
            (SELECT count(*) FROM budget_reservations),
            (SELECT count(*) FROM design_generation_idempotency_keys),
            (SELECT count(*) FROM visual_idempotency_keys),
            (SELECT count(*) FROM design_comments),
            (SELECT count(*) FROM events WHERE type LIKE 'design.%'),
            (SELECT count(*) FROM audit_events WHERE action LIKE 'design.%'))",
    ).fetch_one(pool).await.unwrap()
}

async fn delayed_request(action: Action) {
    let Some(db) = migrated_test_db_or_skip("delayed_design_request").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let (owner, _, _, _, _, _, project, _, session, ..) = p406::seed_design_project(&app).await;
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
    let create = p406::design_url(project, "/studies");
    let payload = json!({"title":"Short retention","brief":"Keep the selected notes",
        "source_capture":{"capture_id":source["id"],"round_id":source["round_id"]}});
    let mut table = "audit_events";
    let (path, body) = if action == Action::Create {
        (create, payload)
    } else {
        let response = send_json(
            &app,
            Method::POST,
            &create,
            session.mutation_headers(),
            Some(&payload),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let study = serde_json::from_value(response.body["id"].clone()).unwrap();
        let url = |suffix: &str| study_child_url(project, study, suffix);
        match action {
            Action::Join => {
                table = "design_generation_idempotency_keys";
                (url("/generations"), json!({}))
            }
            Action::Generate | Action::RetryGeneration => {
                let (token, worker) = register_generation_worker_token(&app, owner, project).await;
                let job = fail_generation_infrastructure(&app, &token, worker, study).await;
                if action == Action::Generate {
                    (url("/generations"), json!({"variant_count":2}))
                } else {
                    (url(&format!("/generations/{job}/retry")), json!({}))
                }
            }
            Action::Render | Action::RetryRender => {
                let plan = p406::render_request(
                    vec![sample_variant("desktop", "Desktop", 1440, 900)],
                    "dev",
                );
                if action == Action::Render {
                    (url("/renders"), serde_json::to_value(&plan).unwrap())
                } else {
                    let render = request_render(
                        &app,
                        session.mutation_headers(),
                        project,
                        study,
                        &plan,
                        None,
                    )
                    .await;
                    assert_eq!(render.status, StatusCode::OK, "{}", render.text);
                    let job = render.body["job"]["id"].as_str().unwrap();
                    let token = create_agent_token(
                        &app.pool,
                        owner,
                        project,
                        &[
                            "worker:register",
                            "worker:claim",
                            "worker:result",
                            "worker:lease",
                        ],
                    )
                    .await;
                    let worker = register_worker_with_kinds(
                        &app,
                        &token,
                        "retry-renderer",
                        &["design.render"],
                    )
                    .await;
                    let command = p406::claim_design_render(&app, &token, worker).await;
                    let failed = p406::send_command_result(&app,&token,worker,&command,"failed",None,
                        Some(json!({"code":"sandbox_start_failed","classification":"infrastructure","retryable":true,
                            "message":"Sandbox not available.","details":{}}))).await;
                    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
                    (url(&format!("/renders/{job}/retry")), json!({}))
                }
            }
            Action::Cancel => {
                let job = response.body["generation_job_id"].as_str().unwrap();
                (url(&format!("/generations/{job}/cancel")), json!({}))
            }
            Action::Edit => (
                p406::study_url(project, study),
                json!({"brief":"Revised notes","expected_revision":response.body["revision"]}),
            ),
            Action::Comment => (url("/comments"), json!({"body":"Review this layout."})),
            Action::Create => unreachable!(),
        }
    };
    let before = snapshot(&app.pool).await;
    let logout = matches!(action, Action::Cancel | Action::Edit | Action::Comment);
    let method = if action == Action::Edit {
        Method::PATCH
    } else {
        Method::POST
    };
    let request = async || {
        send_json(
            &app,
            method.clone(),
            &path,
            with_idempotency(session.mutation_headers(), "delayed-human-request"),
            Some(&body),
        )
        .await
    };
    if logout {
        let rejected = during_write(&app.pool, table, request(), async {
            sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
                .bind(owner)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        })
        .await;
        assert_eq!(rejected.status, StatusCode::UNAUTHORIZED);
    } else {
        let rejected = expire_during_write(&app.pool, &clock, asset, table, request()).await;
        assert_eq!(rejected.status, StatusCode::CONFLICT);
    }
    assert_eq!(snapshot(&app.pool).await, before);
    if !logout {
        sqlx::query("UPDATE artifacts SET retention_until=NULL WHERE id=$1")
            .bind(asset)
            .execute(&app.pool)
            .await
            .unwrap();
        let accepted = request().await;
        assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
        assert_eq!(accepted.body["replayed"] == true, action == Action::Join);
        let after = snapshot(&app.pool).await;
        assert_ne!(before, after);
        let replay = request().await;
        assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
        assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
        assert_eq!(snapshot(&app.pool).await, after);
    }
    db.cleanup().await.unwrap();
}
