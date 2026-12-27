//! Project-scoped renderer diagnostics and validation before superseding a generation.
use super::*;

#[tokio::test]
async fn competing_preview_rebuilds_do_not_leave_a_job_without_a_command() {
    let Some(db) = migrated_test_db_or_skip("p406_rebuild_competition").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let created = create_study(
        &app,
        &member,
        project,
        "Two previews",
        Some("Original brief"),
    )
    .await;
    let study = serde_json::from_value(created.body["id"].clone()).unwrap();
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &[
            "worker:register",
            "worker:claim",
            "worker:result",
            "worker:lease",
            "worker:events",
        ],
    )
    .await;
    let (worker, command, _, result) =
        render_two_variant_fixture(&app, &member, &token, project, study).await;
    let done = send_command_result(
        &app,
        &token,
        worker,
        &command,
        "succeeded",
        Some(result),
        None,
    )
    .await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.text);
    let variants: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM design_variants WHERE study_id=$1 ORDER BY position")
            .bind(study)
            .fetch_all(&app.pool)
            .await
            .unwrap();
    assert_eq!(variants.len(), 2);
    sqlx::query("UPDATE artifacts SET deleted_at=now() WHERE id IN (SELECT preview_artifact_id FROM design_variants WHERE study_id=$1)")
        .bind(study).execute(&app.pool).await.unwrap();
    let request = async |variant: Uuid| {
        send_json(
            &app,
            Method::POST,
            &design_url(project, &format!("/variants/{variant}/rebuild")),
            with_idempotency(admin.mutation_headers(), &variant.to_string()),
            Some(&json!({})),
        )
        .await
    };
    let first = request(variants[0]).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert!(first.body["job"]["command_id"].is_string());
    let busy = request(variants[1]).await;
    assert_eq!(busy.status, StatusCode::CONFLICT, "{}", busy.text);
    let scan = send_json(
        &app,
        Method::POST,
        &design_url(project, "/previews/recovery-scan"),
        admin.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(scan.status, StatusCode::OK, "{}", scan.text);
    assert_eq!(scan.body["missing_variants"], 2);
    assert_eq!(scan.body["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM preview_rebuild_jobs WHERE command_id IS NULL"
        )
        .fetch_one(&app.pool)
        .await
        .unwrap(),
        0
    );
    let claimed = claim_design_render(&app, &token, worker).await;
    let failed = send_command_result(
        &app,
        &token,
        worker,
        &claimed,
        "failed",
        None,
        Some(
            json!({"code":"sandbox_start_failed","classification":"infrastructure",
            "retryable":true,"message":"Isolation unavailable.","details":{}}),
        ),
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    let second = request(variants[1]).await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(second.body["replayed"], false);
    assert_eq!(second.body["job"]["attempt"], 1);
    assert!(second.body["job"]["command_id"].is_string());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM worker_commands WHERE status='queued'")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        1
    );
    db.cleanup().await.unwrap();
}

// Each failure must go through the public lease and result paths. The original
// request is deliberately reused to simulate delivery after a lost response.
async fn failed_render(
    app: &TestApp,
    manager: Uuid,
    project: Uuid,
    member: &p207::Session,
) -> (Uuid, String, Uuid, String, u64) {
    let created = create_study(app, member, project, "Retry", Some("Original brief")).await;
    let study = serde_json::from_value(created.body["id"].clone()).unwrap();
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &[
            "worker:register",
            "worker:claim",
            "worker:result",
            "worker:lease",
            "worker:events",
        ],
    )
    .await;
    let worker = register_design_worker(app, &token).await;
    let render = render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
    let submitted = request_render(
        app,
        member.mutation_headers(),
        project,
        study,
        &render,
        Some("manual:original"),
    )
    .await;
    assert_eq!(submitted.status, StatusCode::OK, "{}", submitted.text);
    let job = submitted.body["job"]["id"].as_str().unwrap().to_owned();
    let command = claim_design_render(app, &token, worker).await;
    assert_eq!(command["attempt"], 1);
    let result = send_command_result(
        app,
        &token,
        worker,
        &command,
        "failed",
        None,
        Some(
            json!({"code":"sandbox_unavailable","classification":"infrastructure",
            "retryable":true,"message":"Isolation unavailable.","details":{}}),
        ),
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    let detail = send_json(
        app,
        Method::GET,
        &study_url(project, study),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.body["state"], "brief_approved");
    (
        study,
        token,
        worker,
        job,
        detail.body["revision"].as_u64().unwrap(),
    )
}

