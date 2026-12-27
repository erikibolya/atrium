//! A Design source is an authorized Capture submission. An artifact with
//! the right MIME type cannot replace its selected round or missing pins.
use super::*;

struct Source {
    project: Uuid,
    session: p207::Session,
    worker: Uuid,
    token: String,
    capture: Uuid,
    round: Uuid,
    asset: Uuid,
}

impl Source {
    async fn upload(app: &TestApp, repeated: u32) -> Self {
        let notes = (1..=repeated)
            .map(|n| capture::annotation_pin(0.1, 0.2, n, Some("Keep totals")))
            .chain(std::iter::once(capture::annotation_pin(
                0.4,
                0.2,
                repeated + 1,
                Some("Keep currency"),
            )))
            .collect();
        Self::with_pins(app, notes).await
    }

    async fn with_pins(app: &TestApp, notes: Vec<Value>) -> Self {
        let (_, manager, _, _, _, _, project, _, session, ..) =
            p406::seed_design_project(app).await;
        configure_priced_design_budget(&app.pool, project).await;
        let (token, worker) = register_generation_worker_token(app, manager, project).await;
        let upload = capture::upload_capture(
            app,
            project,
            &session.mutation_headers(),
            &capture::screenshot_metadata(320, 200, notes),
            Some(&capture::png_bytes(320, 200, 1)),
            Some(&capture::trace_document_with_secrets()),
            None,
            "invoice.png",
            Some("image/png"),
        )
        .await;
        assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
        let source = &upload.body["capture"];
        Self {
            project,
            session,
            worker,
            token,
            capture: serde_json::from_value(source["id"].clone()).unwrap(),
            round: serde_json::from_value(source["round_id"].clone()).unwrap(),
            asset: serde_json::from_value(source["media"]["artifact_id"].clone()).unwrap(),
        }
    }

    async fn create(&self, app: &TestApp, key: &str) -> p207::TestResponse {
        self.create_brief(app, key, "Update the invoice layout")
            .await
    }

    async fn create_brief(&self, app: &TestApp, key: &str, brief: &str) -> p207::TestResponse {
        send_json(
            app,
            Method::POST,
            &p406::design_url(self.project, "/studies"),
            with_idempotency(self.session.mutation_headers(), key),
            Some(&json!({"title":"Invoice","brief":brief,
                "source_capture":{"capture_id":self.capture,"round_id":self.round}})),
        )
        .await
    }

    async fn study(&self, app: &TestApp) -> Uuid {
        let created = self.create(app, "original").await;
        assert_eq!(created.status, StatusCode::OK, "{}", created.text);
        serde_json::from_value(created.body["id"].clone()).unwrap()
    }

    async fn lose_pin(&self, app: &TestApp) {
        sqlx::query(
            "DELETE FROM visual_annotations WHERE capture_id=$1 AND ordinal=1 RETURNING id",
        )
        .bind(self.capture)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    }

    async fn assert_unavailable(&self, app: &TestApp, study: Uuid) {
        let (status, _, text) = claim_generation(app, &self.token, self.worker).await;
        assert_eq!(
            status,
            StatusCode::NO_CONTENT,
            "a worker received private source text"
        );
        assert_eq!(text, "");
        let closed: bool = sqlx::query_scalar(
            "SELECT j.state='failed' AND j.failure_code='capture_unavailable' AND j.attempt=0
             AND j.failure_class='configuration' AND j.task_attempts=0 AND NOT j.retryable
             AND s.state='generation_failed' AND NOT EXISTS(SELECT FROM budget_reservations WHERE status='active')
             AND NOT EXISTS(SELECT FROM worker_commands WHERE status<>'cancelled')
             AND NOT EXISTS(SELECT FROM design_variants) AND NOT EXISTS(SELECT FROM spend_ledger)
             FROM design_studies s JOIN design_generation_jobs j ON j.study_id=s.id WHERE s.id=$1",
        ).bind(study).fetch_one(&app.pool).await.unwrap();
        assert!(closed);
    }
}

