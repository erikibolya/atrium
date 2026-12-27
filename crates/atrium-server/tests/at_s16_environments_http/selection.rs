//! A human confirms a selection before composition. The outbound request and
//! the final manifest must still refer to that selection and an authorized user.

use super::*;
use p7_03_support::TestResponse;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use support::db::{TestDatabase, during_write, wait_for_lock_wait};
use tokio::sync::Notify;

#[derive(Default)]
struct Composition {
    calls: AtomicUsize,
    started: Notify,
    resume: Notify,
    pause: bool,
}

impl ProviderHttpTransport for Composition {
    fn send<'a>(&'a self, _: &'a HttpRequestTemplate) -> ProviderFuture<'a, ProviderHttpResponse> {
        Box::pin(async {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.started.notify_one();
            if self.pause {
                self.resume.notified().await;
            }
            Ok(fixture_response(json!({
                "id": 100, "status": "succeeded", "composed_commit_sha": MERGE_C,
                "tree_sha": MERGE_D, "artifact_digest": format!("sha256:{}", "8".repeat(64)),
                "source_commits": [MERGE_A], "base_commit": "0".repeat(40),
                "verified_ancestors": ["0".repeat(40), MERGE_A],
                "tests_passed": true, "test_summary": "Composed tree checked"
            })))
        })
    }
}

struct Beta {
    app: TestApp,
    project: Uuid,
    member: Uuid,
    task: Uuid,
    environment: Uuid,
    headers: HeaderMap,
    transport: Arc<Composition>,
}

impl Beta {
    async fn new(db: &TestDatabase, pause: bool) -> Self {
        let transport = Arc::new(Composition {
            pause,
            ..Composition::default()
        });
        let binding = "secret://atrium/compose-fixture";
        let resolver = MapSecretResolver::new([(binding.to_owned(), "fixture".to_owned())]);
        let provider = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
        let app = TestApp::new_with_providers(
            db,
            now(),
            EnvironmentProviderRegistry::with_fake_and_gitea(provider),
        );
        let pool = &app.pool;
        let owner = seed_account(pool, "owner@example.test", "owner").await;
        let member = seed_account(pool, "member@example.test", "member").await;
        let project = seed_project(pool, "selection", "Selection", owner).await;
        add_membership(pool, project, member, "member", owner).await;
        seed_secret_binding(
            pool,
            project,
            owner,
            "gitea_actions",
            binding,
            "https://gitea.example.invalid/atrium/compose-fixture",
        )
        .await;
        let beta = create_env(
            &app, login(&app, "owner@example.test").await.mutation_headers(), project,
            json!({
                "name":"Beta", "slug":"beta", "kind":"beta", "deploy_policy":"manual",
                "provider_config":{
                    "provider":"gitea_actions", "base_url":"https://gitea.example.invalid",
                    "repository":"atrium/compose-fixture", "workflow":"deploy.yml", "secret_ref":binding
                }
            }),
        ).await;
        assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
        let environment = Uuid::parse_str(&env_id(&beta)).unwrap();
        let task =
            seed_done_task_with_merge(pool, project, "Selected", "done", Some(MERGE_A)).await;
        let headers = login(&app, "member@example.test").await.mutation_headers();
        Self {
            app,
            project,
            member,
            task,
            environment,
            headers,
            transport,
        }
    }

    fn request(&self) -> Value {
        json!({
            "name":"Beta 1", "task_ids":[self.task], "environment_id":self.environment,
            "tests_passed":true, "test_summary":"Ready for a build"
        })
    }

    async fn submit(&self, body: Value) -> TestResponse {
        send_json(
            &self.app,
            Method::POST,
            &format!("/api/v1/projects/{}/environment-candidates", self.project),
            self.headers.clone(),
            Some(&body),
        )
        .await
    }

    async fn freeze(&self) -> String {
        let response = self.submit(self.request()).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        self.check(1, 1).await;
        response.body["id"].as_str().unwrap().to_owned()
    }

    async fn deploy(&self, environment: Uuid, candidate: &str, direct: bool) -> TestResponse {
        if direct {
            trigger(
                &self.app,
                self.headers.clone(),
                self.project,
                &environment.to_string(),
                json!({"source_type":"candidate","commit_sha":MERGE_C,"candidate_id":candidate}),
            )
            .await
        } else {
            promote_beta_candidate(
                &self.app,
                self.headers.clone(),
                self.project,
                &environment.to_string(),
                candidate,
                json!({"expected_revision":1}),
            )
            .await
        }
    }