#[tokio::test]
async fn a_delayed_render_post_does_not_retry_a_failed_job() {
    let Some(db) = migrated_test_db_or_skip("p406_render_replay").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (study, _, _, job, revision) = failed_render(&app, manager, project, &member).await;
    let request = render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
    let replay = request_render(
        &app,
        member.mutation_headers(),
        project,
        study,
        &request,
        Some("manual:original"),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["job"]["id"], job);
    assert_eq!(replay.body["job"]["state"], "failed");
    assert_eq!(replay.body["study"]["revision"], revision);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM worker_commands")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        1
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn render_replay_can_read_the_acknowledgement_without_waiting_on_the_worker() {
    let Some(db) = migrated_test_db_or_skip("p406_render_replay_claim").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, member_id, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let created = create_study(&app, &member, project, "Render", Some("Original brief")).await;
    let study = serde_json::from_value(created.body["id"].clone()).unwrap();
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
    let worker = register_design_worker(&app, &token).await;
    let pat = create_pat(
        &app.pool,
        member_id,
        &[project],
        &["design:write"],
        false,
        "render-write",
    )
    .await;
    let request = render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
    let post = async |headers| {
        request_render(&app, headers, project, study, &request, Some("same-render")).await
    };
    let initial = post(pat_headers(&pat)).await;
    assert_eq!(initial.status, StatusCode::OK, "{}", initial.text);
    let mut lease = app.pool.begin().await.unwrap();
    // Inserting a worker event or audit entry takes a foreign-key lock.
    sqlx::query("SELECT id FROM projects WHERE id=$1 FOR KEY SHARE")
        .bind(project)
        .fetch_one(lease.as_mut())
        .await
        .unwrap();
    sqlx::query(
        "SELECT id FROM design_render_jobs WHERE study_id=$1 AND NOT auto_generated FOR UPDATE",
    )
    .bind(study)
    .fetch_one(lease.as_mut())
    .await
    .unwrap();
    let replay = tokio::time::timeout(std::time::Duration::from_secs(3), post(pat_headers(&pat)))
        .await
        .expect("the request must not lock jobs behind the worker");
    assert_eq!(replay.body["job"], initial.body["job"]);
    assert_eq!(replay.body["replayed"], true);
    lease.rollback().await.unwrap();
    let _ = claim_design_render(&app, &token, worker).await;
    post(pat_headers(&pat))
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let current = post(member.mutation_headers()).await;
    assert_eq!(
        current.body["study"]["revision"],
        initial.body["study"]["revision"]
    );
    assert_eq!(current.body["job"]["state"], "running");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM worker_commands")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        1
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn replay_of_an_explicit_render_retry_cannot_use_another_attempt() {
    let Some(db) = migrated_test_db_or_skip("p406_render_retry_replay").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, member_id, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (study, token, worker, job, revision) =
        failed_render(&app, manager, project, &member).await;
    let path = study_child_url(project, study, &format!("/renders/{job}/retry"));
    let key = "retry".repeat(60);
    let retry = async |body: Value| {
        send_json(
            &app,
            Method::POST,
            &path,
            with_idempotency(member.mutation_headers(), &key),
            Some(&body),
        )
        .await
    };
    let first = retry(json!({})).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["replayed"], false);
    let pat = create_pat(
        &app.pool,
        member_id,
        &[project],
        &["design:write"],
        false,
        "render-retry-write",
    )
    .await;
    let recover = async || {
        send_json(
            &app,
            Method::POST,
            &path,
            with_idempotency(pat_headers(&pat), &key),
            Some(&json!({})),
        )
        .await
    };
    assert_eq!(recover().await.body["job"], first.body["job"]);
    let command = claim_design_render(&app, &token, worker).await;
    recover()
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let result = send_command_result(
        &app,
        &token,
        worker,
        &command,
        "failed",
        None,
        Some(
            json!({"code":"sandbox_start_failed","classification":"infrastructure",
            "retryable":true,"message":"Isolation unavailable.","details":{}}),
        ),
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    let replay = retry(json!({})).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body["job"]["state"], "failed");
    assert_eq!(replay.body["job"]["attempt"], 2);
    assert_eq!(
        replay.body["job"]["command_id"],
        first.body["job"]["command_id"]
    );
    assert_eq!(replay.body["study"]["revision"], revision + 2);
    retry(json!({"expected_revision":revision+2}))
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM worker_commands")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        2
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn manual_render_replay_keeps_account_revision_and_read_permissions() {
    let Some(db) = migrated_test_db_or_skip("p406_render_key_identity").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, member_id, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let (study, _, _, job, revision) = failed_render(&app, manager, project, &member).await;
    let mut request = render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
    let replay =
        async |headers: HeaderMap, body: &atrium_contracts::design::RequestDesignRenderRequest| {
            request_render(&app, headers, project, study, body, Some("manual:original")).await
        };
    let original = replay(member.mutation_headers(), &request).await;
    assert_eq!(original.body["job"]["id"], job);
    replay(admin.mutation_headers(), &request)
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    let pat = create_pat(
        &app.pool,
        member_id,
        &[project],
        &["design:write"],
        false,
        "render-write",
    )
    .await;
    replay(pat_headers(&pat), &request)
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    request.expected_revision = Some(revision);
    replay(member.mutation_headers(), &request)
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    request.expected_revision = None;
    replay(
        with_if_match(member.mutation_headers(), &revision.to_string()),
        &request,
    )
    .await
    .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    let initial:i64=sqlx::query_scalar("UPDATE design_render_jobs SET request_hash=NULL WHERE study_id=$1 RETURNING study_revision")
        .bind(study).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        replay(member.mutation_headers(), &request).await.body["replayed"],
        true
    );
    replay(
        with_if_match(member.mutation_headers(), &initial.to_string()),
        &request,
    )
    .await
    .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    request.expected_revision = Some(u64::try_from(initial).unwrap());
    replay(member.mutation_headers(), &request)
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM worker_commands")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        1
    );
    db.cleanup().await.unwrap();
}

