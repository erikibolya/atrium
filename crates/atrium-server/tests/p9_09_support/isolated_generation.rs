//! A manager can run one queued preview while the implementation queue stays on hold.

use super::*;
use atrium_server::queue::{QueueActor, QueueService, QueueTaskRequest};

fn selection(study: &Value, revision: i64, until: OffsetDateTime) -> Value {
    let ms = i64::try_from(until.unix_timestamp_nanos() / 1_000_000).unwrap();
    json!({
        "expected_revision": revision,
        "only_generation": {
            "job_id": study["generation_job_id"],
            "study_revision": study["revision"],
        },
        "deadline_at": atrium_contracts::time::Timestamp::from_unix_millis(ms).unwrap(),
    })
}

async fn action(
    app: &TestApp,
    project: Uuid,
    headers: HeaderMap,
    action: &str,
    body: Value,
) -> p207::TestResponse {
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/{action}"),
        headers,
        Some(&body),
    )
    .await
}

async fn read_loop(app: &TestApp, project: Uuid, headers: HeaderMap) -> Value {
    let response = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/loop"),
        headers,
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body
}

async fn availability(app: &TestApp, session: &p207::Session, study: &Value) -> Value {
    let response = send_json(
        app,
        Method::GET,
        &format!(
            "/api/v1/projects/{}/design/studies/{}/generations",
            study["project_id"].as_str().unwrap(),
            study["id"].as_str().unwrap()
        ),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body["items"][0]["metadata"]["availability"].clone()
}

#[tokio::test]
async fn capture_expiring_during_preview_selection_cannot_start_the_project() {
    delayed_selection("capture").await;
}

#[tokio::test]
async fn capture_removed_during_preview_selection_cannot_start_the_project() {
    delayed_selection("removed").await;
}

#[tokio::test]
async fn delayed_preview_selection_rejects_an_expired_start_window() {
    delayed_selection("deadline").await;
}

#[tokio::test]
async fn delayed_preview_selection_requires_the_original_active_session() {
    delayed_selection("session").await;
}

async fn delayed_selection(mode: &str) {
    let Some(db) = migrated_test_db_or_skip("delayed_preview_selection").await else {
        return;
    };
    let base = OffsetDateTime::now_utc();
    let clock = Arc::new(ManualClock::new(base));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let (_, _, _, _, _, _, project, _, session, ..) = p406::seed_design_project(&app).await;
    let stopped = action(
        &app,
        project,
        session.mutation_headers(),
        "stop",
        json!({"expected_revision":1}),
    )
    .await;
    assert_eq!(stopped.status, StatusCode::OK);
    let upload = capture::upload_capture(
        &app,
        project,
        &session.mutation_headers(),
        &capture::screenshot_metadata(320, 200, vec![]),
        Some(&capture::png_bytes(320, 200, 0)),
        None,
        None,
        "selected.png",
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
            &json!({"title":"Short retention","brief":"Keep the selected notes",
            "source_capture":{"capture_id":source["id"],"round_id":source["round_id"]}}),
        ),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let until = base + Duration::minutes(5);
    let request = action(
        &app,
        project,
        session.mutation_headers(),
        "resume",
        selection(&created.body, 2, until),
    );
    let response = if mode == "capture" {
        support::db::expire_during_write(&app.pool, &clock, asset, "audit_events", request).await
    } else {
        support::db::during_write(&app.pool, "audit_events", request, async {
            if mode == "removed" {
                let _lost = app.lose_blob(asset).await;
            } else if mode == "deadline" {
                clock.set(until);
            } else {
                sqlx::query("UPDATE sessions SET revoked_at=now() WHERE revoked_at IS NULL")
                    .execute(&app.pool)
                    .await
                    .unwrap();
            }
        })
        .await
    };
    assert_eq!(
        response.status,
        if mode == "session" {
            StatusCode::UNAUTHORIZED
        } else {
            StatusCode::CONFLICT
        },
        "{}",
        response.text
    );
    let intact:bool=sqlx::query_scalar(
        "SELECT state='stopped' AND revision=2 AND only_generation_job_id IS NULL AND deadline_at IS NULL
            AND NOT EXISTS(SELECT FROM budget_reservations WHERE project_id=$1)
            AND NOT EXISTS(SELECT FROM worker_commands WHERE project_id=$1)
            AND NOT EXISTS(SELECT FROM audit_events WHERE project_id=$1 AND action='loop.updated' AND metadata->>'state'='active')
         FROM project_loops WHERE project_id=$1")
        .bind(project).fetch_one(&app.pool).await.unwrap();
    assert!(intact);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn scanning_project_drains_leaves_paused_preview_resume_available() {
    let Some(db) = migrated_test_db_or_skip("paused_preview_drain_scan").await else {
        return;
    };
    let now = OffsetDateTime::now_utc();
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, _, _, _, _, _, project, _, session, ..) = p406::seed_design_project(&app).await;
    let paused = action(
        &app,
        project,
        session.mutation_headers(),
        "pause",
        json!({"expected_revision":1}),
    )
    .await;
    assert_eq!(paused.status, StatusCode::OK, "{}", paused.text);
    let mut scan = app.pool.begin().await.unwrap();
    let drained = atrium_server::supervisor::evaluate_project_drains_in_tx(&mut scan, now)
        .await
        .unwrap();
    assert_eq!(drained.len(), 0);
    // Keep the planner's transaction open until the separate HTTP request
    // has finished. The paused project has no drain state to reconcile.
    let until = selection(&Value::Null, 2, now + Duration::minutes(5))["deadline_at"].clone();
    let resumed = action(
        &app,
        project,
        session.mutation_headers(),
        "resume",
        json!({"expected_revision":2,"resume_all_tasks":true,"deadline_at":until}),
    )
    .await;
    scan.commit().await.unwrap();
    assert_eq!(resumed.status, StatusCode::OK, "{}", resumed.text);
    let saved = read_loop(&app, project, session.read_headers()).await;
    assert_eq!(saved["state"], "active");
    assert_eq!(saved["revision"], 3);
    assert_eq!(saved["deadline_at"], until);
    let updates: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id=$1 AND type='loop.updated'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(updates, 2);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn explicit_whole_queue_resume_always_requires_a_session_revision_and_deadline() {
    let Some(db) = migrated_test_db_or_skip("delayed_full_queue").await else {
        return;
    };
    let base = OffsetDateTime::now_utc();
    let clock = Arc::new(ManualClock::new(base));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock);
    let (owner, _, _, _, _, _, project, _, session, ..) = p406::seed_design_project(&app).await;
    let stopped = action(
        &app,
        project,
        session.mutation_headers(),
        "stop",
        json!({"expected_revision":1}),
    )
    .await;
    assert_eq!(stopped.status, StatusCode::OK);
    let pat = p207::create_pat(
        &app.pool,
        owner,
        &[project],
        &["project:write", "task:read"],
        false,
        "loop",
    )
    .await;
    let body = |minutes: i64| {
        json!({"expected_revision":2,"resume_all_tasks":true,
        "deadline_at":selection(&Value::Null,2,base+Duration::minutes(minutes))["deadline_at"]})
    };
    let valid = body(15);
    let denied = action(&app, project, pat_headers(&pat), "resume", valid.clone()).await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);
    for mut bad in [
        body(0),
        body(61),
        json!({"expected_revision":2,"resume_all_tasks":true}),
        valid.clone(),
    ] {
        if bad == valid {
            bad.as_object_mut().unwrap().remove("expected_revision");
        }
        let response = action(&app, project, session.mutation_headers(), "resume", bad).await;
        assert_eq!(response.status, StatusCode::CONFLICT, "{}", response.text);
    }
    let held = read_loop(&app, project, session.read_headers()).await;
    assert_eq!(held["revision"], 2);
    assert_eq!(held["state"], "stopped");
    let active = action(
        &app,
        project,
        session.mutation_headers(),
        "resume",
        valid.clone(),
    )
    .await;
    assert_eq!(active.status, StatusCode::OK, "{}", active.text);
    let saved = read_loop(&app, project, session.read_headers()).await;
    assert_eq!(saved["state"], "active");
    assert_eq!(saved["deadline_at"], valid["deadline_at"]);
    assert_eq!(saved["revision"], 3);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn only_the_selected_generation_runs_and_the_project_pauses_after_success() {
    let Some(db) = migrated_test_db_or_skip("one_preview").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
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
    let kinds = ["run_task", "design.generate", "design.render"];
    let worker = register_worker_with_kinds(&app, &token, "preview-worker", &kinds).await;
    let held = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id,project_id,title,role_key,status)
        VALUES ($1,$2,'Previously queued','programmer','ready')",
    )
    .bind(held)
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    QueueService::new(app.pool.clone())
        .queue_task(&QueueTaskRequest {
            task_id: held,
            expected_revision: None,
            payload: None,
            priority: Some(999_999),
            actor: QueueActor::User(manager),
            now: OffsetDateTime::now_utc(),
        })
        .await
        .unwrap();
    let previous = create_study(&app, &member, project, "Earlier", Some("Leave queued.")).await;
    assert_eq!(previous.status, StatusCode::OK);
    let render = create_study(&app, &member, project, "Render", Some("Render a page.")).await;
    let render_id = serde_json::from_value(render.body["id"].clone()).unwrap();
    let render = request_render(
        &app,
        admin.mutation_headers(),
        project,
        render_id,
        &p406::render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev"),
        Some("isolated-render"),
    )
    .await;
    assert_eq!(render.status, StatusCode::OK, "{}", render.text);
    tick(&app).await;
    let held_sql =
        "SELECT id,kind,status,attempt FROM worker_commands WHERE project_id=$1 ORDER BY kind,id";
    let before: Vec<(Uuid, String, String, i32)> = sqlx::query_as(held_sql)
        .bind(project)
        .fetch_all(&app.pool)
        .await
        .unwrap();
    assert_eq!(before.len(), 3);
    let stop = action(
        &app,
        project,
        admin.mutation_headers(),
        "stop",
        json!({"expected_revision":1}),
    )
    .await;
    assert_eq!(stop.status, StatusCode::OK, "{}", stop.text);
    let selected = create_study(&app, &member, project, "Header", Some("Align the roster.")).await;
    let later = create_study(&app, &member, project, "Another", Some("Keep waiting.")).await;
    assert_eq!(selected.status, StatusCode::OK, "{}", selected.text);
    assert_eq!(later.status, StatusCode::OK);
    let job = &selected.body["generation_job_id"];
    assert!(job.is_string());
    let waiting = availability(&app, &admin, &selected.body).await;
    assert_eq!(waiting["generation"], "loop_paused");
    assert_eq!(waiting["loop_revision"], 2);
    let request = selection(
        &selected.body,
        2,
        OffsetDateTime::now_utc() + Duration::minutes(15),
    );
    let response = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        request.clone(),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["only_generation_job_id"], *job);
    assert_eq!(response.body["deadline_at"], request["deadline_at"]);
    assert_eq!(response.body["state"], "active");
    let duplicate = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        request.clone(),
    )
    .await;
    assert_eq!(duplicate.status, StatusCode::CONFLICT);
    assert_eq!(
        availability(&app, &member, &later.body).await["generation"],
        "generation_only"
    );
    let detail = send_json(
        &app,
        Method::GET,
        &p406::study_url(project, render_id),
        admin.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        detail.body["render_availability"]["gate"],
        "generation_only"
    );
    let chosen = availability(&app, &member, &selected.body).await;
    assert_eq!(chosen["selected"], true);
    assert_eq!(chosen["generation"], "awaiting_claim");
    let later_task = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id,project_id,title,role_key,status)
        VALUES ($1,$2,'Another task','programmer','ready')",
    )
    .bind(later_task)
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    tick(&app).await;
    tick(&app).await;
    for kind in ["run_task", "design.render"] {
        let (status, _, text) = claim_worker_with_kinds(&app, &token, worker, &[kind]).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
    }
    let (status, body, text) = claim_worker_with_kinds(&app, &token, worker, &kinds).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = &body["command"];
    assert_eq!(command["kind"], "design.generate");
    assert_eq!(command["payload"]["job_id"], *job);
    assert_eq!(command["payload"]["brief"], "Align the roster.");
    let uploads = upload_variant_previews(&app, &token, command).await;
    let manifest = manifest_result(
        command,
        &uploads,
        &"a".repeat(40),
        &format!("atrium/task-design-{}", job.as_str().unwrap()),
        &"b".repeat(40),
    );
    let result = submit_design_result(
        &app,
        &token,
        worker,
        command,
        "succeeded",
        Some(manifest),
        None,
        None,
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    assert_eq!(
        claim_worker_with_kinds(&app, &token, worker, &kinds)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    tick(&app).await;
    let paused = read_loop(&app, project, admin.read_headers()).await;
    assert_eq!(paused["state"], "paused");
    assert_eq!(paused["only_generation_job_id"], *job);
    assert_eq!(paused["revision"], 4);
    let after: Vec<(Uuid, String, String, i32)> = sqlx::query_as(held_sql)
        .bind(project)
        .fetch_all(&app.pool)
        .await
        .unwrap();
    assert_eq!(after.len(), before.len() + 1);
    assert!(before.iter().all(|row| after.contains(row)));
    let saved:bool = sqlx::query_scalar(
        "SELECT s.state='variants_ready' AND s.selected_variant_id IS NULL AND j.state='succeeded' AND j.attempt=1
           AND NOT EXISTS (SELECT FROM runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=$1)
           AND EXISTS (SELECT FROM audit_events a WHERE a.project_id=$1 AND a.action='loop.updated'
                AND a.metadata->>'only_generation_job_id'=j.id::text AND a.metadata->>'state'='active')
           AND NOT EXISTS (SELECT FROM budget_reservations b JOIN design_generation_jobs other
                ON b.design_generation_job_id=other.id WHERE other.study_id=$3)
         FROM design_generation_jobs j JOIN design_studies s ON s.id=j.study_id WHERE j.project_id=$1 AND j.id=$2")
        .bind(project).bind(serde_json::from_value::<Uuid>(job.clone()).unwrap())
        .bind(serde_json::from_value::<Uuid>(later.body["id"].clone()).unwrap())
        .fetch_one(&app.pool).await.unwrap();
    assert!(saved);
    for deadline in [
        Value::Null,
        selection(
            &later.body,
            4,
            OffsetDateTime::now_utc() - Duration::minutes(1),
        )["deadline_at"]
            .clone(),
        selection(
            &later.body,
            4,
            OffsetDateTime::now_utc() + Duration::minutes(62),
        )["deadline_at"]
            .clone(),
    ] {
        let response = action(
            &app,
            project,
            admin.mutation_headers(),
            "resume",
            json!({"expected_revision":4,"resume_all_tasks":true,"deadline_at":deadline}),
        )
        .await;
        assert_eq!(response.status, StatusCode::CONFLICT, "{}", response.text);
    }
    let restored = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        json!({"expected_revision":4,"resume_all_tasks":true,"deadline_at":request["deadline_at"]}),
    )
    .await;
    assert_eq!(restored.status, StatusCode::OK);
    assert!(restored.body["only_generation_job_id"].is_null());
    assert_eq!(restored.body["deadline_at"], request["deadline_at"]);
    assert_eq!(restored.body["revision"], 5);
    let reread = read_loop(&app, project, admin.read_headers()).await;
    assert_eq!(reread["deadline_at"], request["deadline_at"]);
    assert_eq!(reread["state"], "active");
    assert!(reread["only_generation_job_id"].is_null() && reread["only_task_id"].is_null());
    assert_eq!(
        claim_generation(&app, &token, worker).await.1["command"]["payload"]["study_id"],
        previous.body["id"]
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn generation_selection_rechecks_permissions_revisions_and_the_absolute_claim_deadline() {
    let Some(db) = migrated_test_db_or_skip("preview_window").await else {
        return;
    };
    let base = OffsetDateTime::now_utc();
    let clock = Arc::new(ManualClock::new(base));
    let app = TestApp::with_clock(&db, 1024 * 1024, clock.clone());
    let (_, manager, _, _, _, _, project, other, owner, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let paused = action(
        &app,
        project,
        admin.mutation_headers(),
        "pause",
        json!({"expected_revision":1}),
    )
    .await;
    assert_eq!(paused.status, StatusCode::OK);
    let study = create_study(&app, &member, project, "Isolated", Some("Preview")).await;
    let foreign = create_study(&app, &owner, other, "Other", Some("Private")).await;
    let until = base + Duration::minutes(5);
    let valid = selection(&study.body, 2, until);
    let pat = p207::create_pat(
        &app.pool,
        manager,
        &[project],
        &[
            "project:read",
            "project:write",
            "task:read",
            "design:read",
            "design:write",
            "artifact:read",
            "capture:read",
        ],
        false,
        "no interactive approval",
    )
    .await;
    for headers in [
        admin.read_headers(),
        member.mutation_headers(),
        pat_headers(&pat),
    ] {
        let refused = action(&app, project, headers, "resume", valid.clone()).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
    }
    let mut stale = valid.clone();
    stale["only_generation"]["study_revision"] = json!(999);
    let mut all = valid.clone();
    all["resume_all_tasks"] = json!(true);
    let mut task = valid.clone();
    task["only_task_id"] = json!(Uuid::now_v7());
    for invalid in [
        stale,
        all,
        task,
        selection(&study.body, 1, until),
        selection(&study.body, 2, base),
        selection(&study.body, 2, base + Duration::days(2)),
        selection(&foreign.body, 2, until),
        json!({"expected_revision":2,"only_generation":valid["only_generation"]}),
        json!({"deadline_at":valid["deadline_at"],"only_generation":valid["only_generation"]}),
    ] {
        let refused = action(&app, project, admin.mutation_headers(), "resume", invalid).await;
        assert!(
            matches!(refused.status, StatusCode::NOT_FOUND | StatusCode::CONFLICT),
            "{}",
            refused.text
        );
    }
    let unchanged = read_loop(&app, project, admin.read_headers()).await;
    assert_eq!(unchanged["revision"], 2);
    assert_eq!(unchanged["state"], "paused");
    let accepted = action(&app, project, admin.mutation_headers(), "resume", valid).await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    tick_at(&app, base).await;
    let narrow = p207::create_pat(
        &app.pool,
        manager,
        &[project],
        &["project:read"],
        true,
        "loop only",
    )
    .await;
    assert!(
        read_loop(&app, project, pat_headers(&narrow)).await["only_generation_job_id"].is_null()
    );
    let mut lock = app.pool.begin().await.unwrap();
    sqlx::query("SELECT project_id FROM project_loops WHERE project_id=$1 FOR UPDATE")
        .bind(project)
        .fetch_one(lock.as_mut())
        .await
        .unwrap();
    assert_eq!(
        tokio::time::timeout(
            std::time::Duration::from_secs(3),
            claim_generation(&app, &token, worker)
        )
        .await
        .unwrap()
        .0,
        StatusCode::NO_CONTENT
    );
    lock.rollback().await.unwrap();
    let mut editing = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM design_studies WHERE project_id=$1 FOR UPDATE")
        .bind(project)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let pending = claim_generation(&app, &token, worker);
    tokio::pin!(pending);
    tokio::select! {
        _=&mut pending => panic!("worker skipped the selected study lock"),
        ()=wait_for_lock_wait(&app.pool,"FROM design_studies",Some(false),"selected study") => {}
    }
    clock.set(until);
    editing.rollback().await.unwrap();
    assert_eq!(
        pending.await.0,
        StatusCode::NO_CONTENT,
        "claim crossed the deadline while waiting"
    );
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    tick_at(&app, until).await;
    let stopped = read_loop(&app, project, admin.read_headers()).await;
    assert_eq!(stopped["stop_reason"], "deadline");
    assert_eq!(
        stopped["only_generation_job_id"],
        study.body["generation_job_id"]
    );
    let refused = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        json!({"expected_revision":4}),
    )
    .await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    let untouched: bool = sqlx::query_scalar("SELECT j.attempt=0 AND c.status='queued' AND c.worker_id IS NULL
        FROM design_generation_jobs j JOIN worker_commands c ON c.id=j.command_id WHERE j.project_id=$1")
        .bind(project).fetch_one(&app.pool).await.unwrap();
    assert!(untouched);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn stopping_or_cancelling_a_selected_preview_cannot_implicitly_restart_it_or_the_queue() {
    let Some(db) = migrated_test_db_or_skip("preview_stop").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let pat = p207::create_pat(
        &app.pool,
        manager,
        &[project],
        &[
            "project:read",
            "project:write",
            "task:read",
            "design:read",
            "design:write",
        ],
        false,
        "operator",
    )
    .await;
    let paused = action(
        &app,
        project,
        admin.mutation_headers(),
        "pause",
        json!({"expected_revision":1}),
    )
    .await;
    assert_eq!(paused.status, StatusCode::OK);
    let first = create_study(&app, &member, project, "Selected", Some("One only")).await;
    let other = create_study(&app, &member, project, "Keep held", Some("Wait")).await;
    let job = &first.body["generation_job_id"];
    let until = OffsetDateTime::now_utc() + Duration::minutes(10);
    let start = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        selection(&first.body, 2, until),
    )
    .await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.text);
    tick(&app).await;
    let stop = action(
        &app,
        project,
        admin.mutation_headers(),
        "stop",
        json!({"expected_revision":3}),
    )
    .await;
    assert_eq!(stop.status, StatusCode::OK);
    for headers in [pat_headers(&pat), admin.mutation_headers()] {
        let resume = action(
            &app,
            project,
            headers,
            "resume",
            json!({"expected_revision":4}),
        )
        .await;
        assert_eq!(resume.status, StatusCode::CONFLICT, "{}", resume.text);
        assert_eq!(
            claim_generation(&app, &token, worker).await.0,
            StatusCode::NO_CONTENT
        );
    }
    let elevate = action(
        &app,
        project,
        pat_headers(&pat),
        "resume",
        json!({"expected_revision":4,"resume_all_tasks":true,
               "deadline_at":selection(&first.body,4,until)["deadline_at"]}),
    )
    .await;
    assert_eq!(elevate.status, StatusCode::FORBIDDEN, "{}", elevate.text);
    // Dispatch has recorded the command and advanced the study revision.
    let stale = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        selection(&first.body, 4, until),
    )
    .await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    let study: Uuid = serde_json::from_value(first.body["id"].clone()).unwrap();
    let latest = send_json(
        &app,
        Method::GET,
        &p406::study_url(project, study),
        admin.read_headers(),
        None,
    )
    .await;
    assert_eq!(latest.status, StatusCode::OK);
    let start = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        selection(&latest.body, 4, until),
    )
    .await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.text);
    let cancelled = send_json(
        &app,
        Method::POST,
        &study_child_url(
            project,
            study,
            &format!("/generations/{}/cancel", job.as_str().unwrap()),
        ),
        member.mutation_headers(),
        Some(&json!({"expected_revision":latest.body["revision"]})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    tick(&app).await;
    tick(&app).await;
    let paused = read_loop(&app, project, admin.read_headers()).await;
    assert_eq!(paused["state"], "paused");
    assert_eq!(paused["only_generation_job_id"], *job);
    assert_eq!(paused["revision"], 6);
    let stale = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        selection(&first.body, 6, until),
    )
    .await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    let held: bool = sqlx::query_scalar(
        "SELECT state='queued' AND attempt=0 AND command_id IS NULL
         AND NOT EXISTS (SELECT FROM worker_commands WHERE project_id=$1 AND status <> 'cancelled')
         FROM design_generation_jobs WHERE project_id=$1 AND id::text=$2",
    )
    .bind(project)
    .bind(other.body["generation_job_id"].as_str().unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(held);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn preview_selection_and_checkout_publication_are_mutually_exclusive() {
    use atrium_server::updates::{
        CheckoutSyncService, ClaimCheckoutSyncRequest, EnqueueCheckoutSyncRequest,
    };
    let Some(db) = migrated_test_db_or_skip("preview_sync").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let (_, worker) = register_generation_worker_token(&app, manager, project).await;
    let task = Uuid::now_v7();
    let run = Uuid::now_v7();
    let merge = "a".repeat(40);
    sqlx::query(
        "UPDATE projects SET repository_url='https://git.example.test/org/repo.git' WHERE id=$1",
    )
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO tasks(id,project_id,title,status) VALUES($1,$2,'Earlier approved work','done')")
        .bind(task).bind(project).execute(&app.pool).await.unwrap();
    sqlx::query("INSERT INTO runs(id,task_id,attempt_number,status,merge_commit) VALUES ($1,$2,1,'succeeded',$3)")
        .bind(run).bind(task).bind(&merge).execute(&app.pool).await.unwrap();
    let now = OffsetDateTime::now_utc();
    let sync = CheckoutSyncService::new(app.pool.clone());
    sync.enqueue(&EnqueueCheckoutSyncRequest {
        project_id: project,
        task_id: Some(task),
        run_id: run,
        merge_commit: merge,
        actor: QueueActor::User(manager),
        now,
    })
    .await
    .unwrap();
    let claim = async || {
        sync.claim_next(&ClaimCheckoutSyncRequest {
            worker_id: worker,
            allowed_project_ids: vec![project],
            now: OffsetDateTime::now_utc(),
        })
        .await
        .unwrap()
    };
    let preview = create_study(
        &app,
        &member,
        project,
        "Selected",
        Some("Just this preview"),
    )
    .await;
    let until = now + Duration::minutes(15);
    for (name, body) in [
        ("pause", json!({"expected_revision":1})),
        ("resume", selection(&preview.body, 2, until)),
    ] {
        let response = action(&app, project, admin.mutation_headers(), name, body).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    assert!(
        claim().await.is_none(),
        "a preview is not permission to publish a branch"
    );
    let stop = action(
        &app,
        project,
        admin.mutation_headers(),
        "stop",
        json!({"expected_revision":3}),
    )
    .await;
    assert_eq!(stop.status, StatusCode::OK);
    assert!(claim().await.is_none());
    let unrestricted = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        json!({"expected_revision":4,"resume_all_tasks":true,
               "deadline_at":selection(&preview.body,4,until)["deadline_at"]}),
    )
    .await;
    assert_eq!(unrestricted.status, StatusCode::OK);
    assert_eq!(claim().await.unwrap().job.attempt, 1);
    let pause = action(
        &app,
        project,
        admin.mutation_headers(),
        "pause",
        json!({"expected_revision":5}),
    )
    .await;
    assert_eq!(pause.status, StatusCode::OK);
    let refuse = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        selection(&preview.body, 6, until),
    )
    .await;
    assert_eq!(refuse.status, StatusCode::CONFLICT);
    assert_eq!(
        read_loop(&app, project, admin.read_headers()).await["revision"],
        6
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn concurrent_preview_claims_issue_one_lease_and_keep_the_second_study_on_hold() {
    let Some(db) = migrated_test_db_or_skip("preview_concurrent").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let (a, first) = register_generation_worker_token(&app, manager, project).await;
    let b = create_agent_token(
        &app.pool,
        manager,
        project,
        &[
            "worker:register",
            "worker:claim",
            "worker:lease",
            "worker:result",
        ],
    )
    .await;
    let second = register_worker_with_kinds(&app, &b, "preview-peer", &["design.generate"]).await;
    configure_priced_design_budget(&app.pool, project).await;
    let earlier = create_study(&app, &member, project, "Earlier", Some("Do not start")).await;
    let preview = create_study(&app, &member, project, "Selected", Some("Only one")).await;
    let until = OffsetDateTime::now_utc() + Duration::minutes(15);
    for (name, body) in [
        ("pause", json!({"expected_revision":1})),
        ("resume", selection(&preview.body, 2, until)),
    ] {
        let response = action(&app, project, admin.mutation_headers(), name, body).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    tick(&app).await;
    let (one, two) = tokio::join!(
        claim_generation(&app, &a, first),
        claim_generation(&app, &b, second)
    );
    let mut responses = [one, two];
    responses.sort_by_key(|r| r.0.as_u16());
    assert_eq!(responses[0].0, StatusCode::OK, "{}", responses[0].2);
    assert_eq!(responses[1].0, StatusCode::NO_CONTENT, "{}", responses[1].2);
    assert_eq!(
        responses[0].1["command"]["payload"]["job_id"],
        preview.body["generation_job_id"]
    );
    let held: bool = sqlx::query_scalar(
        "SELECT state='queued' AND attempt=0 AND command_id IS NULL
         AND (SELECT count(*) FROM worker_commands WHERE project_id=$1)=1
         AND (SELECT count(*) FROM budget_reservations WHERE project_id=$1 AND status='active')=1
         FROM design_generation_jobs WHERE project_id=$1 AND id::text=$2",
    )
    .bind(project)
    .bind(earlier.body["generation_job_id"].as_str().unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(held);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn damaged_selected_preview_releases_only_its_own_reservation_and_pauses() {
    let Some(db) = migrated_test_db_or_skip("preview_command_owner").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    configure_priced_design_budget(&app.pool, project).await;
    let kept = create_study(&app, &member, project, "Earlier", Some("Keep held")).await;
    let other: Uuid = serde_json::from_value(kept.body["generation_job_id"].clone()).unwrap();
    let chosen = create_study(&app, &member, project, "Selected", Some("One only")).await;
    let id: Uuid = serde_json::from_value(chosen.body["id"].clone()).unwrap();
    let job: Uuid = serde_json::from_value(chosen.body["generation_job_id"].clone()).unwrap();
    tick(&app).await;
    let selected = send_json(
        &app,
        Method::GET,
        &p406::study_url(project, id),
        admin.read_headers(),
        None,
    )
    .await;
    assert_eq!(selected.status, StatusCode::OK);
    for (name, body) in [
        ("pause", json!({"expected_revision":1})),
        (
            "resume",
            selection(
                &selected.body,
                2,
                OffsetDateTime::now_utc() + Duration::minutes(10),
            ),
        ),
    ] {
        let response = action(&app, project, admin.mutation_headers(), name, body).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    let (own, foreign): (Uuid, Uuid) = sqlx::query_as(
        "SELECT a.command_id,b.command_id FROM design_generation_jobs a
            JOIN design_generation_jobs b ON b.id=$2 WHERE a.id=$1",
    )
    .bind(job)
    .bind(other)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE design_generation_jobs SET command_id=$2 WHERE id=$1")
        .bind(job)
        .bind(foreign)
        .execute(&app.pool)
        .await
        .unwrap();
    let (status, _, _) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    tick(&app).await;
    let paused = read_loop(&app, project, admin.read_headers()).await;
    assert_eq!(paused["state"], "paused");
    assert_eq!(paused["only_generation_job_id"], json!(job));
    let safe: bool = sqlx::query_scalar(
        "SELECT a.state='failed' AND a.command_id=$3 AND a.failure_code='generation_plan_invalid'
             AND a.attempt=0 AND c.status='cancelled' AND b.state='queued' AND b.command_id=$4
             AND b.attempt=0 AND d.status='queued'
             AND NOT EXISTS(SELECT FROM budget_reservations WHERE design_generation_job_id=a.id AND status='active')
             AND EXISTS(SELECT FROM budget_reservations WHERE design_generation_job_id=b.id AND status='active')
             AND NOT EXISTS(SELECT FROM worker_commands WHERE lease_id IS NOT NULL)
         FROM design_generation_jobs a JOIN design_generation_jobs b ON b.id=$2
         JOIN worker_commands c ON c.id=$3 JOIN worker_commands d ON d.id=$4 WHERE a.id=$1",
    ).bind(job).bind(other).bind(own).bind(foreign).fetch_one(&app.pool).await.unwrap();
    assert!(safe);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_disappearing_selection_never_makes_the_next_job_eligible() {
    let Some(db) = migrated_test_db_or_skip("preview_missing").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let paused = action(
        &app,
        project,
        admin.mutation_headers(),
        "pause",
        json!({"expected_revision":1}),
    )
    .await;
    assert_eq!(paused.status, StatusCode::OK);
    let first = create_study(&app, &member, project, "Selected", Some("One only")).await;
    let later = create_study(&app, &member, project, "Keep held", Some("Wait")).await;
    let until = OffsetDateTime::now_utc() + Duration::minutes(10);
    let start = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        selection(&first.body, 2, until),
    )
    .await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.text);
    // Simulate retention of the project after the selected study is removed.
    let deleted = sqlx::query("DELETE FROM design_studies WHERE id::text=$1 AND project_id=$2")
        .bind(first.body["id"].as_str().unwrap())
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(deleted.rows_affected(), 1);
    tick(&app).await;
    tick(&app).await;
    let paused = read_loop(&app, project, admin.read_headers()).await;
    assert_eq!(paused["state"], "paused");
    assert_eq!(
        paused["only_generation_job_id"],
        first.body["generation_job_id"]
    );
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    let held: bool = sqlx::query_scalar(
        "SELECT state='queued' AND attempt=0 AND command_id IS NULL
        AND NOT EXISTS (SELECT FROM worker_commands WHERE project_id=$1)
        FROM design_generation_jobs WHERE project_id=$1 AND id::text=$2",
    )
    .bind(project)
    .bind(later.body["generation_job_id"].as_str().unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(held);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn an_infrastructure_failure_does_not_authorize_another_generation_attempt() {
    let Some(db) = migrated_test_db_or_skip("preview_lease").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let study = create_study(&app, &member, project, "One", Some("Preview")).await;
    let study_id: Uuid = serde_json::from_value(study.body["id"].clone()).unwrap();
    let until = OffsetDateTime::now_utc() + Duration::minutes(15);
    for (name, body) in [
        ("pause", json!({"expected_revision":1})),
        ("resume", selection(&study.body, 2, until)),
    ] {
        let result = action(&app, project, admin.mutation_headers(), name, body).await;
        assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    }
    let job = fail_generation_infrastructure(&app, &token, worker, study_id).await;
    // A user could request a retry before the supervisor sees the failure. It reuses the job ID.
    let retry = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study_id, &format!("/generations/{job}/retry")),
        member.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    tick(&app).await;
    tick(&app).await;
    let paused = read_loop(&app, project, admin.read_headers()).await;
    assert_eq!(paused["state"], "paused");
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    let state: bool = sqlx::query_scalar(
        "SELECT attempt=1 AND task_attempts=0 AND infrastructure_attempts=1
        AND state='queued' AND command_id IS NULL AND
        (SELECT count(*) FROM worker_commands WHERE project_id=$1 AND kind='design.generate')=1
        FROM design_generation_jobs WHERE id=$2",
    )
    .bind(project)
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(state);
    // A second attempt needs the current versions and a separate confirmation.
    let study = send_json(
        &app,
        Method::GET,
        &p406::study_url(project, study_id),
        admin.read_headers(),
        None,
    )
    .await;
    assert_eq!(study.status, StatusCode::OK, "{}", study.text);
    let again = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        selection(&study.body, paused["revision"].as_i64().unwrap(), until),
    )
    .await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.text);
    tick(&app).await;
    let (status, body, text) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(body["command"]["payload"]["job_id"], json!(job));
    let attempts: (i32, i32) = sqlx::query_as(
        "SELECT pl.generation_attempts_used,j.attempt FROM project_loops pl
         JOIN design_generation_jobs j ON j.id=pl.only_generation_job_id WHERE pl.project_id=$1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(attempts, (1, 2));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn selected_preview_precedes_a_full_queue_and_dispatch_position_commits_with_the_tick() {
    let Some(db) = migrated_test_db_or_skip("preview_dispatch_atomicity").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, scoped, ordinary, owner, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let paused = action(
        &app,
        scoped,
        admin.mutation_headers(),
        "pause",
        json!({"expected_revision":1}),
    )
    .await;
    assert_eq!(paused.status, StatusCode::OK);
    let mut jobs: Vec<Uuid> = Vec::new();
    let mut last = Value::Null;
    for i in 0..51 {
        let earlier = create_study(
            &app,
            &owner,
            ordinary,
            &format!("Earlier {i}"),
            Some("Generate."),
        )
        .await;
        assert_eq!(earlier.status, StatusCode::OK, "{}", earlier.text);
        jobs.push(serde_json::from_value(earlier.body["generation_job_id"].clone()).unwrap());
        last = earlier.body;
    }
    sqlx::query(
        "UPDATE design_generation_jobs SET created_at=now()-interval '2 hours'
                    +array_position($1,id)*interval '1 second' WHERE id=ANY($1)",
    )
    .bind(&jobs)
    .execute(&app.pool)
    .await
    .unwrap();
    let selected = create_study(
        &app,
        &member,
        scoped,
        "Priority preview",
        Some("Just this one."),
    )
    .await;
    assert_eq!(selected.status, StatusCode::OK);
    let selected_id: Uuid =
        serde_json::from_value(selected.body["generation_job_id"].clone()).unwrap();
    let now = OffsetDateTime::now_utc();
    let resumed = action(
        &app,
        scoped,
        admin.mutation_headers(),
        "resume",
        selection(&selected.body, 2, now + Duration::minutes(10)),
    )
    .await;
    assert_eq!(resumed.status, StatusCode::OK, "{}", resumed.text);
    let supervisor = SupervisorService::new(app.pool.clone());
    let cursor =
        async || {
            sqlx::query_as::<_,(bool,Uuid,Uuid)>(
            "SELECT selected,after_id,through_id FROM design_dispatch_cursors ORDER BY selected"
        ).fetch_all(&app.pool).await.unwrap()
        };
    let issued = async || {
        sqlx::query_scalar::<_, Uuid>(
            "SELECT j.id FROM design_generation_jobs j
            JOIN worker_commands c ON j.command_id=c.id AND c.status='queued'
            JOIN budget_reservations b ON b.design_generation_job_id=j.id AND b.status='active'
            ORDER BY j.created_at,j.id",
        )
        .fetch_all(&app.pool)
        .await
        .unwrap()
    };
    // Fail at cursor publication, after reserving and issuing work. None
    // of the attempted writes should be visible to the restarted scheduler.
    sqlx::query(
        "ALTER TABLE design_dispatch_cursors ADD CONSTRAINT interrupt_tick CHECK(selected)",
    )
    .execute(&app.pool)
    .await
    .unwrap();
    assert!(supervisor.tick(now).await.is_err());
    assert_eq!(cursor().await, Vec::<(bool, Uuid, Uuid)>::new());
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 0);
    assert_eq!(
        capture::count_rows(&app.pool, "budget_reservations").await,
        0
    );
    sqlx::query("ALTER TABLE design_dispatch_cursors DROP CONSTRAINT interrupt_tick")
        .execute(&app.pool)
        .await
        .unwrap();
    let mut busy = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM design_generation_jobs WHERE id=$1 FOR UPDATE")
        .bind(jobs[0])
        .fetch_one(busy.as_mut())
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(10), tick_at(&app, now))
        .await
        .expect("unrelated dispatch waited on the first job");
    let mut expected = jobs[1..50].to_vec();
    expected.push(selected_id);
    assert_eq!(issued().await, expected);
    assert_eq!(cursor().await, [(false, jobs[49], jobs[50])]);
    busy.commit().await.unwrap();
    supervisor
        .start_deploy_drain(now, None, None, None)
        .await
        .unwrap();
    let tail = serde_json::from_value(last["id"].clone()).unwrap();
    let cancelled = send_json(
        &app,
        Method::POST,
        &study_child_url(ordinary, tail, &format!("/generations/{}/cancel", jobs[50])),
        owner.mutation_headers(),
        Some(&json!({"expected_revision":last["revision"]})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    tick_at(&app, now).await;
    assert_eq!(issued().await, expected);
    assert_eq!(cursor().await, [(false, jobs[49], jobs[50])]);
    supervisor.resume_deploy_drain(now, None).await.unwrap();
    // The entire unvisited tail disappeared. Wrap in this tick and issue
    // exactly the previously locked job, with no second selected preview.
    tick_at(&app, now).await;
    expected.insert(0, jobs[0]);
    assert_eq!(issued().await, expected);
    assert_eq!(cursor().await, Vec::<(bool, Uuid, Uuid)>::new());
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 51);
    assert_eq!(
        capture::count_rows(&app.pool, "budget_reservations").await,
        51
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn selection_behind_a_full_batch_obeys_the_budget_deploy_drain_and_live_lease() {
    let Some(db) = migrated_test_db_or_skip("preview_batch").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let now = OffsetDateTime::now_utc();
    let until = now + Duration::minutes(15);
    let supervisor = SupervisorService::new(app.pool.clone());
    let paused = action(
        &app,
        project,
        admin.mutation_headers(),
        "pause",
        json!({"expected_revision":1}),
    )
    .await;
    assert_eq!(paused.status, StatusCode::OK);
    let mut first = None;
    for i in 0..51 {
        let held = create_study(
            &app,
            &member,
            project,
            &format!("Earlier {i}"),
            Some("Wait."),
        )
        .await;
        assert_eq!(held.status, StatusCode::OK, "{}", held.text);
        first.get_or_insert(held.body);
    }
    let study = create_study(&app, &member, project, "New", Some("Generate.")).await;
    assert_eq!(study.status, StatusCode::OK);
    let job: Uuid = serde_json::from_value(study.body["generation_job_id"].clone()).unwrap();
    let resumed = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        selection(&study.body, 2, until),
    )
    .await;
    assert_eq!(resumed.status, StatusCode::OK, "{}", resumed.text);
    configure_priced_design_budget(&app.pool, project).await;
    let limits = async |amount| {
        BudgetLimitService::new(app.pool.clone())
            .replace_limits(
                project,
                &ReplaceBudgetLimitsInput {
                    project_limit: BudgetLimit::new(Some(amount), None),
                    daily_limit: BudgetLimit::new(Some(amount), None),
                    task_limits: Vec::new(),
                    expected_revision: None,
                    if_match: None,
                },
                now,
                None,
                &BudgetActor::system(),
            )
            .await
            .unwrap();
    };
    let held = async || {
        let held: (i64, i64, i64) = sqlx::query_as(
            "SELECT count(*),(SELECT count(*) FROM budget_reservations WHERE project_id=$1),
             (SELECT count(*) FROM worker_commands WHERE project_id=$1) FROM design_generation_jobs
             WHERE project_id=$1 AND attempt=0 AND state='queued' AND command_id IS NULL",
        )
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert_eq!(held, (52, 0, 0));
    };
    limits(59).await;
    tick_at(&app, now).await;
    held().await;
    limits(60).await;
    supervisor
        .start_deploy_drain(now, None, None, None)
        .await
        .unwrap();
    tick_at(&app, now).await;
    held().await;
    supervisor.resume_deploy_drain(now, None).await.unwrap();
    tick_at(&app, now).await;
    let reserved: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT design_generation_job_id,cost_micros
        FROM budget_reservations WHERE project_id=$1 AND status='active'",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(reserved, vec![(job, 60)]);
    supervisor
        .start_deploy_drain(now, None, None, None)
        .await
        .unwrap();
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    supervisor.resume_deploy_drain(now, None).await.unwrap();
    let (status, body, text) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(body["command"]["payload"]["job_id"], json!(job));
    let pause = action(
        &app,
        project,
        admin.mutation_headers(),
        "pause",
        json!({"expected_revision":3}),
    )
    .await;
    assert_eq!(pause.status, StatusCode::OK);
    let denied = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        selection(&first.unwrap(), 4, until),
    )
    .await;
    assert_eq!(denied.status, StatusCode::CONFLICT);
    assert_eq!(
        read_loop(&app, project, admin.read_headers()).await["only_generation_job_id"],
        json!(job)
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_scheduled_session_cannot_take_over_or_extend_the_preview_window() {
    check_schedule_during_preview(15).await;
}

#[tokio::test]
async fn working_hours_can_lift_their_own_pause_within_the_original_window() {
    check_schedule_during_preview(45).await;
}

async fn check_schedule_during_preview(minutes: i64) {
    let Some(db) = migrated_test_db_or_skip("preview_hours").await else {
        return;
    };
    let now = OffsetDateTime::now_utc().replace_time(time::Time::from_hms(12, 0, 0).unwrap());
    let clock = Arc::new(ManualClock::new(now));
    let app = TestApp::with_clock(&db, 1024 * 1024, clock.clone());
    let (_, manager, _, _, _, _, project, _, owner, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let study = create_study(&app, &member, project, "Isolated", Some("Check the header")).await;
    let until = now + Duration::minutes(minutes);
    let selection = selection(&study.body, 2, until);
    let start =
        atrium_contracts::time::Timestamp::from_unix_millis((now.unix_timestamp() + 300) * 1000)
            .unwrap();
    let today = now.weekday().number_from_monday();
    for (method, path, body) in [
        (Method::POST, "loop/pause", json!({"expected_revision":1})),
        (Method::POST, "loop/resume", selection.clone()),
        (
            Method::POST,
            "autonomy/schedules",
            json!({
                "name":"Normal schedule","cadence":"once","timezone":"UTC","starts_at":start,
                "duration_minutes":30,"budget_cap_micros":1_000_000,"max_proposals":2,"enabled":true
            }),
        ),
        (
            Method::PUT,
            "schedule",
            json!({
                "enabled":true,"timezone":"UTC","windows":[{"days":[today],"start":"12:30","end":"14:00"}]
            }),
        ),
    ] {
        let res = send_json(
            &app,
            method,
            &format!("/api/v1/projects/{project}/{path}"),
            owner.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(res.status, StatusCode::OK, "{path}: {}", res.text);
    }
    tick_at(&app, now).await;
    let paused = read_loop(&app, project, admin.read_headers()).await;
    assert_eq!(paused["state"], "paused");
    let waiting = availability(&app, &admin, &study.body).await;
    assert!(waiting["loop_revision"].is_null());
    assert_eq!(waiting["generation"], "outside_schedule");
    atrium_server::autonomy::tick(&app.pool, now + Duration::minutes(6))
        .await
        .unwrap();
    let scheduled: (String, String) =
        sqlx::query_as("SELECT state,stop_reason FROM autonomy_sessions WHERE project_id=$1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(scheduled, ("skipped".into(), "supervisor_busy".into()));
    let reopened = now + Duration::minutes(31);
    clock.set(reopened);
    // The schedule can resume a loop without bringing its worker back online.
    // Both branches must check the original deadline with a live worker.
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    support::idle_heartbeat(&QueueService::new(app.pool.clone()), worker, reopened).await;
    tick_at(&app, reopened).await;
    tick_at(&app, reopened).await;
    let current = read_loop(&app, project, admin.read_headers()).await;
    assert_eq!(current["deadline_at"], selection["deadline_at"]);
    assert_eq!(
        current["only_generation_job_id"],
        study.body["generation_job_id"]
    );
    if reopened < until {
        assert_eq!(current["state"], "active");
        let (status, body, text) = claim_generation(&app, &token, worker).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        assert_eq!(
            body["command"]["payload"]["job_id"],
            study.body["generation_job_id"]
        );
    } else {
        assert_eq!(current["stop_reason"], "deadline");
        assert_eq!(
            claim_generation(&app, &token, worker).await.0,
            StatusCode::NO_CONTENT
        );
        let commands: i64 =
            sqlx::query_scalar("SELECT count(*) FROM worker_commands WHERE project_id=$1")
                .bind(project)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        assert_eq!(commands, 0);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn expired_legacy_source_blocks_generation_before_selection_dispatch_and_replay() {
    let Some(db) = migrated_test_db_or_skip("preview_expired").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, owner, admin, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let pause = action(
        &app,
        project,
        admin.mutation_headers(),
        "pause",
        json!({"expected_revision":1}),
    )
    .await;
    assert_eq!(pause.status, StatusCode::OK);
    let upload = capture::upload_capture(
        &app,
        project,
        &owner.mutation_headers(),
        &capture::screenshot_metadata(
            320,
            200,
            vec![capture::annotation_pin(0.1, 0.2, 1, Some("Private note"))],
        ),
        Some(&capture::png_bytes(320, 200, 0)),
        None,
        None,
        "board.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
    let capture = upload.body["capture"]["id"].as_str().unwrap();
    let media: Uuid =
        serde_json::from_value(upload.body["capture"]["media"]["artifact_id"].clone()).unwrap();
    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{capture}/task"),
        owner.mutation_headers(),
        Some(&json!({"title":"Study from screenshot","kind":"design_study"})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study: Uuid = sqlx::query_scalar("SELECT id FROM design_studies WHERE task_id::text=$1")
        .bind(created.body["task"]["id"].as_str().unwrap())
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let approved = p406::approve_brief(&app, &owner, project, study, None).await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    let request = async || {
        send_json(
            &app,
            Method::POST,
            &study_child_url(project, study, "/generations"),
            with_idempotency(admin.mutation_headers(), "one-preview"),
            Some(&json!({"variant_count":3})),
        )
        .await
    };
    let expire = async |expired: bool| {
        sqlx::query("UPDATE artifacts SET retention_until=CASE WHEN $2 THEN now()-interval '1 minute' ELSE NULL END WHERE id=$1")
            .bind(media).bind(expired).execute(&app.pool).await.unwrap();
    };
    expire(true).await;
    assert_eq!(request().await.status, StatusCode::NOT_FOUND);
    expire(false).await;
    let accepted = request().await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    let select = selection(
        &accepted.body["study"],
        2,
        OffsetDateTime::now_utc() + Duration::minutes(15),
    );
    expire(true).await;
    assert_eq!(request().await.status, StatusCode::NOT_FOUND);
    let refused = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        select.clone(),
    )
    .await;
    assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.text);
    assert_eq!(
        read_loop(&app, project, admin.read_headers()).await["revision"],
        2
    );
    expire(false).await;
    let start = action(&app, project, admin.mutation_headers(), "resume", select).await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.text);
    expire(true).await;
    tick(&app).await;
    tick(&app).await;
    let result: bool = sqlx::query_scalar(
        "SELECT j.state='failed' AND j.failure_code='capture_unavailable' AND j.attempt=0
         AND NOT j.retryable AND j.command_id IS NULL AND s.state='generation_failed'
         AND NOT EXISTS (SELECT FROM budget_reservations WHERE design_generation_job_id=j.id)
         AND NOT EXISTS (SELECT FROM worker_commands WHERE project_id=j.project_id)
         FROM design_generation_jobs j JOIN design_studies s ON j.study_id=s.id WHERE s.id=$1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(result);
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    let loop_row = read_loop(&app, project, admin.read_headers()).await;
    assert_eq!(loop_row["state"], "paused");

    // The source is available during dispatch, then expires before a worker
    // claims the command. No note may leave the server on this lease.
    expire(false).await;
    configure_priced_design_budget(&app.pool, project).await;
    let next = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        with_idempotency(admin.mutation_headers(), "later-preview"),
        Some(&json!({"variant_count":3})),
    )
    .await;
    assert_eq!(next.status, StatusCode::OK, "{}", next.text);
    let id: Uuid = serde_json::from_value(next.body["job"]["id"].clone()).unwrap();
    let start = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        selection(
            &next.body["study"],
            loop_row["revision"].as_i64().unwrap(),
            OffsetDateTime::now_utc() + Duration::minutes(15),
        ),
    )
    .await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.text);
    tick(&app).await;
    let reserved: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations
        WHERE design_generation_job_id=$1 AND status='active'",
    )
    .bind(id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(reserved, 1);
    expire(true).await;
    let (status, _, text) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(text, "");
    tick(&app).await;
    let held:bool=sqlx::query_scalar("SELECT j.state='failed' AND j.failure_code='capture_unavailable'
        AND j.attempt=0 AND j.task_attempts=0 AND j.infrastructure_attempts=0 AND NOT j.retryable
        AND c.status='cancelled' AND c.worker_id IS NULL AND c.lease_id IS NULL
        AND (SELECT count(*) FROM budget_reservations WHERE design_generation_job_id=j.id AND status='released')=1
        FROM design_generation_jobs j JOIN worker_commands c ON c.id=j.command_id WHERE j.id=$1")
        .bind(id).fetch_one(&app.pool).await.unwrap();
    assert!(held);
    assert_eq!(
        read_loop(&app, project, admin.read_headers()).await["state"],
        "paused"
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_failed_legacy_study_reuses_its_three_notes_without_reopening_the_cancelled_task() {
    let Some(db) = migrated_test_db_or_skip("preview_legacy").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, owner, admin, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = managed_designer(&app, manager, project).await;
    let notes = [
        "Move the roster up.",
        "Put navigation above tabs.",
        "Remove the repeated heading.",
    ];
    let mut metadata = capture::screenshot_metadata(
        320,
        200,
        notes
            .iter()
            .map(|note| capture::annotation_rect(0.1, 0.2, 0.2, 0.1, Some(note)))
            .collect(),
    );
    metadata["summary"] = json!("Simplify the board");
    let upload = capture::upload_capture(
        &app,
        project,
        &owner.mutation_headers(),
        &metadata,
        Some(&capture::png_bytes(320, 200, 0)),
        None,
        None,
        "board.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
    let capture = upload.body["capture"]["id"].as_str().unwrap();
    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{capture}/task"),
        owner.mutation_headers(),
        Some(&json!({"title":"Board changes","kind":"design_study"})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let task: Uuid = serde_json::from_value(created.body["task"]["id"].clone()).unwrap();
    let study: Uuid = sqlx::query_scalar("SELECT id FROM design_studies WHERE task_id=$1")
        .bind(task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let approved = p406::approve_brief(&app, &owner, project, study, None).await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    // A later screenshot on the same task must not replace or extend the selected intake.
    let mut later = capture::screenshot_metadata(320, 200, vec![]);
    later["summary"] = json!("Other private context");
    later["task_id"] = json!(task);
    let extra = capture::upload_capture(
        &app,
        project,
        &owner.mutation_headers(),
        &later,
        Some(&capture::png_bytes(320, 200, 1)),
        None,
        None,
        "other.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(extra.status, StatusCode::OK, "{}", extra.text);
    let generate = async |revision: &Value| {
        let response = send_json(
            &app,
            Method::POST,
            &study_child_url(project, study, "/generations"),
            admin.mutation_headers(),
            Some(&json!({"variant_count":3,"expected_revision":revision})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    };
    let first = generate(&approved.body["revision"]).await;
    tick(&app).await;
    let failed = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/generations"),
        admin.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        failed.body["items"][0]["failure_code"],
        "designer_model_required"
    );
    let cancelled = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task}/cancel"),
        owner.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    let stop = action(
        &app,
        project,
        admin.mutation_headers(),
        "stop",
        json!({"expected_revision":1}),
    )
    .await;
    assert_eq!(stop.status, StatusCode::OK);
    let detail = send_json(
        &app,
        Method::GET,
        &p406::study_url(project, study),
        admin.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["state"], "generation_failed");
    assert!(detail.body["source_capture_id"].is_null());
    sqlx::query("UPDATE roles SET model='example/designer' WHERE project_id=$1 AND key='designer'")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let second = generate(&detail.body["revision"]).await;
    assert_ne!(first["job"]["id"], second["job"]["id"]);
    let start = action(
        &app,
        project,
        admin.mutation_headers(),
        "resume",
        selection(
            &second["study"],
            2,
            OffsetDateTime::now_utc() + Duration::minutes(15),
        ),
    )
    .await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.text);
    tick(&app).await;
    let (status, body, text) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = &body["command"];
    let payload = &command["payload"];
    assert_eq!(payload["job_id"], second["job"]["id"]);
    assert_eq!(payload["model"], "example/designer");
    assert_eq!(
        payload["brief"],
        detail.body["brief"].as_str().unwrap().trim()
    );
    for note in notes {
        assert!(
            payload["annotations"]
                .as_array()
                .unwrap()
                .iter()
                .any(|text| text == note),
            "{note}"
        );
    }
    assert_eq!(payload["visual_evidence"].as_array().unwrap().len(), 1);
    assert_eq!(
        payload["visual_evidence"][0]["artifact_id"],
        upload.body["capture"]["media"]["artifact_id"]
    );
    assert!(!payload.to_string().contains("Other private context"));
    assert!(
        payload["visual_evidence"][0]["note"]
            .as_str()
            .unwrap()
            .contains("No image supplied")
    );
    let uploads = upload_variant_previews(&app, &token, command).await;
    let manifest = manifest_result(
        command,
        &uploads,
        &"a".repeat(40),
        &format!("atrium/task-design-{}", payload["job_id"].as_str().unwrap()),
        &"b".repeat(40),
    );
    let result = submit_design_result(
        &app,
        &token,
        worker,
        command,
        "succeeded",
        Some(manifest),
        None,
        None,
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    tick(&app).await;
    let kept: bool = sqlx::query_scalar(
        "SELECT t.status='cancelled' AND t.attempts_used=0 AND t.revision=$3
            AND s.state='variants_ready' AND s.selected_variant_id IS NULL AND s.source_capture_id IS NULL
            AND (SELECT count(*) FROM design_variants WHERE study_id=s.id)=3
            AND NOT EXISTS (SELECT FROM runs WHERE task_id=t.id)
         FROM tasks t JOIN design_studies s ON s.task_id=t.id WHERE t.id=$1 AND s.id=$2")
        .bind(task).bind(study).bind(cancelled.body["task"]["revision"].as_i64().unwrap())
        .fetch_one(&app.pool).await.unwrap();
    assert!(kept);
    assert_eq!(
        read_loop(&app, project, admin.read_headers()).await["state"],
        "paused"
    );
    db.cleanup().await.unwrap();
}