    async fn check(&self, calls: usize, frozen: i64) {
        assert_eq!(self.transport.calls.load(Ordering::SeqCst), calls);
        let counts: (i64,i64,i64,i64,i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM environment_candidates WHERE project_id=$1),
                    (SELECT count(*) FROM environment_candidate_tasks WHERE task_id=$2),
                    (SELECT count(*) FROM events WHERE project_id=$1 AND type='environment.candidate_created'),
                    (SELECT count(*) FROM audit_events WHERE project_id=$1 AND action='environment.candidate_created'),
                    (SELECT count(*) FROM environment_deployments WHERE project_id=$1)"
        ).bind(self.project).bind(self.task).fetch_one(&self.app.pool).await.unwrap();
        assert_eq!(counts, (frozen, frozen, frozen, frozen, 0));
    }
}

#[tokio::test]
async fn revision_checks_precede_composition_and_replay() {
    let Some(db) = migrated_test_db_or_skip("candidate_revisions").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let mut body = beta.request();
    body["expected_task_revisions"] = json!([2]);
    beta.submit(body.clone())
        .await
        .assert_error(StatusCode::CONFLICT, "revision_conflict");
    body["expected_task_revisions"] = json!([1]);
    body["expected_revision"] = json!(2);
    beta.submit(body.clone())
        .await
        .assert_error(StatusCode::CONFLICT, "revision_conflict");
    body["expected_revision"] = json!(1);
    for revisions in [json!([]), json!([0]), json!([1, 1])] {
        let mut bad = body.clone();
        bad["expected_task_revisions"] = revisions;
        beta.submit(bad)
            .await
            .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    beta.check(0, 0).await;
    let frozen = beta.submit(body.clone()).await;
    assert_eq!(frozen.status, StatusCode::OK, "{}", frozen.text);
    assert_eq!(
        frozen.body["manifest"]["tasks"][0]["task_id"],
        json!(beta.task)
    );
    let persisted: Value =
        sqlx::query_scalar("SELECT manifest FROM environment_candidates WHERE project_id=$1")
            .bind(beta.project)
            .fetch_one(&beta.app.pool)
            .await
            .unwrap();
    assert_eq!(persisted["verification"]["tasks"][0]["task_revision"], 1);
    assert_eq!(persisted["verification"]["environment_revision"], 1);
    let replay = beta.submit(body.clone()).await;
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body, frozen.body);
    sqlx::query("UPDATE tasks SET revision=revision+1 WHERE id=$1 RETURNING id")
        .bind(beta.task)
        .fetch_one(&beta.app.pool)
        .await
        .unwrap();
    beta.submit(body)
        .await
        .assert_error(StatusCode::CONFLICT, "revision_conflict");
    beta.check(1, 1).await;
}