async fn no_manual_claim(app: &TestApp, token: &str, worker: Uuid) {
    let claim=send_json(app,Method::POST,"/api/v1/worker/claim",p406::worker_headers(token),
        Some(&json!({"worker_id":worker,"available_slots":1,"supported_kinds":["design.render"],"wait_ms":0}))).await;
    assert_eq!(claim.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn manual_render_reads_and_replay_reject_a_changed_plan_or_request() {
    let Some(db) = migrated_test_db_or_skip("render_corrupt_replay").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (study, _, _, job, revision) = failed_render(&app, manager, project, &member).await;
    let url = study_child_url(project, study, "/renders");
    let request = render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
    for column in ["source_ref", "request_id"] {
        sqlx::query(
            "UPDATE design_render_jobs SET
               source_ref=CASE WHEN $2='source_ref' THEN 'other-source' ELSE 'dev' END,
               request_id=CASE WHEN $2='request_id' THEN gen_random_uuid() ELSE request_id END
             WHERE study_id=$1",
        )
        .bind(study)
        .bind(column)
        .execute(&app.pool)
        .await
        .unwrap();
        let replay = request_render(
            &app,
            member.mutation_headers(),
            project,
            study,
            &request,
            Some("manual:original"),
        )
        .await;
        let detail = send_json(
            &app,
            Method::GET,
            &format!("{url}/{job}"),
            member.read_headers(),
            None,
        )
        .await;
        for read in [replay, detail] {
            assert_eq!(read.status, StatusCode::CONFLICT, "{column}");
            assert!(!read.text.contains("other-source"));
        }
        let list = send_json(&app, Method::GET, &url, member.read_headers(), None).await;
        assert_eq!(list.status, StatusCode::OK);
        assert_eq!(list.body["items"], json!([]));
        let retry = send_json(
            &app,
            Method::POST,
            &format!("{url}/{job}/retry"),
            member.mutation_headers(),
            Some(&json!({"expected_revision":revision})),
        )
        .await;
        assert_eq!(retry.status, StatusCode::CONFLICT, "{column}");
        let retained: (i64, i64) = sqlx::query_as(
            "SELECT revision, (SELECT count(*) FROM worker_commands) FROM design_studies WHERE id=$1",
        ).bind(study).fetch_one(&app.pool).await.unwrap();
        assert_eq!(retained, (i64::try_from(revision).unwrap(), 1));
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_displaced_render_command_does_not_block_its_study_or_take_a_neighbours_lease() {
    let Some(db) = migrated_test_db_or_skip("render_command_owner").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &["worker:register", "worker:claim", "worker:result"],
    )
    .await;
    let worker = register_design_worker(&app, &token).await;
    let request = render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
    let queue = async |title: &str| {
        let created = create_study(&app, &member, project, title, Some("Approved brief")).await;
        let study = serde_json::from_value(created.body["id"].clone()).unwrap();
        let posted = request_render(
            &app,
            member.mutation_headers(),
            project,
            study,
            &request,
            Some(title),
        )
        .await;
        assert_eq!(posted.status, StatusCode::OK, "{}", posted.text);
        let job: Uuid = serde_json::from_value(posted.body["job"]["id"].clone()).unwrap();
        let command: Uuid =
            serde_json::from_value(posted.body["job"]["command_id"].clone()).unwrap();
        (study, job, command)
    };
    let (study, job, own) = queue("displaced").await;
    let (_, other, foreign) = queue("unrelated").await;
    sqlx::query("UPDATE design_render_jobs SET command_id=$2 WHERE id=$1")
        .bind(job)
        .bind(foreign)
        .execute(&app.pool)
        .await
        .unwrap();
    let replay = request_render(
        &app,
        member.mutation_headers(),
        project,
        study,
        &request,
        Some("displaced"),
    )
    .await;
    let url = study_child_url(project, study, "/renders");
    let detail = send_json(
        &app,
        Method::GET,
        &format!("{url}/{job}"),
        member.read_headers(),
        None,
    )
    .await;
    let list = send_json(&app, Method::GET, &url, member.read_headers(), None).await;
    let claim = claim_design_render(&app, &token, worker).await;
    assert_eq!(claim["command_id"], json!(foreign));
    let safe: bool = sqlx::query_scalar(
        "SELECT a.state='failed' AND a.command_id=$3 AND a.failure_class='configuration'
             AND a.attempt=0 AND NOT a.retryable AND s.state='brief_approved'
             AND c.status='cancelled' AND c.lease_id IS NULL AND b.command_id=$4
             AND b.state='running' AND d.status='running' AND b.attempt=1
             AND EXISTS(SELECT FROM events WHERE type='design.round_failed'
                AND payload->>'job_id'=a.id::text AND payload->>'command_id'=$3::uuid::text)
         FROM design_render_jobs a JOIN design_render_jobs b ON b.id=$2
         JOIN design_studies s ON s.id=a.study_id JOIN worker_commands c ON c.id=$3
         JOIN worker_commands d ON d.id=$4 WHERE a.id=$1",
    )
    .bind(job)
    .bind(other)
    .bind(own)
    .bind(foreign)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(safe, "A damaged render must release the correct study");
    for response in [replay, detail] {
        assert_eq!(response.status, StatusCode::CONFLICT);
        assert!(!response.text.contains(&foreign.to_string()));
    }
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.body["items"], json!([]));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn manual_render_validates_both_copies_before_lease_and_keeps_other_studies_available() {
    let Some(db) = migrated_test_db_or_skip("p406_render_bad_command").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &["worker:register", "worker:claim", "worker:result"],
    )
    .await;
    let worker = register_design_worker(&app, &token).await;
    let queue = async |title: &str| {
        let created = create_study(&app, &member, project, title, Some("Keep this brief")).await;
        let study: Uuid = serde_json::from_value(created.body["id"].clone()).unwrap();
        let request = render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
        let submitted = request_render(
            &app,
            member.mutation_headers(),
            project,
            study,
            &request,
            Some(title),
        )
        .await;
        assert_eq!(submitted.status, StatusCode::OK, "{}", submitted.text);
        study
    };
    for kind in [
        "altered_command",
        "bad_command",
        "deep_command",
        "altered_plan",
        "deep_plan",
        "unreadable_variants",
        "limits",
        "request_id",
        "manifest",
        "issued_attempt",
        "wrong_job_attempt",
    ] {
        let study = queue(kind).await;
        match kind {
            "altered_command" => sqlx::query("UPDATE worker_commands SET payload=payload||'{\"source_ref\":\"other\"}' WHERE status='queued'"),
            "bad_command" => sqlx::query("UPDATE worker_commands SET payload='{}' WHERE status='queued'"),
            "issued_attempt" => sqlx::query("UPDATE worker_commands SET attempt=1 WHERE status='queued'"),
            "wrong_job_attempt" => sqlx::query("UPDATE design_render_jobs SET attempt=8 WHERE state='queued'"),
            "deep_command" => sqlx::query("UPDATE worker_commands SET payload=jsonb_set(payload,'{adapter_config}',jsonb_build_object('value',(repeat('[',180)||repeat(']',180))::jsonb)) WHERE status='queued'"),
            "altered_plan" => sqlx::query("UPDATE design_render_jobs SET source_ref='other' WHERE state='queued'"),
            "deep_plan" => sqlx::query("UPDATE design_render_jobs SET adapter_config=jsonb_build_object('value',(repeat('[',180)||repeat(']',180))::jsonb) WHERE state='queued'"),
            "unreadable_variants" => sqlx::query("UPDATE design_render_jobs SET variants='[{}]' WHERE state='queued'"),
            "limits" => sqlx::query("UPDATE design_render_jobs SET limits='{}' WHERE state='queued'"),
            "manifest" => sqlx::query("UPDATE design_render_jobs SET result_manifest='{}' WHERE state='queued'"),
            _ => sqlx::query("UPDATE design_render_jobs SET request_id=gen_random_uuid() WHERE state='queued'"),
        }.execute(&app.pool).await.unwrap();
        no_manual_claim(&app, &token, worker).await;
        let status:(String,String,i32,i32,bool,String,bool)=sqlx::query_as(
            "SELECT j.state,j.failure_class,j.task_attempts,j.infrastructure_attempts,j.retryable,c.status,c.lease_id IS NULL
             FROM design_render_jobs j JOIN worker_commands c ON c.id=j.command_id WHERE study_id=$1")
            .bind(study).fetch_one(&app.pool).await.unwrap();
        assert_eq!(
            status,
            (
                "failed".into(),
                "configuration".into(),
                0,
                0,
                false,
                "cancelled".into(),
                true
            ),
            "{kind}"
        );
        let read = send_json(
            &app,
            Method::GET,
            &study_url(project, study),
            member.read_headers(),
            None,
        )
        .await;
        assert_eq!(read.body["state"], "brief_approved");
        assert_eq!(read.body["brief"], "Keep this brief");
        let jobs = send_json(
            &app,
            Method::GET,
            &study_child_url(project, study, "/renders"),
            member.read_headers(),
            None,
        )
        .await;
        assert_eq!(jobs.status, StatusCode::OK, "{}", jobs.text);
    }
    let study = queue("healthy").await;
    let cmd = claim_design_render(&app, &token, worker).await;
    assert!(
        cmd["payload"]["output_prefix"]
            .as_str()
            .unwrap()
            .contains(&study.to_string())
    );
    assert_eq!(cmd["attempt"], 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn manual_render_skips_superseded_rounds_and_a_changed_brief_snapshot() {
    let Some(db) = migrated_test_db_or_skip("p406_render_superseded_round").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &["worker:register", "worker:claim", "worker:result"],
    )
    .await;
    let worker = register_design_worker(&app, &token).await;
    for change_round in [false, true] {
        let created = create_study(&app, &member, project, "Outdated", Some("Original")).await;
        let study: Uuid = serde_json::from_value(created.body["id"].clone()).unwrap();
        let render = render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
        let queued = request_render(
            &app,
            member.mutation_headers(),
            project,
            study,
            &render,
            None,
        )
        .await;
        assert_eq!(queued.status, StatusCode::OK, "{}", queued.text);
        let revision = queued.body["study"]["revision"].as_i64().unwrap();
        let query = if change_round {
            sqlx::query(
                "INSERT INTO design_rounds(id,study_id,round_number,brief_snapshot) VALUES(gen_random_uuid(),$1,2,'Next brief')",
            )
        } else {
            sqlx::query("UPDATE design_rounds SET brief_snapshot='Different' WHERE study_id=$1")
        };
        query.bind(study).execute(&app.pool).await.unwrap();
        no_manual_claim(&app, &token, worker).await;
        let status:(i64,String,String,i32)=sqlx::query_as(
            "SELECT s.revision,r.state,j.state,j.task_attempts FROM design_studies s
             JOIN design_render_jobs j ON j.study_id=s.id JOIN design_rounds r ON r.id=j.round_id WHERE s.id=$1")
            .bind(study).fetch_one(&app.pool).await.unwrap();
        assert_eq!(
            status,
            (revision, "render_requested".into(), "cancelled".into(), 0)
        );
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn manual_render_superseded_completion_preserves_newer_brief_and_exact_replay() {
    let Some(db) = migrated_test_db_or_skip("p406_render_late_result").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &[
            "worker:register",
            "worker:claim",
            "worker:result",
            "worker:lease",
            "worker:events",
        ],
    )
    .await;
    let first = create_study(&app, &member, project, "Old", "Original".into()).await;
    let study = serde_json::from_value(first.body["id"].clone()).unwrap();
    let (worker, cmd, _, result) =
        render_two_variant_fixture(&app, &member, &token, project, study).await;
    let revision: i64 = sqlx::query_scalar(
        "UPDATE design_studies SET state='draft',status='draft',revision=revision+1,
      brief='Revised' WHERE id=$1 RETURNING revision",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    for replay in [false, true] {
        let response = send_command_result(
            &app,
            &token,
            worker,
            &cmd,
            "succeeded",
            Some(result.clone()),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(
            response.header("x-atrium-idempotent-replay"),
            replay.then_some("true")
        );
    }
    let read = send_json(
        &app,
        Method::GET,
        &study_url(project, study),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(read.body["revision"], revision);
    assert_eq!(read.body["state"], "draft");
    assert_eq!(read.body["brief"], "Revised");
    let state: (String, String, String, i32, i32) = sqlx::query_as(
        "SELECT j.state,c.status,c.result->>'status',j.task_attempts,j.infrastructure_attempts
         FROM design_render_jobs j JOIN worker_commands c ON c.id=j.command_id WHERE study_id=$1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        state,
        (
            "cancelled".into(),
            "cancelled".into(),
            "succeeded".into(),
            0,
            0
        )
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM design_variants")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        0
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn manual_render_expiry_and_failure_respect_supersession_and_plan_damage() {
    let Some(db) = migrated_test_db_or_skip("p406_render_damaged").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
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
    let worker = register_design_worker(&app, &token).await;
    for when in ["queued", "expired", "result"] {
        for stale in [true, false] {
            let created = create_study(&app, &member, project, "Review", Some("Original")).await;
            let study: Uuid = serde_json::from_value(created.body["id"].clone()).unwrap();
            let render =
                render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
            let queued = request_render(
                &app,
                member.mutation_headers(),
                project,
                study,
                &render,
                None,
            )
            .await;
            assert_eq!(queued.status, StatusCode::OK, "{}", queued.text);
            let cmd = if when == "queued" {
                Value::Null
            } else {
                claim_design_render(&app, &token, worker).await
            };
            if stale {
                sqlx::query("UPDATE design_studies SET state='draft',status='draft',brief='Keep newer brief',revision=revision+1 WHERE id=$1")
                    .bind(study).execute(&app.pool).await.unwrap();
            } else {
                sqlx::query(
                    "UPDATE design_render_jobs SET plan_hash=repeat('0',64) WHERE study_id=$1",
                )
                .bind(study)
                .execute(&app.pool)
                .await
                .unwrap();
            }
            if when == "expired" {
                sqlx::query("UPDATE worker_commands SET lease_expires_at=now()-interval '1 minute' WHERE status='running'")
                    .execute(&app.pool).await.unwrap();
            }
            if when == "result" {
                for _ in 0..2 {
                    let response = send_command_result(
                        &app,
                        &token,
                        worker,
                        &cmd,
                        "failed",
                        None,
                        Some(
                            json!({"code":"build_failed","classification":"task","retryable":true,
                            "message":"Old error","details":{}}),
                        ),
                    )
                    .await;
                    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
                }
            } else {
                no_manual_claim(&app, &token, worker).await;
            }
            let status: (String, String, i32, i32, bool) = sqlx::query_as(
                "SELECT s.state,j.state,j.task_attempts,j.infrastructure_attempts,j.retryable
                 FROM design_render_jobs j JOIN design_studies s ON j.study_id=s.id WHERE s.id=$1",
            )
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .unwrap();
            let expected = if stale {
                ("draft", "cancelled")
            } else {
                ("brief_approved", "failed")
            };
            assert_eq!(
                status,
                (expected.0.into(), expected.1.into(), 0, 0, false),
                "{when} stale={stale}"
            );
        }
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn retry_cannot_revive_a_failed_render_after_the_brief_or_round_changes() {
    let Some(db) = migrated_test_db_or_skip("p406_render_stale").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (study, _, _, job, revision) = failed_render(&app, manager, project, &member).await;
    let changed = update_brief(
        &app,
        &member,
        project,
        study,
        json!({"expected_revision":revision,"brief":"A different brief"}),
        None,
    )
    .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    let retry_url = study_child_url(project, study, &format!("/renders/{job}/retry"));
    let retry = async |revision: u64| {
        let res = send_json(
            &app,
            Method::POST,
            &retry_url,
            member.mutation_headers(),
            Some(&json!({"expected_revision":revision})),
        )
        .await;
        assert_eq!(res.status, StatusCode::CONFLICT, "{}", res.text);
    };
    retry(revision + 1).await;
    let approved = approve_brief(&app, &member, project, study, Some(revision + 1)).await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    retry(revision + 2).await;
    let next = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        member.mutation_headers(),
        Some(&json!({"expected_revision":revision+2})),
    )
    .await;
    assert_eq!(next.status, StatusCode::OK, "{}", next.text);
    retry(revision + 3).await;
    let status: (String, String, i64) =
        sqlx::query_as("SELECT state,brief,revision FROM design_studies WHERE id=$1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(
        status,
        (
            "generating".into(),
            "A different brief".into(),
            i64::try_from(revision + 3).unwrap()
        )
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM worker_commands")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        1
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn manual_render_attempt_numbers_survive_claim_and_a_second_retry() {
    let Some(db) = migrated_test_db_or_skip("p406_render_attempts").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (study, token, worker, job, revision) =
        failed_render(&app, manager, project, &member).await;
    let retry_url = study_child_url(project, study, &format!("/renders/{job}/retry"));
    for (number, expected_revision) in [(2, revision), (3, revision + 2)] {
        let queued = send_json(
            &app,
            Method::POST,
            &retry_url,
            member.mutation_headers(),
            Some(&json!({"expected_revision":expected_revision})),
        )
        .await;
        assert_eq!(queued.status, StatusCode::OK, "{}", queued.text);
        assert_eq!(queued.body["job"]["attempt"], number);
        let command = claim_design_render(&app, &token, worker).await;
        assert_eq!(command["attempt"], number);
        p406::check_attempt_binding(&app, &token, worker, &command).await;
        let result = send_command_result(
            &app,
            &token,
            worker,
            &command,
            "failed",
            None,
            Some(
                json!({"code":"sandbox_start_failed","classification":"infrastructure",
                "retryable":true,"message":"Isolation unavailable.","details":{}}),
            ),
        )
        .await;
        assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        let detail = send_json(
            &app,
            Method::GET,
            &study_child_url(project, study, &format!("/renders/{job}")),
            member.read_headers(),
            None,
        )
        .await;
        assert_eq!(detail.body["attempt"], number);
        assert_eq!(detail.body["infrastructure_attempts"], number);
        assert_eq!(detail.body["task_attempts"], 0);
        assert_eq!(detail.body["retryable"], number < 3);
    }
    let limit = send_json(
        &app,
        Method::POST,
        &retry_url,
        member.mutation_headers(),
        Some(&json!({"expected_revision":revision+4})),
    )
    .await;
    assert_eq!(limit.status, StatusCode::CONFLICT);
    let attempts: Vec<i32> = sqlx::query_scalar(
        "SELECT attempt FROM worker_commands WHERE kind='design.render' ORDER BY attempt",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(attempts, vec![1, 2, 3]);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_new_generation_cannot_take_over_an_active_manual_render() {
    let Some(db) = migrated_test_db_or_skip("p406_render_exclusive").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (study, token, worker, job, revision) =
        failed_render(&app, manager, project, &member).await;
    let retry_url = study_child_url(project, study, &format!("/renders/{job}/retry"));
    let queued = send_json(
        &app,
        Method::POST,
        &retry_url,
        member.mutation_headers(),
        Some(&json!({"expected_revision":revision})),
    )
    .await;
    assert_eq!(queued.status, StatusCode::OK, "{}", queued.text);
    for running in [false, true] {
        if running {
            let command = claim_design_render(&app, &token, worker).await;
            assert_eq!(command["command_id"], queued.body["job"]["command_id"]);
        }
        let post = send_json(
            &app,
            Method::POST,
            &study_child_url(project, study, "/generations"),
            member.mutation_headers(),
            Some(&json!({"expected_revision":revision+1})),
        )
        .await;
        assert_eq!(post.status, StatusCode::CONFLICT);
        let status:(String,i64,String)=sqlx::query_as(
            "SELECT s.state,s.revision,j.state FROM design_studies s JOIN design_render_jobs j ON j.study_id=s.id WHERE s.id=$1")
            .bind(study).fetch_one(&app.pool).await.unwrap();
        assert_eq!(
            status,
            (
                "rendering".into(),
                i64::try_from(revision + 1).unwrap(),
                if running { "running" } else { "queued" }.into()
            )
        );
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM design_generation_jobs WHERE state='queued'"
        )
        .fetch_one(&app.pool)
        .await
        .unwrap(),
        0
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn retry_revalidates_the_approved_render_plan_before_creating_a_command() {
    let Some(db) = migrated_test_db_or_skip("p406_render_integrity").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let (study, _, _, job, revision) = failed_render(&app, manager, project, &member).await;
    let retry_url = study_child_url(project, study, &format!("/renders/{job}/retry"));
    sqlx::query("UPDATE design_render_jobs SET source_ref='other' WHERE study_id=$1")
        .bind(study)
        .execute(&app.pool)
        .await
        .unwrap();
    let retry = send_json(
        &app,
        Method::POST,
        &retry_url,
        member.mutation_headers(),
        Some(&json!({"expected_revision":revision})),
    )
    .await;
    assert_eq!(retry.status, StatusCode::CONFLICT);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM worker_commands")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        1
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn oversized_manual_render_rejects_jsonb_overhead_without_superseding_the_designer() {
    let Some(db) = migrated_test_db_or_skip("p406_render_overhead").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, _, member, ..) = p406::seed_design_project(&app).await;
    let created = create_study(&app, &member, project, "Keep plan", Some("Healthy preview")).await;
    let study: Uuid = serde_json::from_value(created.body["id"].clone()).unwrap();
    // The compact request is under 45 KiB. PostgreSQL's representation of this
    // allowed configuration includes spaces between the short array elements.
    let mut render = render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev");
    render
        .adapter_config
        .insert("options".to_owned(), json!(vec![0; 21_800]));
    assert!(serde_json::to_vec(&render).unwrap().len() < 45_000);
    let response = request_render(
        &app,
        member.mutation_headers(),
        project,
        study,
        &render,
        None,
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(response.text.contains("64 KiB"));
    let detail = send_json(
        &app,
        Method::GET,
        &study_url(project, study),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK);
    for key in ["generation_state", "generation_job_id", "revision", "state"] {
        assert_eq!(detail.body[key], created.body[key], "{key}");
    }
    let remaining: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM design_render_jobs),(SELECT count(*) FROM worker_commands),
         (SELECT count(*) FROM design_generation_jobs WHERE state='queued')",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(remaining, (0, 0, 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn configured_renderer_policy_applies_to_registration_heartbeat_study_and_claim() {
    use atrium_server::updates::{
        EXPECTED_COMMIT_ENV, EXPECTED_RENDERERS_ENV, EXPECTED_VERSION_ENV,
    };
    let Some(db) = migrated_test_db_or_skip("p406_expected_renderer").await else {
        return;
    };
    let app = TestApp::with_settings(
        &db,
        1024 * 1024,
        p207::short_sse_config(),
        std::sync::Arc::new(atrium_server::auth::SystemClock),
        |name| match name {
            EXPECTED_COMMIT_ENV => Some("abc1234".to_owned()),
            EXPECTED_VERSION_ENV => Some("0.1.0".to_owned()),
            EXPECTED_RENDERERS_ENV => Some(
                json!([{"name":"static-html","adapter_version":"0.2.0","protocol_versions":[1,2]}])
                    .to_string(),
            ),
            _ => None,
        },
    );
    let (_, manager, _, _, _, _, project, _, owner, _, member, ..) =
        p406::seed_design_project(&app).await;
    let created = create_study(&app, &member, project, "Renderer update", Some("Preview")).await;
    let study = serde_json::from_value(created.body["id"].clone()).unwrap();
    let render = request_render(
        &app,
        member.mutation_headers(),
        project,
        study,
        &render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev"),
        None,
    )
    .await;
    assert_eq!(render.status, StatusCode::OK, "{}", render.text);
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &["worker:register", "worker:claim", "worker:heartbeat"],
    )
    .await;
    let worker = register_design_worker(&app, &token).await;
    let read = async || {
        let detail = send_json(
            &app,
            Method::GET,
            &study_url(project, study),
            member.read_headers(),
            None,
        )
        .await;
        assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
        detail.body["render_availability"]["adapters"].clone()
    };
    let evidence = async || {
        sqlx::query_as::<_,(bool,bool,bool,bool,i64,i64)>(
        "SELECT w.stale_build,b.stale_build,b.stale_renderer,b.design_render_allowed,
              (SELECT count(*) FROM events WHERE type='worker.stale_build' AND worker_id=w.id),
              (SELECT count(*) FROM audit_events WHERE action='worker.stale_build' AND target_id=w.id)
         FROM workers w JOIN worker_build_status b ON b.worker_id=w.id WHERE w.id=$1")
        .bind(worker).fetch_one(&app.pool).await.unwrap()
    };
    let beat = async |version: &str, commit: &str, protocols: Option<Vec<u32>>| {
        let mut body = json!({"worker_id":worker,"status":"idle","load":{"used_slots":0,"capacity_slots":1},
            "version":version,"build_commit":commit,"capabilities_digest":"sha256:fixture"});
        if let Some(protocols) = protocols {
            body["capabilities"] = json!({"command_kinds":["design.render"],"sandboxes":["process"],"toolchains":[],
                "renderers":[{"name":"static-html","adapter_version":"0.2.0","protocol_versions":protocols}],
                "opencode":{"version":"0.15.2"}});
        }
        let response = send_json(
            &app,
            Method::POST,
            "/api/v1/worker/heartbeat",
            p406::worker_headers(&token),
            Some(&body),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["stale_build"].as_bool().unwrap()
    };
    no_manual_claim(&app, &token, worker).await;
    assert_eq!(read().await, json!([]));
    assert_eq!(evidence().await, (false, false, true, false, 1, 1));
    assert!(!beat("0.1.0", "abc1234", None).await);
    let refresh = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/stale-builds/refresh",
        owner.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(refresh.status, StatusCode::OK, "{}", refresh.text);
    assert_eq!(refresh.body["workers"][0]["stale_renderer"], true);
    assert_eq!(evidence().await, (false, false, true, false, 1, 1));
    assert!(!beat("0.1.0", "abc1234", Some(vec![1])).await);
    assert_eq!(evidence().await, (false, false, true, false, 2, 2));
    no_manual_claim(&app, &token, worker).await;
    assert!(beat("0.0.9", "abc1234", Some(vec![1, 2])).await);
    assert_eq!(evidence().await, (true, true, false, false, 3, 3));
    assert_eq!(read().await, json!([]));
    no_manual_claim(&app, &token, worker).await;
    assert!(beat("0.1.0", "", None).await);
    let snapshot = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/updates/stale-builds",
        owner.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        snapshot.body["workers"][0]["build_status"], "unknown",
        "{}",
        snapshot.text
    );
    assert_eq!(evidence().await, (true, true, false, false, 4, 4));
    no_manual_claim(&app, &token, worker).await;
    assert!(!beat("0.1.0", "abc1234", None).await);
    assert_eq!(evidence().await, (false, false, false, true, 4, 4));
    assert_eq!(read().await, json!(["static-html"]));
    // Both policies are compatible with this binary. The old assessment
    // cannot authorize the first claim under a different renderer policy.
    let changed = TestApp::with_settings(
        &db,
        1024 * 1024,
        p207::short_sse_config(),
        std::sync::Arc::new(atrium_server::auth::SystemClock),
        |name| match name {
            EXPECTED_COMMIT_ENV => Some("abc1234".to_owned()),
            EXPECTED_VERSION_ENV => Some("0.1.0".to_owned()),
            EXPECTED_RENDERERS_ENV => Some(
                json!([{"name":"static-html","adapter_version":"0.2.0","protocol_versions":[1]}])
                    .to_string(),
            ),
            _ => None,
        },
    );
    no_manual_claim(&changed, &token, worker).await;
    let command = claim_design_render(&app, &token, worker).await;
    assert_eq!(command["command_id"], render.body["job"]["command_id"]);
    assert_eq!(command["attempt"], 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn only_current_authorized_renderers_and_the_actual_gate_are_visible_on_the_study() {
    let Some(db) = migrated_test_db_or_skip("p406_render_availability").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, other, owner, _, member, viewer, ..) =
        p406::seed_design_project(&app).await;
    let created = create_study(&app, &member, project, "Preview", Some("First version")).await;
    assert_eq!(created.status, StatusCode::OK);
    let study: Uuid = serde_json::from_value(created.body["id"].clone()).unwrap();
    let read = async || {
        let detail = send_json(
            &app,
            Method::GET,
            &study_url(project, study),
            viewer.read_headers(),
            None,
        )
        .await;
        assert_eq!(detail.status, StatusCode::OK);
        assert!(!detail.text.contains("p406-design-worker"));
        assert_eq!(detail.body["revision"], created.body["revision"]);
        detail.body["render_availability"].clone()
    };
    let none = json!({"adapters":[]});
    let available = json!({"adapters":["static-html"]});
    assert_eq!(read().await, none);
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &["worker:register", "worker:claim"],
    )
    .await;
    let worker = register_design_worker(&app, &token).await;
    assert_eq!(read().await, available);
    // Old servers could store an assessment even for ambiguous registrations.
    // Preserve the row but require a new assessment before advertising it.
    sqlx::query("DELETE FROM worker_build_status WHERE worker_id=$1")
        .bind(worker)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(read().await, none);
    sqlx::query("INSERT INTO worker_build_status(worker_id,build_status,renderer_status,renderers,evaluated_at)
                 SELECT id,'unknown','unknown',capabilities->'renderers',now() FROM workers WHERE id=$1")
        .bind(worker).execute(&app.pool).await.unwrap();
    assert_eq!(read().await, none);
    assert_eq!(register_design_worker(&app, &token).await, worker);
    assert_eq!(read().await, available);
    // A worker with a foreign project token, restricted team or no claim grant is invisible.
    sqlx::query("UPDATE agent_token_projects SET project_id=$1 WHERE token_id IN (SELECT id FROM agent_tokens WHERE worker_id=$2)")
        .bind(other).bind(worker).execute(&app.pool).await.unwrap();
    assert_eq!(read().await, none);
    sqlx::query("UPDATE agent_token_projects SET project_id=$1 WHERE token_id IN (SELECT id FROM agent_tokens WHERE worker_id=$2)")
        .bind(project).bind(worker).execute(&app.pool).await.unwrap();
    let narrowed = sqlx::query("INSERT INTO agent_token_teams(token_id,team_id)
        SELECT a.id,t.id FROM agent_tokens a CROSS JOIN teams t WHERE a.worker_id=$1 AND t.project_id=$2 AND t.is_default")
        .bind(worker).bind(project).execute(&app.pool).await.unwrap();
    assert_eq!(narrowed.rows_affected(), 1);
    assert_eq!(read().await, none);
    sqlx::query("DELETE FROM agent_token_teams WHERE token_id IN (SELECT id FROM agent_tokens WHERE worker_id=$1)")
        .bind(worker).execute(&app.pool).await.unwrap();
    sqlx::query("UPDATE agent_tokens SET scopes=ARRAY['worker:register'] WHERE worker_id=$1")
        .bind(worker)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(read().await, none);
    sqlx::query(
        "UPDATE agent_tokens SET scopes=ARRAY['worker:register','worker:claim'] WHERE worker_id=$1",
    )
    .bind(worker)
    .execute(&app.pool)
    .await
    .unwrap();
    for (stale, expired, kinds, version) in [
        (true, false, "design.render", 1),
        (false, true, "design.render", 1),
        (false, false, "design.generate", 1),
        (false, false, "design.render", 2),
    ] {
        sqlx::query("UPDATE workers SET stale_build=$2,
            last_heartbeat_at=now()-(CASE WHEN $3 THEN interval '1 day' ELSE interval '0' END),
            capabilities=jsonb_set(jsonb_set(capabilities,'{command_kinds}',jsonb_build_array($4::text)),
               '{renderers,0,protocol_versions}',jsonb_build_array($5::int)) WHERE id=$1")
            .bind(worker).bind(stale).bind(expired).bind(kinds).bind(version).execute(&app.pool).await.unwrap();
        assert_eq!(read().await, none, "{stale} {expired} {kinds} {version}");
    }
    sqlx::query(
        "UPDATE workers SET capabilities=jsonb_set(capabilities,'{renderers}',$2) WHERE id=$1",
    )
    .bind(worker)
    .bind(json!([
        {"name":"playwright-web","protocol_versions":[1,2]},
        {"name":"static-html","protocol_versions":[1]},
        {"name":"unknown","protocol_versions":[1]},
        {"name":"static-html","protocol_versions":[1]},
        {"name":"blazor-static","protocol_versions":[2]}
    ]))
    .execute(&app.pool)
    .await
    .unwrap();
    // Historical malformed and duplicate registrations cannot advertise a preview.
    assert_eq!(read().await, none);
    let renderers = json!([
        {"name":"playwright-web","adapter_version":"0.1.0","protocol_versions":[1,2]},
        {"name":"static-html","adapter_version":"0.1.0","protocol_versions":[1]},
        {"name":"blazor-static","adapter_version":"0.1.0","protocol_versions":[2]}
    ]);
    sqlx::query(
        "UPDATE workers SET capabilities=jsonb_set(capabilities,'{renderers}',$2) WHERE id=$1",
    )
    .bind(worker)
    .bind(renderers)
    .execute(&app.pool)
    .await
    .unwrap();
    let refresh = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/stale-builds/refresh",
        owner.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(refresh.status, StatusCode::OK);
    let ready = json!(["static-html", "playwright-web"]);
    assert_eq!(read().await, json!({"adapters":ready}));
    sqlx::query("INSERT INTO project_schedules(project_id,enabled,timezone,windows) VALUES($1,true,'UTC','[]')")
        .bind(project).execute(&app.pool).await.unwrap();
    assert_eq!(
        read().await,
        json!({"adapters":ready,"gate":"outside_schedule"})
    );
    sqlx::query("UPDATE project_schedules SET enabled=false WHERE project_id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE projects SET status='archived',archived_at=now() WHERE id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        read().await,
        json!({"adapters":ready,"gate":"project_inactive"})
    );
    sqlx::query("UPDATE projects SET status='active',archived_at=NULL WHERE id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let pause = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        owner.mutation_headers(),
        Some(&json!({"expected_revision":1})),
    )
    .await;
    assert_eq!(pause.status, StatusCode::OK, "{}", pause.text);
    assert_eq!(read().await, json!({"adapters":ready,"gate":"loop_paused"}));
    sqlx::query("UPDATE project_loops SET state='active',deadline_at=now()-interval '1 minute' WHERE project_id=$1")
        .bind(project).execute(&app.pool).await.unwrap();
    assert_eq!(read().await, json!({"adapters":ready,"gate":"loop_paused"}));
    sqlx::query("UPDATE agent_tokens SET revoked_at=now() WHERE worker_id=$1")
        .bind(worker)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(read().await, json!({"adapters":[],"gate":"loop_paused"}));
    let wrong = send_json(
        &app,
        Method::GET,
        &study_url(other, study),
        viewer.read_headers(),
        None,
    )
    .await;
    wrong.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert!(!wrong.text.contains("render_availability"));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM worker_commands")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        0
    );
    db.cleanup().await.unwrap();
}