#[tokio::test]
async fn every_selected_pin_must_fit_and_optional_comments_cannot_displace_one() {
    let Some(db) = migrated_test_db_or_skip("generation_note_budget").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let mut pins: Vec<_> = (1..=64)
        .map(|n| capture::annotation_pin(0.1, 0.2, n, Some(&format!("Note {n}"))))
        .collect();
    pins.insert(0, capture::annotation_pin(0.2, 0.3, 65, Some(" Note 1 ")));
    let source = Source::with_pins(&app, pins).await;
    // The summary would add a 65th distinct note.
    let over = source.create(&app, "bounded").await;
    over.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    for table in [
        "design_studies",
        "design_rounds",
        "design_generation_jobs",
        "budget_reservations",
    ] {
        assert_eq!(capture::count_rows(&app.pool, table).await, 0);
    }
    // The desktop places this summary at the beginning of the brief.
    let response = source
        .create_brief(&app, "bounded", "Checkout layout issue\nInvoice")
        .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let study = serde_json::from_value(response.body["id"].clone()).unwrap();
    let job = response.body["generation_job_id"].as_str().unwrap();
    for (path, body) in [
        (format!("/generations/{job}/cancel"), json!({})),
        ("/comments".into(), json!({"body":"Optional discussion"})),
        ("/generations".into(), json!({})),
    ] {
        let outcome = send_json(
            &app,
            Method::POST,
            &study_child_url(source.project, study, &path),
            source.session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(outcome.status, StatusCode::OK, "{path}: {}", outcome.text);
    }
    tick(&app).await;
    let (status, body, _) = claim_generation(&app, &source.token, source.worker).await;
    assert_eq!(status, StatusCode::OK);
    let expected = json!((1..=64).map(|n| format!("Note {n}")).collect::<Vec<_>>());
    assert_eq!(body["command"]["payload"]["annotations"], expected);
    let stored: Vec<Value> = sqlx::query_scalar(
        "SELECT payload->'annotations' FROM design_generation_jobs WHERE study_id=$1",
    )
    .bind(study)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(stored, [expected.clone(), expected]);
    assert_eq!(capture::count_rows(&app.pool, "design_comments").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn brief_plus_pins_counts_unicode_and_separators_and_rejects_one_extra_character() {
    let Some(db) = migrated_test_db_or_skip("generation_capture_budget").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let summary = "Checkout layout issue";
    let brief = "č".repeat(15_999);
    let first = "a".repeat(2_500);
    let last = "🟦".repeat(21_000 - 15_999 - summary.len() - first.len() - 9);
    let source = Source::with_pins(
        &app,
        vec![
            capture::annotation_pin(0.1, 0.2, 1, Some(&first)),
            capture::annotation_pin(0.2, 0.3, 2, Some(&first)),
            capture::annotation_pin(0.3, 0.4, 3, Some(&last)),
        ],
    )
    .await;
    source
        .create_brief(&app, "boundary", &format!("{brief}x"))
        .await
        .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let response = source.create_brief(&app, "boundary", &brief).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(capture::count_rows(&app.pool, "design_studies").await, 1);
    assert_eq!(
        capture::count_rows(&app.pool, "design_generation_jobs").await,
        1
    );
    tick(&app).await;
    let (status, body, _) = claim_generation(&app, &source.token, source.worker).await;
    assert_eq!(status, StatusCode::OK);
    let payload = &body["command"]["payload"];
    assert_eq!(payload["brief"], brief);
    assert_eq!(payload["annotations"], json!([summary, first, last]));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_text_study_retries_the_original_whole_comments_within_the_prompt_budget() {
    let Some(db) = migrated_test_db_or_skip("generation_comment_retry").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, session, ..) = p406::seed_design_project(&app).await;
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let brief = "b".repeat(16_000);
    let response = create_study(&app, &session, project, "No capture", Some(&brief)).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let study = serde_json::from_value(response.body["id"].clone()).unwrap();
    let initial = response.body["generation_job_id"].as_str().unwrap();
    let post = async |url: &str, input: Value| {
        let response = send_json(
            &app,
            Method::POST,
            &study_child_url(project, study, url),
            session.mutation_headers(),
            Some(&input),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{url}: {}", response.text);
        response.body
    };
    post(&format!("/generations/{initial}/cancel"), json!({})).await;
    let first = "a".repeat(4000);
    let second = "ž".repeat(994);
    for text in [&first, &first, &second] {
        post("/comments", json!({"body":text})).await;
    }
    post("/comments", json!({"body":"Does not fit"})).await;
    let requested = post("/generations", json!({})).await;
    let job: Uuid = serde_json::from_value(requested["job"]["id"].clone()).unwrap();
    let plan = async || {
        sqlx::query_as::<_, (String, Value)>(
            "SELECT plan_hash,payload FROM design_generation_jobs WHERE id=$1",
        )
        .bind(job)
        .fetch_one(&app.pool)
        .await
        .unwrap()
    };
    let before = plan().await;
    assert_eq!(before.1["annotations"].as_array().unwrap().len(), 2);
    assert_eq!(before.1["annotations"], json!([first, second]));
    assert_eq!(before.1["visual_evidence"], json!([]));
    post("/comments", json!({"body":"After planning"})).await;
    assert_eq!(
        fail_generation_infrastructure(&app, &token, worker, study).await,
        job
    );
    post("/comments", json!({"body":"After failure"})).await;
    post(&format!("/generations/{job}/retry"), json!({})).await;
    post("/comments", json!({"body":"After retry"})).await;
    tick(&app).await;
    let (status, body, _) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["command"]["payload"]["annotations"],
        before.1["annotations"]
    );
    assert_eq!(plan().await, before);
    assert_eq!(capture::count_rows(&app.pool, "design_comments").await, 7);
    let valid: bool = sqlx::query_scalar(
        "SELECT attempt=2 AND infrastructure_attempts=1 AND task_attempts=0 AND
            (SELECT count(*) FROM budget_reservations WHERE status='active')=1 AND
            (SELECT count(*) FROM worker_commands WHERE payload->'annotations'=j.payload->'annotations')=2
         FROM design_generation_jobs j WHERE j.id=$1"
    ).bind(job).fetch_one(&app.pool).await.unwrap();
    assert!(valid);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn missing_last_pin_blocks_receipt_replay_new_studies_and_manual_render() {
    let Some(db) = migrated_test_db_or_skip("generation_pin_lost").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let source = Source::upload(&app, 1).await;
    let study = source.study(&app).await;
    source.lose_pin(&app).await;
    for key in ["original", "new"] {
        let denied = source.create(&app, key).await;
        assert_eq!(denied.status, StatusCode::NOT_FOUND, "accepted {key}");
    }
    let plan = p406::render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
    let render = request_render(
        &app,
        source.session.mutation_headers(),
        source.project,
        study,
        &plan,
        None,
    )
    .await;
    assert_eq!(render.status, StatusCode::NOT_FOUND, "{}", render.text);
    tick(&app).await;
    source.assert_unavailable(&app, study).await;
    assert_eq!(capture::count_rows(&app.pool, "design_studies").await, 1);
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_dispatched_generation_requires_the_original_notes_even_with_the_same_number_of_pins() {
    changed_source(false).await;
}

#[tokio::test]
async fn pre_digest_uploads_still_have_to_match_the_notes_in_the_saved_plan() {
    changed_source(true).await;
}

async fn changed_source(legacy: bool) {
    let Some(db) = migrated_test_db_or_skip("generation_pin_changed").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    if legacy {
        // Write the pre-upgrade audit format in this isolated DB. The audit
        // stays append-only and today's migration must not backfill a hash.
        sqlx::raw_sql(
            "CREATE FUNCTION historical_capture() RETURNS trigger LANGUAGE plpgsql AS $$
                BEGIN NEW.metadata=NEW.metadata-'input_sha256'; RETURN NEW; END $$;
             CREATE TRIGGER historical_capture BEFORE INSERT ON audit_events
                FOR EACH ROW WHEN (NEW.action='capture.created') EXECUTE FUNCTION historical_capture()"
        ).execute(&app.pool).await.unwrap();
    }
    let source = Source::upload(&app, 1).await;
    let study = source.study(&app).await;
    let has_digest: bool = sqlx::query_scalar(
        "SELECT metadata ? 'input_sha256' FROM audit_events WHERE action='capture.created' AND target_id=$1",
    ).bind(source.capture).fetch_one(&app.pool).await.unwrap();
    assert_eq!(has_digest, !legacy);
    tick(&app).await;
    assert_eq!(
        capture::count_rows(&app.pool, "budget_reservations").await,
        1
    );
    // Simulate restoring the wrong row under the same ID. The image and
    // ordinal are unchanged; no UPDATE of an immutable row is needed.
    sqlx::query(
        "WITH lost AS (DELETE FROM visual_annotations WHERE capture_id=$1 AND ordinal=1 RETURNING *)
         INSERT INTO visual_annotations
         SELECT (jsonb_populate_record(NULL::visual_annotations,
             to_jsonb(lost) || '{\"note\":\"Different input\"}'::jsonb)).* FROM lost RETURNING id",
    ).bind(source.capture).fetch_one(&app.pool).await.unwrap();
    source.assert_unavailable(&app, study).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn comments_after_planning_never_enter_a_lease_even_on_the_same_clock_tick() {
    let Some(db) = migrated_test_db_or_skip("generation_comment_snapshot").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let source = Source::upload(&app, 1).await;
    let study = source.study(&app).await;
    let comment = async |text: &str| {
        let response = send_json(
            &app,
            Method::POST,
            &study_child_url(source.project, study, "/comments"),
            source.session.mutation_headers(),
            Some(&json!({"body":text})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    };
    comment("Consider contrast").await;
    comment("Keep totals").await;
    let job: Uuid = sqlx::query_scalar("SELECT generation_job_id FROM design_studies WHERE id=$1")
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let url = study_child_url(source.project, study, "/generations");
    for (path, body) in [(format!("{url}/{job}/cancel"), json!({})), (url, json!({}))] {
        let response = send_json(
            &app,
            Method::POST,
            &path,
            source.session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    comment("Late private comment").await;
    tick_at(&app, clock.current()).await;
    let (status, body, _) = claim_generation(&app, &source.token, source.worker).await;
    assert_eq!(status, StatusCode::OK);
    let payload = &body["command"]["payload"];
    assert_eq!(
        payload["annotations"],
        json!([
            "Checkout layout issue",
            "Keep totals",
            "Keep currency",
            "Consider contrast"
        ])
    );
    assert!(!payload.to_string().contains("Late private comment"));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn the_source_is_not_complete_when_the_scrubbed_trace_is_lost() {
    let Some(db) = migrated_test_db_or_skip("generation_incomplete").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let source = Source::upload(&app, 1).await;
    let study = source.study(&app).await;
    let trace = sqlx::query_scalar("SELECT trace_artifact_id FROM visual_captures WHERE id=$1")
        .bind(source.capture)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let _lost = app.lose_blob(trace).await;
    tick(&app).await;
    source.assert_unavailable(&app, study).await;
    assert_eq!(
        capture::count_rows(&app.pool, "budget_reservations").await,
        0
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn repeated_early_pins_do_not_hide_a_later_unique_note() {
    let Some(db) = migrated_test_db_or_skip("generation_many_pins").await else {
        return;
    };
    // This target uses the server's normal Capture limits. The P5 fixture
    // installs a process-wide 20-pin cap for its validation tests.
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let source = Source::upload(&app, 65).await;
    let study = source.study(&app).await;
    tick(&app).await;
    let (status, body, _) = claim_generation(&app, &source.token, source.worker).await;
    assert_eq!(status, StatusCode::OK);
    let payload = &body["command"]["payload"];
    let notes = json!(["Checkout layout issue", "Keep totals", "Keep currency"]);
    assert_eq!(payload["annotations"], notes);
    assert_eq!(payload["visual_evidence"].as_array().unwrap().len(), 1);
    assert!(!payload.to_string().contains("login failed"));
    let saved: Value = sqlx::query_scalar(
        "SELECT payload->'annotations' FROM design_generation_jobs WHERE study_id=$1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(saved, notes);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn losing_the_original_task_link_cannot_select_a_later_private_screenshot() {
    changed_origin(OriginChange::LostLink).await;
}

#[tokio::test]
async fn the_creation_audit_prevents_fallback_when_both_the_link_and_its_event_are_missing() {
    changed_origin(OriginChange::LostLinkAndEvent).await;
}

#[tokio::test]
async fn a_legacy_study_cannot_use_a_capture_link_with_a_different_creation_audit() {
    changed_origin(OriginChange::DifferentAudit).await;
}

enum OriginChange {
    LostLink,
    LostLinkAndEvent,
    DifferentAudit,
    DifferentStudy,
}

#[tokio::test]
async fn the_creation_audit_must_identify_the_study_that_owns_the_link() {
    changed_origin(OriginChange::DifferentStudy).await;
}

async fn seed_origin(app: &TestApp, change: &OriginChange) {
    // Seed incomplete historical records on insertion in this isolated DB.
    // All writes still use the real API and the audit remains append-only.
    match change {
        OriginChange::LostLink => {}
        OriginChange::LostLinkAndEvent => {
            sqlx::raw_sql(
                "CREATE FUNCTION historical_link() RETURNS trigger LANGUAGE plpgsql AS $$
                   BEGIN NEW.payload=NEW.payload-'kind'; RETURN NEW; END $$;
                 CREATE TRIGGER historical_link BEFORE INSERT ON events
                   FOR EACH ROW WHEN (NEW.type='visual.task_linked') EXECUTE FUNCTION historical_link()"
            ).execute(&app.pool).await.unwrap();
        }
        OriginChange::DifferentAudit | OriginChange::DifferentStudy => {
            sqlx::raw_sql(
                "CREATE FUNCTION different_reference() RETURNS trigger LANGUAGE plpgsql AS $$
                   BEGIN NEW.metadata=NEW.metadata||jsonb_build_object(TG_ARGV[0],gen_random_uuid()); RETURN NEW; END $$;",
            ).execute(&app.pool).await.unwrap();
            let trigger = if matches!(change, OriginChange::DifferentStudy) {
                "CREATE TRIGGER different_reference BEFORE INSERT ON audit_events
                   FOR EACH ROW WHEN (NEW.action='visual.task_created_from_capture') EXECUTE FUNCTION different_reference('study_id')"
            } else {
                "CREATE TRIGGER different_reference BEFORE INSERT ON audit_events
                   FOR EACH ROW WHEN (NEW.action='visual.task_created_from_capture') EXECUTE FUNCTION different_reference('capture_id')"
            };
            sqlx::raw_sql(trigger).execute(&app.pool).await.unwrap();
        }
    }
}

async fn changed_origin(change: OriginChange) {
    let Some(db) = migrated_test_db_or_skip("generation_origin").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let source = Source::upload(&app, 1).await;
    seed_origin(&app, &change).await;
    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{}/task", source.capture),
        source.session.mutation_headers(),
        Some(&json!({"title":"Invoice design","kind":"design_study"})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let task: Uuid = serde_json::from_value(created.body["task"]["id"].clone()).unwrap();
    let study = sqlx::query_scalar("SELECT id FROM design_studies WHERE task_id=$1")
        .bind(task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let revision = if matches!(change, OriginChange::LostLink) {
        let approved =
            p406::approve_brief(&app, &source.session, source.project, study, None).await;
        assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
        Some(approved.body["revision"].clone())
    } else {
        None
    };
    let mut metadata = capture::screenshot_metadata(320, 200, vec![]);
    metadata["task_id"] = json!(task);
    metadata["summary"] = json!("Later unrelated screenshot");
    let extra = capture::upload_capture(
        &app,
        source.project,
        &source.session.mutation_headers(),
        &metadata,
        Some(&capture::png_bytes(320, 200, 9)),
        None,
        None,
        "other.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(extra.status, StatusCode::OK, "{}", extra.text);
    if matches!(
        change,
        OriginChange::LostLink | OriginChange::LostLinkAndEvent
    ) {
        sqlx::query(
            "DELETE FROM visual_task_links WHERE task_id=$1 AND kind='created_task' RETURNING round_id",
        )
        .bind(task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    }
    if revision.is_none() {
        let denied = p406::approve_brief(&app, &source.session, source.project, study, None).await;
        assert_eq!(
            denied.status,
            StatusCode::NOT_FOUND,
            "approved an unverified source"
        );
        assert_eq!(capture::count_rows(&app.pool, "design_decisions").await, 0);
    }
    let refused = send_json(
        &app,
        Method::POST,
        &study_child_url(source.project, study, "/generations"),
        source.session.mutation_headers(),
        Some(&json!({"expected_revision":revision})),
    )
    .await;
    assert_eq!(
        refused.status,
        StatusCode::NOT_FOUND,
        "the selected source was not proven"
    );
    for table in [
        "design_generation_jobs",
        "worker_commands",
        "budget_reservations",
    ] {
        assert_eq!(capture::count_rows(&app.pool, table).await, 0, "{table}");
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_task_created_from_a_trace_keeps_its_required_file_out_of_the_designer_prompt() {
    non_image_origin(false, false).await;
}

#[tokio::test]
async fn a_task_created_from_a_video_requires_its_file_without_sending_video_notes() {
    non_image_origin(true, false).await;
}

#[tokio::test]
async fn historical_video_context_does_not_enter_a_new_plan_even_with_a_manual_suffix() {
    non_image_origin(true, true).await;
}

async fn non_image_origin(video: bool, historical: bool) {
    let Some(db) = migrated_test_db_or_skip("non_image_origin").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let source = Source::upload(&app, 1).await;
    let upload = if video {
        let annotation = capture::video_annotation(1200, Some("Private video pin"));
        capture::upload_capture(
            &app,
            source.project,
            &source.session.mutation_headers(),
            &capture::video_metadata(320, 180, 5000, vec![annotation]),
            Some(&capture::mp4_bytes()),
            None,
            None,
            "clip.mp4",
            Some("video/mp4"),
        )
        .await
    } else {
        capture::upload_capture(
            &app,
            source.project,
            &source.session.mutation_headers(),
            &capture::trace_metadata(320, 200),
            None,
            Some(&capture::trace_document_with_secrets()),
            None,
            "trace.json",
            Some("application/json"),
        )
        .await
    };
    assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
    let capture = &upload.body["capture"];
    let id = capture["id"].as_str().unwrap();
    let mut body = json!({"title":"Checkout","kind":"design_study"});
    if !historical {
        body["description"] = json!("Move the search field.");
    }
    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{id}/task"),
        source.session.mutation_headers(),
        Some(&body),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study: Uuid = sqlx::query_scalar("SELECT id FROM design_studies WHERE task_id::text=$1")
        .bind(created.body["task"]["id"].as_str().unwrap())
        .fetch_one(&app.pool)
        .await
        .unwrap();
    if historical {
        // Before the split, a Capture task's automatic description was also
        // saved as the study brief. Keep that stored text intact for the user.
        let legacy = created.body["task"]["description"].as_str().unwrap();
        assert!(legacy.contains("Private video pin"));
        sqlx::query("UPDATE design_studies SET brief=$1 WHERE id=$2 RETURNING id")
            .bind(format!("{legacy}\n\nMove the search field."))
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    }
    let approved = p406::approve_brief(&app, &source.session, source.project, study, None).await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    let generation = send_json(
        &app,
        Method::POST,
        &study_child_url(source.project, study, "/generations"),
        source.session.mutation_headers(),
        Some(&json!({"expected_revision":approved.body["revision"]})),
    )
    .await;
    assert_eq!(generation.status, StatusCode::OK, "{}", generation.text);
    let saved: Value =
        sqlx::query_scalar("SELECT payload FROM design_generation_jobs WHERE study_id=$1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(saved["brief"], "Move the search field.");
    assert_eq!(saved["annotations"], json!([]));
    assert_eq!(saved["visual_evidence"], json!([]));
    assert!(!saved.to_string().contains("login failed"));
    assert!(!saved.to_string().contains("Private video pin"));
    if historical {
        assert!(!saved.to_string().contains(id));
        let stored: String = sqlx::query_scalar("SELECT brief FROM design_studies WHERE id=$1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .unwrap();
        assert!(stored.contains("Private video pin"));
    }
    let _lost = app
        .lose_blob(serde_json::from_value(capture["media"]["artifact_id"].clone()).unwrap())
        .await;
    tick(&app).await;
    source.assert_unavailable(&app, study).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn dispatch_cannot_reserve_a_capture_lost_before_the_planner_commits() {
    lost_before_commit(Stage::Dispatch).await;
}

#[tokio::test]
async fn recovery_cannot_mark_a_job_retryable_if_its_capture_expires_during_the_write() {
    lost_before_commit(Stage::Generation).await;
}

#[tokio::test]
async fn recovery_cannot_offer_a_manual_render_retry_when_its_capture_expires_during_the_write() {
    lost_before_commit(Stage::Render).await;
}

enum Stage {
    Dispatch,
    Generation,
    Render,
}

async fn lost_before_commit(stage: Stage) {
    let Some(db) = migrated_test_db_or_skip("generation_dispatch_guard").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let source = Source::upload(&app, 1).await;
    let study = source.study(&app).await;
    let expiry = !matches!(stage, Stage::Dispatch);
    let table = if matches!(stage, Stage::Render) {
        let plan =
            p406::render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
        let render = request_render(
            &app,
            source.session.mutation_headers(),
            source.project,
            study,
            &plan,
            None,
        )
        .await;
        assert_eq!(render.status, StatusCode::OK, "{}", render.text);
        let worker =
            register_worker_with_kinds(&app, &source.token, "manual", &["design.render"]).await;
        let (status, _, _) =
            claim_worker_with_kinds(&app, &source.token, worker, &["design.render"]).await;
        assert_eq!(status, StatusCode::OK);
        clock.advance(Duration::seconds(140));
        "design_render_jobs"
    } else {
        "design_generation_jobs"
    };
    if matches!(stage, Stage::Generation) {
        tick_at(&app, clock.current()).await;
        let (status, _, _) = claim_generation(&app, &source.token, source.worker).await;
        assert_eq!(status, StatusCode::OK);
        clock.advance(Duration::seconds(140));
    }
    let end = clock.current() + Duration::seconds(3);
    sqlx::query("UPDATE artifacts SET retention_until=$2 WHERE id=$1 RETURNING id")
        .bind(source.asset)
        .bind(end)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let guard = if expiry {
        "NEW.state='failed' AND NEW.failure_code='lease_expired'"
    } else {
        "NEW.command_id IS NOT NULL AND OLD.command_id IS NULL"
    };
    let action = async {
        if expiry {
            atrium_server::api::recovery::recover_once(&app.state)
                .await
                .unwrap();
        } else {
            SupervisorService::new(app.pool.clone())
                .with_artifact_store(app.state.artifact_store())
                .with_clock(clock.clone())
                .tick(clock.current())
                .await
                .unwrap();
        }
    };
    let key = i64::from_be_bytes(Uuid::now_v7().as_bytes()[..8].try_into().unwrap());
    let statement = format!(
        "CREATE FUNCTION pause_design() RETURNS trigger LANGUAGE plpgsql SET lock_timeout = '15s' AS $$
         BEGIN PERFORM pg_advisory_xact_lock({key}); RETURN NEW; END $$");
    sqlx::query(sqlx::AssertSqlSafe(statement))
        .execute(&app.pool)
        .await
        .unwrap();
    let trigger = format!(
        "CREATE TRIGGER pause_design AFTER UPDATE ON {table}
        FOR EACH ROW WHEN ({guard}) EXECUTE FUNCTION pause_design()"
    );
    sqlx::query(sqlx::AssertSqlSafe(trigger))
        .execute(&app.pool)
        .await
        .unwrap();
    let mut lock = app.pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(key)
        .execute(lock.as_mut())
        .await
        .unwrap();
    tokio::pin!(action);
    let update = format!("UPDATE {table}");
    tokio::select! {
        ()=&mut action => panic!("missing dispatch or recovery write"),
        ()=wait_for_lock_wait(&app.pool, &update, Some(true), "generation guard") => {}
    }
    let _restore = if expiry {
        clock.set(end);
        None
    } else {
        Some(app.lose_blob(source.asset).await)
    };
    lock.commit().await.unwrap();
    action.await;
    let query = format!(
        "SELECT state, failure_code, retryable, task_attempts,
            (SELECT count(*) FROM worker_commands WHERE status<>'failed'),
            (SELECT count(*) FROM budget_reservations WHERE status='active')
         FROM {table} WHERE study_id=$1"
    );
    let (state, code, retryable, attempts, commands, reservations): (
        String,
        Option<String>,
        bool,
        i32,
        i64,
        i64,
    ) = sqlx::query_as(sqlx::AssertSqlSafe(query))
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        (
            state.as_str(),
            code.as_deref(),
            retryable,
            attempts,
            commands,
            reservations
        ),
        ("failed", Some("capture_unavailable"), false, 0, 0, 0)
    );
    if !expiry {
        for table in ["worker_commands", "budget_reservations"] {
            assert_eq!(capture::count_rows(&app.pool, table).await, 0);
        }
    }
    assert_eq!(capture::count_rows(&app.pool, "spend_ledger").await, 0);
    db.cleanup().await.unwrap();
}