async fn while_composing(change: &str) {
    let Some(db) = migrated_test_db_or_skip("candidate_during_provider").await else {
        return;
    };
    let beta = Beta::new(&db, true).await;
    // Legacy callers also have to keep the inputs observed by the server.
    let action = beta.submit(beta.request());
    tokio::pin!(action);
    tokio::select! {
        response = &mut action => panic!("provider was not called: {}", response.status),
        () = beta.transport.started.notified() => {}
    }
    let (sql, id, status, code) = match change {
        "task" => (
            "UPDATE tasks SET title='Edited',revision=revision+1 WHERE id=$1 RETURNING id",
            beta.task,
            StatusCode::CONFLICT,
            "revision_conflict",
        ),
        "environment" => (
            "UPDATE environments SET name='New target',revision=revision+1 WHERE id=$1 RETURNING id",
            beta.environment,
            StatusCode::CONFLICT,
            "revision_conflict",
        ),
        "membership" => (
            "DELETE FROM project_memberships WHERE account_id=$1 RETURNING project_id",
            beta.member,
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        "binding" => (
            "DELETE FROM environment_secret_bindings WHERE project_id=$1 RETURNING id",
            beta.project,
            StatusCode::CONFLICT,
            "conflict",
        ),
        _ => unreachable!(),
    };
    tokio::time::timeout(
        Duration::from_secs(5),
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .fetch_one(&beta.app.pool),
    )
    .await
    .expect("no lock during provider I/O")
    .unwrap();
    beta.transport.resume.notify_one();
    action.await.assert_error(status, code);
    beta.check(1, 0).await;
}

#[tokio::test]
async fn task_revision_changed_during_composition() {
    while_composing("task").await;
}

#[tokio::test]
async fn beta_changed_during_composition() {
    while_composing("environment").await;
}

#[tokio::test]
async fn membership_lost_during_composition() {
    while_composing("membership").await;
}

#[tokio::test]
async fn binding_removed_during_composition() {
    while_composing("binding").await;
}

#[tokio::test]
async fn a_revoked_session_cannot_freeze_while_audit_is_pending() {
    let Some(db) = migrated_test_db_or_skip("candidate_audit").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let pool = &beta.app.pool;
    let response = during_write(pool, "audit_events", beta.submit(beta.request()), async {
        sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
            .bind(beta.member)
            .fetch_one(pool)
            .await
            .unwrap();
    })
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    beta.check(1, 0).await;
}

#[tokio::test]
async fn a_changed_token_cannot_start_composition_or_replay_a_frozen_candidate() {
    let Some(db) = migrated_test_db_or_skip("candidate_replay_auth").await else {
        return;
    };
    let mut beta = Beta::new(&db, false).await;
    for existing in [false, true] {
        if existing {
            let frozen = beta.submit(beta.request()).await;
            assert_eq!(frozen.status, StatusCode::OK, "{}", frozen.text);
        }
        let pool = &beta.app.pool;
        let (token, id) = create_pat(
            pool,
            beta.member,
            &[beta.project],
            &["environment:deploy"],
            false,
            if existing { "replay" } else { "compose" },
        )
        .await;
        let original = std::mem::replace(&mut beta.headers, bearer_headers(&token));
        {
            let mut gate = pool.begin().await.unwrap();
            sqlx::query("LOCK TABLE environment_candidates IN ACCESS EXCLUSIVE MODE")
                .execute(gate.as_mut())
                .await
                .unwrap();
            let action = beta.submit(beta.request());
            tokio::pin!(action);
            tokio::select! {
                response = &mut action => panic!("request did not check for replay: {}",response.status),
                () = wait_for_lock_wait(pool,"environment_candidates",Some(false),"candidate lookup") => {}
            }
            sqlx::query("UPDATE personal_access_tokens SET scopes=ARRAY['project:read'] WHERE id=$1 RETURNING id")
                .bind(id).fetch_one(gate.as_mut()).await.unwrap();
            gate.commit().await.unwrap();
            action
                .await
                .assert_error(StatusCode::FORBIDDEN, "forbidden");
        }
        beta.headers = original;
        beta.check(usize::from(existing), i64::from(existing)).await;
    }
}

#[tokio::test]
async fn a_busy_task_or_review_must_be_verified_before_calling_the_provider() {
    let Some(db) = migrated_test_db_or_skip("candidate_busy").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    for query in [
        "SELECT id FROM tasks WHERE id=$1 FOR NO KEY UPDATE",
        "SELECT id FROM runs WHERE task_id=$1 FOR NO KEY UPDATE",
        "SELECT id FROM review_decisions WHERE task_id=$1 FOR NO KEY UPDATE",
    ] {
        let mut writer = beta.app.pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(query))
            .bind(beta.task)
            .fetch_one(writer.as_mut())
            .await
            .unwrap();
        let response = tokio::time::timeout(Duration::from_secs(5), beta.submit(beta.request()))
            .await
            .expect("busy evidence must not stall other requests");
        writer.rollback().await.unwrap();
        response.assert_error(StatusCode::CONFLICT, "conflict");
        beta.check(0, 0).await;
    }
    let retry = beta.submit(beta.request()).await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    beta.check(1, 1).await;
}

#[tokio::test]
async fn replay_checks_the_original_candidate_before_returning_its_manifest() {
    let Some(db) = migrated_test_db_or_skip("candidate_receipt").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let frozen = beta.submit(beta.request()).await;
    assert_eq!(frozen.status, StatusCode::OK, "{}", frozen.text);
    for (path, value) in [
        ("{verification,verified}", json!(false)),
        ("{tasks,0,task_id}", json!(Uuid::now_v7())),
        (
            "{verification,artifact_digest}",
            json!(format!("sha256:{}", "9".repeat(64))),
        ),
        ("{tasks}", json!([])),
        ("{test_summary}", json!("Unconfirmed replacement")),
        ("{verification,provider}", json!("another")),
        (
            "{verification,tasks,0,review_decision_id}",
            json!(Uuid::now_v7()),
        ),
        ("{verification,tasks,0,run_id}", json!(Uuid::now_v7())),
        ("{verification,tasks,0,verify_exit_code}", json!(1)),
        ("{verification,tasks}", json!([])),
        ("{verification,tasks,0,task_revision}", json!(0)),
        ("{verification,environment_revision}", json!(-1)),
        ("{verification,tasks,0,merge_commit}", json!(MERGE_C)),
        ("{verification,tasks,0,task_id}", json!(Uuid::now_v7())),
    ] {
        let before: Value =
            sqlx::query_scalar("SELECT manifest FROM environment_candidates WHERE project_id=$1")
                .bind(beta.project)
                .fetch_one(&beta.app.pool)
                .await
                .unwrap();
        sqlx::query("UPDATE environment_candidates SET manifest=jsonb_set(manifest,$2::text::text[],$3) WHERE project_id=$1")
            .bind(beta.project).bind(path).bind(value).execute(&beta.app.pool).await.unwrap();
        let replay = beta.submit(beta.request()).await;
        replay.assert_error(StatusCode::CONFLICT, "conflict");
        assert!(replay.header("x-atrium-idempotent-replay").is_none());
        beta.check(1, 1).await;
        sqlx::query("UPDATE environment_candidates SET manifest=$2 WHERE project_id=$1")
            .bind(beta.project)
            .bind(before)
            .execute(&beta.app.pool)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn historical_revisions_are_optional_and_replay_never_rewrites_the_original_manifest() {
    let Some(db) = migrated_test_db_or_skip("candidate_legacy").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    // Reproduce the original writer's audit shape in this isolated DB.
    // The audit is append-only, including during this test.
    sqlx::raw_sql(
        "CREATE FUNCTION legacy_candidate_receipt() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           NEW.metadata := NEW.metadata - 'manifest_sha256' - 'destination_sha256';
           RETURN NEW;
         END; $$;
         CREATE TRIGGER legacy_candidate_receipt BEFORE INSERT ON audit_events
         FOR EACH ROW WHEN (NEW.action='environment.candidate_created')
         EXECUTE FUNCTION legacy_candidate_receipt();",
    )
    .execute(&beta.app.pool)
    .await
    .unwrap();
    let frozen = beta.freeze().await;
    let original: Value = sqlx::query_scalar(
        "UPDATE environment_candidates SET manifest=manifest #- '{verification,environment_revision}'
            #- '{verification,tasks,0,task_revision}' WHERE project_id=$1 RETURNING manifest",
    ).bind(beta.project).fetch_one(&beta.app.pool).await.unwrap();
    sqlx::query("UPDATE tasks SET revision=revision+1 WHERE id=$1")
        .bind(beta.task)
        .execute(&beta.app.pool)
        .await
        .unwrap();
    let mut body = beta.request();
    body["expected_task_revisions"] = json!([2]);
    body["expected_revision"] = json!(1);
    let replay = beta.submit(body).await;
    assert_eq!(
        replay.header("x-atrium-idempotent-replay"),
        Some("true"),
        "{}",
        replay.text
    );
    assert_eq!(replay.body["id"], frozen);
    let after: Value =
        sqlx::query_scalar("SELECT manifest FROM environment_candidates WHERE project_id=$1")
            .bind(beta.project)
            .fetch_one(&beta.app.pool)
            .await
            .unwrap();
    assert_eq!(after, original);
    beta.check(1, 1).await;
}

#[tokio::test]
async fn later_valid_revisions_cannot_replace_or_remove_the_audited_selection() {
    let Some(db) = migrated_test_db_or_skip("candidate_revisions_audit").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let frozen = beta.freeze().await;
    let pool = &beta.app.pool;
    sqlx::query("UPDATE tasks SET revision=2 WHERE id=$1")
        .bind(beta.task)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE environments SET revision=2 WHERE id=$1")
        .bind(beta.environment)
        .execute(pool)
        .await
        .unwrap();
    let original: Value =
        sqlx::query_scalar("SELECT manifest FROM environment_candidates WHERE project_id=$1")
            .bind(beta.project)
            .fetch_one(pool)
            .await
            .unwrap();
    for edit in [
        "jsonb_set($2,'{verification,tasks,0,task_revision}','2'::jsonb)",
        "jsonb_set($2,'{verification,environment_revision}','2'::jsonb)",
        "$2::jsonb #- '{verification,environment_revision}' #- '{verification,tasks,0,task_revision}'",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE environment_candidates SET manifest={edit} WHERE project_id=$1"
        )))
        .bind(beta.project)
        .bind(&original)
        .execute(pool)
        .await
        .unwrap();
        beta.submit(beta.request())
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
        beta.deploy(beta.environment, &frozen, true)
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
        beta.check(1, 1).await;
    }
    sqlx::query("UPDATE environment_candidates SET manifest=$2 WHERE project_id=$1")
        .bind(beta.project)
        .bind(original)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(
        beta.submit(beta.request())
            .await
            .header("x-atrium-idempotent-replay"),
        Some("true")
    );
    beta.check(1, 1).await;
}

#[tokio::test]
async fn a_removed_beta_cannot_transfer_its_frozen_candidate_to_another_destination() {
    let Some(db) = migrated_test_db_or_skip("candidate_orphan").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let frozen = beta.freeze().await;
    let headers = login(&beta.app, "owner@example.test")
        .await
        .mutation_headers();
    let deleted = send(
        &beta.app,
        Method::DELETE,
        &format!(
            "/api/v1/projects/{}/environments/{}?expected_revision=1",
            beta.project, beta.environment
        ),
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.text);
    let next = create_env(
        &beta.app,
        headers,
        beta.project,
        json!({
            "name":"New beta", "slug":"beta", "kind":"beta", "deploy_policy":"manual",
            "provider_config":{"provider":"fake","fake_outcome":"succeed"}
        }),
    )
    .await;
    assert_eq!(next.status, StatusCode::OK, "{}", next.text);
    let replacement = Uuid::parse_str(&env_id(&next)).unwrap();
    for direct in [true, false] {
        let reply = beta.deploy(replacement, &frozen, direct).await;
        reply.assert_error(StatusCode::CONFLICT, "conflict");
        beta.check(1, 1).await;
        assert_eq!(
            provider_dispatch_count(&beta.app.pool, &env_id(&next)).await,
            0
        );
    }
}

#[tokio::test]
async fn superseded_and_reassigned_candidates_are_history_only_for_both_deployment_routes() {
    let Some(db) = migrated_test_db_or_skip("candidate_superseded").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let frozen = beta.freeze().await;
    sqlx::query("UPDATE environment_candidates SET status='superseded' WHERE project_id=$1")
        .bind(beta.project)
        .execute(&beta.app.pool)
        .await
        .unwrap();
    for direct in [false, true] {
        let reply = beta.deploy(beta.environment, &frozen, direct).await;
        reply.assert_error(StatusCode::CONFLICT, "conflict");
        beta.check(1, 1).await;
    }
    beta.submit(beta.request())
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    let headers = login(&beta.app, "owner@example.test")
        .await
        .mutation_headers();
    let next = create_env(
        &beta.app,
        headers,
        beta.project,
        json!({
            "name":"New beta", "slug":"beta-2", "kind":"beta", "deploy_policy":"manual",
            "provider_config":{"provider":"fake","fake_outcome":"succeed"}
        }),
    )
    .await;
    let next_id = Uuid::parse_str(&env_id(&next)).unwrap();
    sqlx::query(
        "UPDATE environment_candidates SET status='frozen',environment_id=$2 WHERE project_id=$1",
    )
    .bind(beta.project)
    .bind(next_id)
    .execute(&beta.app.pool)
    .await
    .unwrap();
    for direct in [false, true] {
        beta.deploy(next_id, &frozen, direct)
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
        beta.check(1, 1).await;
    }
}

#[tokio::test]
async fn a_missing_task_link_blocks_replay_and_dispatch() {
    let Some(db) = migrated_test_db_or_skip("candidate_link").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let frozen = beta.freeze().await;
    sqlx::query("DELETE FROM environment_candidate_tasks WHERE task_id=$1 RETURNING candidate_id")
        .bind(beta.task)
        .fetch_one(&beta.app.pool)
        .await
        .unwrap();
    beta.submit(beta.request())
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    for direct in [true, false] {
        beta.deploy(beta.environment, &frozen, direct)
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
    }
    assert_eq!(beta.transport.calls.load(Ordering::SeqCst), 1);
    let counts:(i64,i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM environment_candidate_tasks),(SELECT count(*) FROM environment_deployments)",
    ).fetch_one(&beta.app.pool).await.unwrap();
    assert_eq!(counts, (0, 0));
}

#[tokio::test]
async fn an_existing_beta_with_a_different_workflow_must_not_reuse_a_frozen_tree() {
    let Some(db) = migrated_test_db_or_skip("candidate_destination").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let frozen = beta.freeze().await;
    let owner = login(&beta.app, "owner@example.test")
        .await
        .mutation_headers();
    let mut config: Value =
        sqlx::query_scalar("SELECT provider_config FROM environments WHERE id=$1")
            .bind(beta.environment)
            .fetch_one(&beta.app.pool)
            .await
            .unwrap();
    let url = format!(
        "/api/v1/projects/{}/environments/{}",
        beta.project, beta.environment
    );
    config["candidate_workflow"] = json!("another.yml");
    let changed = send_json(
        &beta.app,
        Method::PATCH,
        &url,
        owner,
        Some(&json!({"expected_revision":1,"provider_config":config})),
    )
    .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    beta.submit(beta.request())
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    beta.deploy(beta.environment, &frozen, true)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    let promotion = promote_beta_candidate(
        &beta.app,
        beta.headers.clone(),
        beta.project,
        &beta.environment.to_string(),
        &frozen,
        json!({"expected_revision":2}),
    )
    .await;
    promotion.assert_error(StatusCode::CONFLICT, "conflict");
    beta.check(1, 1).await;
}

#[tokio::test]
async fn two_matching_copies_cannot_replace_the_original_ancestry_or_review() {
    let Some(db) = migrated_test_db_or_skip("candidate_matching_copies").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let frozen = beta.freeze().await;
    let saved: Value =
        sqlx::query_scalar("SELECT manifest FROM environment_candidates WHERE project_id=$1")
            .bind(beta.project)
            .fetch_one(&beta.app.pool)
            .await
            .unwrap();
    let new_id = Uuid::now_v7();
    let mut altered = saved.clone();
    altered["verified_ancestors"]
        .as_array_mut()
        .unwrap()
        .push(json!(MERGE_B));
    altered["verification"]["verified_ancestors"] = altered["verified_ancestors"].clone();
    for (index, manifest) in [altered, saved].into_iter().enumerate() {
        let mut manifest = manifest;
        if index == 1 {
            sqlx::query("INSERT INTO review_decisions(id,task_id,run_id,source,verdict,created_at)
                 SELECT $2,task_id,run_id,'reviewer_agent','approve',created_at + interval '1 minute'
                 FROM review_decisions WHERE task_id=$1 RETURNING id")
                .bind(beta.task).bind(new_id).fetch_one(&beta.app.pool).await.unwrap();
            manifest["verification"]["tasks"][0]["review_decision_id"] = json!(new_id);
        }
        sqlx::query("UPDATE environment_candidates SET manifest=$2 WHERE project_id=$1")
            .bind(beta.project)
            .bind(manifest)
            .execute(&beta.app.pool)
            .await
            .unwrap();
        beta.submit(beta.request())
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
        beta.deploy(beta.environment, &frozen, true)
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
        beta.check(1, 1).await;
    }
}

async fn revoke_before_dispatch(direct: bool) {
    let Some(db) = migrated_test_db_or_skip("candidate_pre_dispatch").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let frozen = beta.freeze().await;
    let pool = &beta.app.pool;
    let response = during_write(
        pool,
        "audit_events",
        beta.deploy(beta.environment, &frozen, direct),
        async {
            sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
                .bind(beta.member)
                .fetch_one(pool)
                .await
                .unwrap();
        },
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    beta.check(1, 1).await;
    let writes: (i64,i64,i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM environment_dispatch_claims),
                (SELECT count(*) FROM environment_deployment_events),
                (SELECT count(*) FROM audit_events WHERE action='environment.deployment_requested')",
    ).fetch_one(pool).await.unwrap();
    assert_eq!(writes, (0, 0, 0));
}

#[tokio::test]
async fn recheck_session_before_a_direct_candidate_dispatch() {
    revoke_before_dispatch(true).await;
}

#[tokio::test]
async fn recheck_session_before_a_manual_promotion() {
    revoke_before_dispatch(false).await;
}

#[tokio::test]
async fn replay_uses_the_original_receipt_when_the_lookup_column_is_damaged() {
    let Some(db) = migrated_test_db_or_skip("candidate_digest_lookup").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    beta.freeze().await;
    for sql in [
        "UPDATE environment_candidates SET request_digest=NULL WHERE project_id=$1",
        "UPDATE environment_candidates SET request_digest=repeat('e',64),
             manifest=manifest - 'request_digest' #- '{verification,request_digest}' WHERE project_id=$1",
        "UPDATE environment_candidates SET environment_id=NULL WHERE project_id=$1",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql)).bind(beta.project).execute(&beta.app.pool).await.unwrap();
        let response = beta.submit(beta.request()).await;
        assert_eq!(response.status,StatusCode::CONFLICT, "{sql}");
        assert!(response.header("x-atrium-idempotent-replay").is_none());
        beta.check(1,1).await;
    }
}

#[tokio::test]
async fn replay_and_promotion_require_the_same_review_even_if_another_review_approved() {
    let Some(db) = migrated_test_db_or_skip("candidate_new_review").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let frozen = beta.freeze().await;
    sqlx::query("INSERT INTO review_decisions(id,task_id,run_id,source,verdict,created_at)
                 SELECT $2,task_id,run_id,'reviewer_agent','approve',created_at + interval '1 minute'
                 FROM review_decisions WHERE task_id=$1 RETURNING id")
        .bind(beta.task).bind(Uuid::now_v7()).fetch_one(&beta.app.pool).await.unwrap();
    assert_eq!(
        beta.submit(beta.request()).await.status,
        StatusCode::CONFLICT
    );
    for direct in [true, false] {
        assert_eq!(
            beta.deploy(beta.environment, &frozen, direct).await.status,
            StatusCode::CONFLICT
        );
    }
    beta.check(1, 1).await;
}

#[tokio::test]
async fn in_progress_review_or_link_edits_prevent_a_dispatch() {
    let Some(db) = migrated_test_db_or_skip("candidate_pending_edits").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let frozen = beta.freeze().await;
    for sql in [
        "SELECT id FROM tasks WHERE id=$1 FOR NO KEY UPDATE",
        "SELECT id FROM runs WHERE task_id=$1 FOR NO KEY UPDATE",
        "SELECT id FROM review_decisions WHERE task_id=$1 FOR NO KEY UPDATE",
        "SELECT candidate_id FROM environment_candidate_tasks WHERE task_id=$1 FOR NO KEY UPDATE",
        "SELECT id FROM environment_candidates WHERE id IN (SELECT candidate_id FROM environment_candidate_tasks WHERE task_id=$1) FOR NO KEY UPDATE",
        "SELECT id FROM environment_secret_bindings WHERE project_id IN (SELECT project_id FROM tasks WHERE id=$1) FOR NO KEY UPDATE",
    ] {
        let mut writer = beta.app.pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(beta.task)
            .fetch_one(writer.as_mut())
            .await
            .unwrap();
        for direct in [true, false] {
            let response = tokio::time::timeout(
                Duration::from_secs(5),
                beta.deploy(beta.environment, &frozen, direct),
            )
            .await
            .expect("deployment must not block while the selection is being changed");
            assert_eq!(
                response.status,
                StatusCode::CONFLICT,
                "{sql}, direct={direct}"
            );
            beta.check(1, 1).await;
        }
        writer.rollback().await.unwrap();
    }
    assert_eq!(
        provider_dispatch_count(&beta.app.pool, &beta.environment.to_string()).await,
        0
    );
    assert_eq!(
        beta.deploy(beta.environment, &frozen, false).await.status,
        StatusCode::OK
    );
    assert_eq!(beta.transport.calls.load(Ordering::SeqCst), 2);
}

async fn replay_corrupt_deployment(direct: bool) {
    let Some(db) = migrated_test_db_or_skip("candidate_replay_deployment").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let frozen = beta.freeze().await;
    let deployed = beta.deploy(beta.environment, &frozen, direct).await;
    assert_eq!(deployed.status, StatusCode::OK);
    let id = Uuid::parse_str(&deployment_id(&deployed)).unwrap();
    let original: Value =
        sqlx::query_scalar("SELECT snapshot FROM environment_deployments WHERE id=$1")
            .bind(id)
            .fetch_one(&beta.app.pool)
            .await
            .unwrap();
    for (path, value) in [
        ("{manifest,test_summary}", json!("Changed")),
        ("{candidate_identity,tree_sha}", json!(MERGE_B)),
        (
            "{manifest,verification,tasks,0,run_id}",
            json!(Uuid::now_v7()),
        ),
        ("{candidate_id}", json!(Uuid::now_v7())),
        ("{environment_id}", json!(Uuid::now_v7())),
        ("{commit_sha}", json!(MERGE_B)),
        ("{rollback_of_deployment_id}", json!(Uuid::now_v7())),
    ] {
        sqlx::query("UPDATE environment_deployments SET snapshot=jsonb_set($2,$3::text::text[],$4) WHERE id=$1")
            .bind(id).bind(&original).bind(path).bind(value).execute(&beta.app.pool).await.unwrap();
        let reply = beta.deploy(beta.environment, &frozen, direct).await;
        assert_eq!(reply.status, StatusCode::CONFLICT, "{path}");
        assert!(reply.header("x-atrium-idempotent-replay").is_none());
        assert_eq!(beta.transport.calls.load(Ordering::SeqCst), 2);
    }
    sqlx::query("UPDATE environment_deployments SET snapshot=$2 WHERE id=$1")
        .bind(id)
        .bind(original)
        .execute(&beta.app.pool)
        .await
        .unwrap();
    let restored = beta.deploy(beta.environment, &frozen, direct).await;
    assert_eq!(restored.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(restored.body["id"], json!(id));
    assert_eq!(beta.transport.calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        deployment_count(&beta.app.pool, &beta.environment.to_string()).await,
        1
    );
}

#[tokio::test]
async fn direct_deployment_replay_checks_the_returned_snapshot() {
    replay_corrupt_deployment(true).await;
}

#[tokio::test]
async fn promotion_replay_checks_the_returned_snapshot() {
    replay_corrupt_deployment(false).await;
}

#[tokio::test]
async fn task_revision_pairs_follow_selection_order_but_compose_in_history_order() {
    let Some(db) = migrated_test_db_or_skip("candidate_order").await else {
        return;
    };
    let beta = Beta::new(&db, false).await;
    let headers = login(&beta.app, "owner@example.test")
        .await
        .mutation_headers();
    let other = create_env(
        &beta.app,
        headers,
        beta.project,
        json!({
            "name":"Composed beta", "slug":"composed", "kind":"beta", "deploy_policy":"manual",
            "provider_config":{"provider":"fake","fake_outcome":"succeed"}
        }),
    )
    .await;
    let second =
        seed_done_task_with_merge(&beta.app.pool, beta.project, "Later", "done", Some(MERGE_B))
            .await;
    sqlx::query("UPDATE tasks SET revision=7 WHERE id=$1")
        .bind(second)
        .execute(&beta.app.pool)
        .await
        .unwrap();
    let mut body = beta.request();
    body["environment_id"] = other.body["id"].clone();
    body["expected_revision"] = other.body["revision"].clone();
    body["task_ids"] = json!([second, beta.task]);
    body["expected_task_revisions"] = json!([1, 7]);
    beta.submit(body.clone())
        .await
        .assert_error(StatusCode::CONFLICT, "revision_conflict");
    beta.check(0, 0).await;
    body["expected_task_revisions"] = json!([7, 1]);
    let result = beta.submit(body.clone()).await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    let manifest: Value =
        sqlx::query_scalar("SELECT manifest FROM environment_candidates WHERE project_id=$1")
            .bind(beta.project)
            .fetch_one(&beta.app.pool)
            .await
            .unwrap();
    let proof = manifest["verification"]["tasks"].as_array().unwrap();
    assert_eq!(proof.len(), 2);
    for (id, revision) in [(beta.task, 1), (second, 7)] {
        let row = proof
            .iter()
            .find(|row| row["task_id"] == json!(id))
            .unwrap();
        assert_eq!(row["task_revision"], revision);
    }
    assert_eq!(
        manifest["verification"]["source_commits"],
        json!([MERGE_A, MERGE_B])
    );
    body["task_ids"] = json!([beta.task, second]);
    body["expected_task_revisions"] = json!([1, 7]);
    let replay = beta.submit(body).await;
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body, result.body);
    beta.check(0, 1).await;
    let promoted = promote_beta_candidate(
        &beta.app,
        beta.headers.clone(),
        beta.project,
        &env_id(&other),
        result.body["id"].as_str().unwrap(),
        json!({"expected_revision":1}),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    assert_eq!(promoted.body["snapshot"]["manifest"], manifest);
}
