//! Exercise human deployment decisions through the router with real locks and
//! the isolated provider. Checks include the autonomous dispatch claim.

use super::*;
use p7_03_support::TestResponse;
use support::db::{TestDatabase, during_write, wait_for_row_waiter};

struct Delivery {
    app: TestApp,
    project: Uuid,
    manager: Uuid,
    owner_headers: HeaderMap,
    headers: HeaderMap,
    task: Uuid,
    candidate: String,
    beta: String,
    production: String,
}

impl Delivery {
    async fn new(db: &TestDatabase, required: i32) -> Self {
        let app = TestApp::new_with_providers(db, now(), EnvironmentProviderRegistry::with_fake());
        let pool = &app.pool;
        let owner = seed_account(pool, "owner@example.test", "owner").await;
        let manager = seed_account(pool, "manager@example.test", "member").await;
        let project = seed_project(pool, "delivery", "Delivery", owner).await;
        add_membership(pool, project, manager, "manager", owner).await;
        let owner_headers = login(&app, "owner@example.test").await.mutation_headers();
        let headers = login(&app, "manager@example.test").await.mutation_headers();
        let beta = env_id(
            &create_env(
                &app,
                owner_headers.clone(),
                project,
                json!({
                    "name":"Beta","slug":"beta","kind":"beta","deploy_policy":"manual",
                    "provider_config":{"provider":"fake","fake_outcome":"succeed"}
                }),
            )
            .await,
        );
        let production = env_id(&create_env(&app,owner_headers.clone(),project,json!({
            "name":"Production","slug":"production","kind":"production","deploy_policy":"approval",
            "required_approvals":required,"protected":true,
            "provider_config":{"provider":"fake","fake_outcome":"succeed"}
        })).await);
        let task = seed_done_task_with_merge(pool, project, "A", "done", Some(MERGE_A)).await;
        let frozen = send_json(&app,Method::POST,&format!("/api/v1/projects/{project}/environment-candidates"),
            headers.clone(),Some(&json!({"environment_id":beta,"name":"Build A","task_ids":[task],
                "tests_passed":true,"test_summary":"Verified A","expected_task_revisions":[1],"expected_revision":1}))).await;
        assert_eq!(frozen.status, StatusCode::OK, "{}", frozen.text);
        let candidate = frozen.body["id"].as_str().unwrap().to_owned();
        Self {
            app,
            project,
            manager,
            owner_headers,
            headers,
            task,
            candidate,
            beta,
            production,
        }
    }

    async fn custom(&self) -> (String, String) {
        let env = create_env(
            &self.app,
            self.headers.clone(),
            self.project,
            json!({"name":"Preview","slug":"preview","kind":"custom","deploy_policy":"manual",
                "provider_config":{"provider":"fake","fake_outcome":"succeed"}}),
        )
        .await;
        assert_eq!(env.status, StatusCode::OK, "{}", env.text);
        let lane = env_id(&env);
        let response = trigger(
            &self.app,
            self.headers.clone(),
            self.project,
            &lane,
            json!({"source_type":"commit","commit_sha":MERGE_A,"expected_revision":1}),
        )
        .await;
        assert_eq!(response.body["status"], "building", "{}", response.text);
        (lane, deployment_id(&response))
    }

    async fn beta(&self, tag: &str, confirm: bool) -> String {
        let response = promote_beta_candidate(
            &self.app,
            self.headers.clone(),
            self.project,
            &self.beta,
            &self.candidate,
            json!({"version_tag":tag}),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["status"], "building");
        let id = deployment_id(&response);
        if confirm {
            let reply = refresh(
                &self.app,
                self.headers.clone(),
                self.project,
                &self.beta,
                &id,
            )
            .await;
            assert_eq!(reply.body["status"], "succeeded", "{}", reply.text);
        }
        id
    }

    async fn approve(&self, id: &str, headers: HeaderMap) -> TestResponse {
        send_json(&self.app,Method::POST,&format!("/api/v1/projects/{}/environments/{}/production-deployments",
            self.project,self.production),headers,Some(&json!({
                "beta_deployment_id":id,"reason":"Release the confirmed beta","confirmed":true,"expected_revision":1
            }))).await
    }

    async fn target(&self) -> TestResponse {
        let response = send(
            &self.app,
            Method::GET,
            &format!(
                "/api/v1/projects/{}/environments/{}/production-target",
                self.project, self.production
            ),
            self.headers.clone(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response
    }

    async fn get(&self, path: &str) -> Value {
        let response = send(&self.app, Method::GET, path, self.headers.clone(), None).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    }

    async fn summary(&self) -> Value {
        self.get(&format!("/api/v1/tasks/{}/deployments", self.task))
            .await
    }

    async fn confirmed_production(&self, beta: &str) -> String {
        let approved = self.approve(beta, self.headers.clone()).await;
        assert_eq!(approved.body["status"], "building", "{}", approved.text);
        let id = deployment_id(&approved);
        let response = refresh(
            &self.app,
            self.headers.clone(),
            self.project,
            &self.production,
            &id,
        )
        .await;
        assert_eq!(response.body["status"], "succeeded", "{}", response.text);
        id
    }

    async fn revoke(&self) {
        sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
            .bind(self.manager)
            .fetch_one(&self.app.pool)
            .await
            .unwrap();
    }

    async fn check_production(&self, approvals: i64, dispatched: i64) {
        let writes:(i64,i64,i64,i64,i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM environment_production_approvals WHERE environment_id=$1),
                    (SELECT count(*) FROM environment_dispatch_claims WHERE environment_id=$1),
                    (SELECT count(*) FROM environment_deployments WHERE environment_id=$1),
                    (SELECT count(*) FROM environment_deployment_events WHERE environment_id=$1 AND event_type='approval_recorded'),
                    (SELECT count(*) FROM audit_events WHERE action='environment.production_approval_recorded' AND metadata->>'environment_id'=$1::uuid::text)"
        ).bind(Uuid::parse_str(&self.production).unwrap()).fetch_one(&self.app.pool).await.unwrap();
        assert_eq!(
            writes,
            (
                approvals,
                dispatched,
                i64::from(approvals > 0),
                approvals,
                approvals
            )
        );
        assert_eq!(
            provider_dispatch_count(&self.app.pool, &self.production).await,
            dispatched
        );
    }
}

async fn conflicting_revision(method: Method) {
    let Some(db) = migrated_test_db_or_skip("env_both_revisions").await else {
        return;
    };
    let test = Delivery::new(&db, 2).await;
    let path = format!(
        "/api/v1/projects/{}/environments/{}",
        test.project, test.production
    );
    let mut headers = test.headers.clone();
    headers.insert("if-match", HeaderValue::from_static("W/\"2\""));
    let response = if method == Method::PATCH {
        send_json(
            &test.app,
            method,
            &path,
            headers,
            Some(&json!({"required_approvals":1,"expected_revision":1})),
        )
        .await
    } else {
        send(
            &test.app,
            method,
            &format!("{path}?expected_revision=1"),
            headers,
            None,
        )
        .await
    };
    response.assert_error(StatusCode::CONFLICT, "revision_conflict");
    let current = test.get(&path).await;
    assert_eq!(current["revision"], 1);
    assert_eq!(current["required_approvals"], 2);
    let changes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id=$1
           AND action IN ('environment.updated','environment.deleted')",
    )
    .bind(test.project)
    .fetch_one(&test.app.pool)
    .await
    .unwrap();
    assert_eq!(changes, 0);
}

#[tokio::test]
async fn environment_revision_body_cannot_override_a_stale_patch_header() {
    conflicting_revision(Method::PATCH).await;
}

#[tokio::test]
async fn environment_revision_patch_returns_its_own_write_before_the_next_editor() {
    let Some(db) = migrated_test_db_or_skip("env_patch_receipt").await else {
        return;
    };
    let test = Delivery::new(&db, 2).await;
    let pool = &test.app.pool;
    let beta = test.beta("beta-1", true).await;
    let path = format!(
        "/api/v1/projects/{}/environments/{}",
        test.project, test.beta
    );
    let body = json!({"expected_revision":2,"name":"First edit"});
    let request = send_json(
        &test.app,
        Method::PATCH,
        &path,
        test.headers.clone(),
        Some(&body),
    );
    tokio::pin!(request);

    // Pause the PATCH on its audit INSERT. Keep the gate connection checked
    // out after COMMIT so the next editor gets the writer's connection first.
    let mut gate = pool.acquire().await.unwrap();
    let mut lock = sqlx::Connection::begin(&mut *gate).await.unwrap();
    sqlx::query("LOCK TABLE audit_events IN SHARE MODE")
        .execute(lock.as_mut())
        .await
        .unwrap();
    tokio::select! {
        response = &mut request => panic!("PATCH completed before audit: {}", response.text),
        () = support::db::wait_for_lock_wait(pool,"audit_events",Some(false),"first editor") => {}
    }
    let mut held = Vec::new();
    for _ in 2..pool.options().get_max_connections() {
        held.push(pool.acquire().await.unwrap());
    }
    // SQLx grants connections in FIFO order. Queue this independent edit
    // before unblocking the first, ahead of any post-commit response read.
    let (second, response) = tokio::join!(biased;
        sqlx::query_scalar::<_,i64>(
            "UPDATE environments SET name='Second edit',revision=revision+1
             WHERE id=$1 AND revision=3 RETURNING revision"
        ).bind(Uuid::parse_str(&test.beta).unwrap()).fetch_one(pool),
        async {
            lock.commit().await.unwrap();
            request.await
        },
    );
    drop(held);
    drop(gate);
    assert_eq!(second.unwrap(), 4);
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["revision"], 3);
    assert_eq!(response.body["name"], "First edit");
    assert_eq!(response.body["current_deployment_id"], beta);
    assert_eq!(response.body["current_deployment"]["id"], beta);
    assert_eq!(response.body["last_deployment"]["id"], beta);
    let after = test.get(&path).await;
    assert_eq!(after["name"], "Second edit");
    assert_eq!(after["revision"], 4);
    assert_eq!(after["current_deployment_id"], beta);
}

#[tokio::test]
async fn environment_revision_query_cannot_override_a_stale_delete_header() {
    conflicting_revision(Method::DELETE).await;
}

#[tokio::test]
async fn environment_revision_delete_accepts_the_displayed_bigint_and_checks_header_only() {
    let Some(db) = migrated_test_db_or_skip("env_wide_revision").await else {
        return;
    };
    let test = Delivery::new(&db, 2).await;
    let path = format!(
        "/api/v1/projects/{}/environments/{}",
        test.project, test.production
    );
    let id = Uuid::parse_str(&test.production).unwrap();
    let revision = i64::from(u32::MAX) + 1;
    sqlx::query("UPDATE environments SET revision=$1 WHERE id=$2")
        .bind(revision)
        .bind(id)
        .execute(&test.app.pool)
        .await
        .unwrap();
    assert_eq!(test.get(&path).await["revision"], revision);
    let stale = send(
        &test.app,
        Method::DELETE,
        &format!("{path}?expected_revision={}", revision + 1),
        test.headers.clone(),
        None,
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    let mut headers = test.headers.clone();
    headers.insert("if-match", HeaderValue::from_static("W/\"1\""));
    send(&test.app, Method::DELETE, &path, headers, None)
        .await
        .assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(test.get(&path).await["revision"], revision);
    let deleted = send(
        &test.app,
        Method::DELETE,
        &format!("{path}?expected_revision={revision}"),
        test.headers.clone(),
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.text);
    send(&test.app, Method::GET, &path, test.headers.clone(), None)
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
}

#[tokio::test]
async fn environment_revision_delete_rejects_zero_and_malformed_conditions() {
    let Some(db) = migrated_test_db_or_skip("env_invalid_revision").await else {
        return;
    };
    let test = Delivery::new(&db, 2).await;
    let path = format!(
        "/api/v1/projects/{}/environments/{}",
        test.project, test.production
    );
    for value in ["0", "-1", "9223372036854775808", "1&expected_revision=1"] {
        send(
            &test.app,
            Method::DELETE,
            &format!("{path}?expected_revision={value}"),
            test.headers.clone(),
            None,
        )
        .await
        .assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    }
    let mut headers = test.headers.clone();
    headers.insert("if-match", HeaderValue::from_static("invalid"));
    send(&test.app, Method::DELETE, &path, headers, None)
        .await
        .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(test.get(&path).await["revision"], 1);
}

#[tokio::test]
async fn environment_revision_rejects_repeated_headers_like_a_list_of_etags() {
    let Some(db) = migrated_test_db_or_skip("env_duplicate_revision").await else {
        return;
    };
    let test = Delivery::new(&db, 2).await;
    let path = format!(
        "/api/v1/projects/{}/environments/{}",
        test.project, test.production
    );
    for repeated in [false, true] {
        let mut headers = test.headers.clone();
        if repeated {
            headers.append("if-match", HeaderValue::from_static("W/\"1\""));
            headers.append("if-match", HeaderValue::from_static("W/\"2\""));
        } else {
            headers.insert("if-match", HeaderValue::from_static("W/\"1\", W/\"2\""));
        }
        send_json(
            &test.app,
            Method::PATCH,
            &path,
            headers,
            Some(&json!({"required_approvals":1})),
        )
        .await
        .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    let current = test.get(&path).await;
    assert_eq!(current["revision"], 1);
    assert_eq!(current["required_approvals"], 2);
}

#[tokio::test]
async fn environment_revision_delete_can_record_a_tombstone_at_the_bigint_limit() {
    let Some(db) = migrated_test_db_or_skip("env_last_revision").await else {
        return;
    };
    let test = Delivery::new(&db, 2).await;
    let path = format!(
        "/api/v1/projects/{}/environments/{}",
        test.project, test.production
    );
    let id = Uuid::parse_str(&test.production).unwrap();
    sqlx::query("UPDATE environments SET revision=$1 WHERE id=$2")
        .bind(i64::MAX)
        .bind(id)
        .execute(&test.app.pool)
        .await
        .unwrap();
    let mut headers = test.headers.clone();
    headers.insert(
        "if-match",
        HeaderValue::from_static("W/\"9223372036854775807\""),
    );
    let deleted = send(
        &test.app,
        Method::DELETE,
        &format!("{path}?expected_revision={}", i64::MAX),
        headers,
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.text);
    send(&test.app, Method::GET, &path, test.headers.clone(), None)
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    let tombstone: i64 = sqlx::query_scalar(
        "SELECT resource_revision FROM events WHERE project_id=$1 AND resource_id=$2 AND type='environment.deleted'"
    ).bind(test.project).bind(&test.production).fetch_one(&test.app.pool).await.unwrap();
    assert_eq!(tombstone, i64::MAX);
}

#[tokio::test]
async fn direct_confirmation_requires_the_original_request_even_without_a_candidate() {
    let Some(db) = migrated_test_db_or_skip("env_direct_confirmation").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let (lane, id) = test.custom().await;
    sqlx::query("UPDATE environment_deployments SET snapshot=snapshot || '{\"environment_revision\":99}' WHERE id=$1 RETURNING id")
        .bind(Uuid::parse_str(&id).unwrap()).fetch_one(&test.app.pool).await.unwrap();
    let reply = refresh(&test.app, test.headers.clone(), test.project, &lane, &id).await;
    assert_eq!(reply.body["status"], "failed", "{}", reply.text);
    assert_eq!(reply.body["error"], "deployment_evidence_mismatch");
    assert_eq!(
        current_deployment_pointer(&test.app.pool, &lane).await,
        None
    );
    assert_eq!(provider_dispatch_count(&test.app.pool, &lane).await, 1);
    assert_eq!(test.summary().await["deployed"], false);
}

#[tokio::test]
async fn terminal_refresh_does_not_attest_a_changed_request_or_confirmation() {
    let Some(db) = migrated_test_db_or_skip("env_terminal_refresh").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let (lane, id) = test.custom().await;
    let refresh_direct = || refresh(&test.app, test.headers.clone(), test.project, &lane, &id);
    assert_eq!(refresh_direct().await.body["status"], "succeeded");
    assert_eq!(refresh_direct().await.body["status"], "succeeded");
    let key = Uuid::parse_str(&id).unwrap();
    for sql in [
        "UPDATE environment_deployments SET confirmed_commit_sha=NULL WHERE id=$1",
        "UPDATE environment_deployments SET confirmed_commit_sha=commit_sha, snapshot=snapshot || '{\"environment_revision\":99}' WHERE id=$1",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(key)
            .execute(&test.app.pool)
            .await
            .unwrap();
        refresh_direct()
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
        assert_eq!(test.summary().await["deployed"], false);
    }
    assert_eq!(provider_dispatch_count(&test.app.pool, &lane).await, 1);
    assert_eq!(
        current_deployment_pointer(&test.app.pool, &lane).await,
        Some(key)
    );
}

#[tokio::test]
async fn terminal_refresh_cannot_attest_an_unlinked_production_build() {
    let Some(db) = migrated_test_db_or_skip("env_terminal_build").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("build", true).await;
    let production = test.confirmed_production(&beta).await;
    sqlx::query("DELETE FROM environment_candidate_tasks WHERE task_id=$1 RETURNING candidate_id")
        .bind(test.task)
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
    for (lane, id) in [(&test.beta, &beta), (&test.production, &production)] {
        refresh(&test.app, test.headers.clone(), test.project, lane, id)
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
        assert_eq!(provider_dispatch_count(&test.app.pool, lane).await, 1);
    }
}

async fn revoked_approval(required: i32, prior: bool) {
    let Some(db) = migrated_test_db_or_skip("env_revoked_approval").await else {
        return;
    };
    let test = Delivery::new(&db, required).await;
    let beta = test.beta("beta-1", true).await;
    if prior {
        let first = test.approve(&beta, test.owner_headers.clone()).await;
        assert_eq!(first.body["status"], "queued");
    }
    let response = during_write(
        &test.app.pool,
        "audit_events",
        test.approve(&beta, test.headers.clone()),
        test.revoke(),
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    test.check_production(i64::from(prior), 0).await;
}

#[tokio::test]
async fn a_revoked_session_cannot_approve_an_immediate_release() {
    revoked_approval(1, false).await;
}

#[tokio::test]
async fn a_revoked_session_cannot_leave_a_pending_approval() {
    revoked_approval(2, false).await;
}

#[tokio::test]
async fn a_revoked_session_cannot_complete_an_approval_threshold() {
    revoked_approval(2, true).await;
}

#[tokio::test]
async fn a_pending_approval_cannot_count_a_manager_who_lost_access() {
    let Some(db) = migrated_test_db_or_skip("env_revoked_manager").await else {
        return;
    };
    let test = Delivery::new(&db, 2).await;
    let beta = test.beta("beta-1", true).await;
    let first = test.approve(&beta, test.headers.clone()).await;
    assert_eq!(first.body["status"], "queued");
    sqlx::query("DELETE FROM project_memberships WHERE project_id=$1 AND account_id=$2 RETURNING project_id")
        .bind(test.project).bind(test.manager).fetch_one(&test.app.pool).await.unwrap();
    let denied = test.approve(&beta, test.owner_headers.clone()).await;
    assert_eq!(denied.status, StatusCode::CONFLICT);
    test.check_production(1, 0).await;
    let cancel = cancel_deployment(
        &test.app,
        test.owner_headers.clone(),
        test.project,
        &test.production,
        &deployment_id(&first),
        "Restart with two current approvers",
    )
    .await;
    assert_eq!(cancel.body["status"], "cancelled");
}

#[tokio::test]
async fn production_cannot_use_an_altered_beta_manifest() {
    let Some(db) = migrated_test_db_or_skip("env_changed_beta").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", true).await;
    sqlx::query("UPDATE environment_deployments SET snapshot=jsonb_set(snapshot,'{manifest,test_summary}',to_jsonb('Changed'::text)) WHERE id=$1")
        .bind(Uuid::parse_str(&beta).unwrap()).execute(&test.app.pool).await.unwrap();
    let response = test.approve(&beta, test.headers.clone()).await;
    assert_eq!(response.status, StatusCode::CONFLICT);
    test.check_production(0, 0).await;
    let get = send(
        &test.app,
        Method::GET,
        &format!(
            "/api/v1/projects/{}/environments/{}/production-target",
            test.project, test.production
        ),
        test.headers.clone(),
        None,
    )
    .await;
    assert_eq!(get.status, StatusCode::OK);
    assert!(get.body["latest_stable_beta"].is_null());
    assert!(!get.text.contains("Changed"));
}

#[tokio::test]
async fn production_requires_the_original_task_evidence_after_beta_success() {
    let Some(db) = migrated_test_db_or_skip("env_changed_review").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", true).await;
    sqlx::query(
        "INSERT INTO review_decisions(id,task_id,run_id,source,verdict,created_at)
                 SELECT $2,task_id,run_id,'reviewer_agent','reject',created_at + interval '1 minute'
                 FROM review_decisions WHERE task_id=$1 RETURNING id",
    )
    .bind(test.task)
    .bind(Uuid::now_v7())
    .fetch_one(&test.app.pool)
    .await
    .unwrap();
    let response = test.approve(&beta, test.headers.clone()).await;
    assert_eq!(response.status, StatusCode::CONFLICT);
    test.check_production(0, 0).await;
}

#[tokio::test]
async fn production_requires_the_recorded_beta_confirmation_and_an_active_source() {
    let Some(db) = migrated_test_db_or_skip("env_beta_confirmation").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", true).await;
    let id = Uuid::parse_str(&beta).unwrap();
    let pool = &test.app.pool;
    for (column, restore) in [
        ("confirmed_commit_sha", "commit_sha"),
        ("confirmed_version_tag", "version_tag"),
        ("finished_at", "updated_at"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE environment_deployments SET {column}=NULL WHERE id=$1"
        )))
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
        assert!(
            test.target().await.body["latest_stable_beta"].is_null(),
            "{column}"
        );
        assert_eq!(
            test.approve(&beta, test.headers.clone()).await.status,
            StatusCode::CONFLICT,
            "{column}"
        );
        test.check_production(0, 0).await;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE environment_deployments SET {column}={restore} WHERE id=$1"
        )))
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
        assert_eq!(test.target().await.body["latest_stable_beta"]["id"], beta);
    }
    let patch = send_json(
        &test.app,
        Method::PATCH,
        &format!(
            "/api/v1/projects/{}/environments/{}",
            test.project, test.beta
        ),
        test.owner_headers.clone(),
        Some(&json!({"expected_revision":2,"status":"disabled"})),
    )
    .await;
    assert_eq!(patch.status, StatusCode::OK, "{}", patch.text);
    assert!(test.target().await.body["latest_stable_beta"].is_null());
    assert_eq!(
        test.approve(&beta, test.headers.clone()).await.status,
        StatusCode::CONFLICT
    );
    test.check_production(0, 0).await;
}

#[tokio::test]
async fn changing_the_newest_snapshot_cannot_fall_back_to_an_older_beta() {
    let Some(db) = migrated_test_db_or_skip("env_beta_fallback").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let first = test.beta("older", true).await;
    let second_env=env_id(&create_env(&test.app,test.owner_headers.clone(),test.project,json!({
        "name":"Newer", "slug":"newer","kind":"beta","deploy_policy":"manual","provider_config":{"provider":"fake"}
    })).await);
    let frozen = send_json(
        &test.app,
        Method::POST,
        &format!("/api/v1/projects/{}/environment-candidates", test.project),
        test.headers.clone(),
        Some(
            &json!({"name":"New beta","task_ids":[test.task],"environment_id":second_env,
            "tests_passed":true,"test_summary":"Ready for a build"}),
        ),
    )
    .await;
    let dep = promote_beta_candidate(
        &test.app,
        test.headers.clone(),
        test.project,
        &second_env,
        frozen.body["id"].as_str().unwrap(),
        json!({"version_tag":"newer"}),
    )
    .await;
    let latest = deployment_id(&dep);
    let ok = refresh(
        &test.app,
        test.headers.clone(),
        test.project,
        &second_env,
        &latest,
    )
    .await;
    assert_eq!(ok.body["status"], "succeeded", "{}", ok.text);
    assert_eq!(test.target().await.body["latest_stable_beta"]["id"], latest);
    sqlx::query("UPDATE environments SET current_deployment_id=NULL WHERE id=$1")
        .bind(Uuid::parse_str(&second_env).unwrap())
        .execute(&test.app.pool)
        .await
        .unwrap();
    assert!(test.target().await.body["latest_stable_beta"].is_null());
    assert_eq!(
        test.approve(&first, test.headers.clone()).await.status,
        StatusCode::CONFLICT
    );
    test.check_production(0, 0).await;
    sqlx::query("UPDATE environments SET current_deployment_id=$2 WHERE id=$1")
        .bind(Uuid::parse_str(&second_env).unwrap())
        .bind(Uuid::parse_str(&latest).unwrap())
        .execute(&test.app.pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE environment_deployments SET snapshot=snapshot-'environment_kind' WHERE id=$1",
    )
    .bind(Uuid::parse_str(&latest).unwrap())
    .execute(&test.app.pool)
    .await
    .unwrap();
    assert!(test.target().await.body["latest_stable_beta"].is_null());
    for deployment in [first, latest] {
        assert_eq!(
            test.approve(&deployment, test.headers.clone()).await.status,
            StatusCode::CONFLICT
        );
        test.check_production(0, 0).await;
    }
}

#[tokio::test]
async fn production_cannot_snapshot_a_beta_being_edited_or_replaced() {
    let Some(db) = migrated_test_db_or_skip("env_busy_beta").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", true).await;
    for (table, id) in [
        ("environment_deployments", Uuid::parse_str(&beta).unwrap()),
        ("environments", Uuid::parse_str(&test.beta).unwrap()),
        (
            "environment_candidates",
            Uuid::parse_str(&test.candidate).unwrap(),
        ),
        ("tasks", test.task),
    ] {
        let mut gate = test.app.pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT id FROM {table} WHERE id=$1 FOR NO KEY UPDATE"
        )))
        .bind(id)
        .fetch_one(gate.as_mut())
        .await
        .unwrap();
        let response = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            test.approve(&beta, test.headers.clone()),
        )
        .await
        .expect("A busy snapshot must return a conflict without waiting");
        gate.rollback().await.unwrap();
        assert_eq!(response.status, StatusCode::CONFLICT, "{table}");
        test.check_production(0, 0).await;
    }
    assert_eq!(
        test.approve(&beta, test.headers.clone()).await.body["status"],
        "building"
    );
    test.check_production(1, 1).await;
}

#[tokio::test]
async fn a_row_without_a_human_approval_event_must_not_complete_the_threshold() {
    let Some(db) = migrated_test_db_or_skip("env_missing_human").await else {
        return;
    };
    let test = Delivery::new(&db, 3).await;
    let beta = test.beta("beta-1", true).await;
    let first = test.approve(&beta, test.headers.clone()).await;
    let id = Uuid::parse_str(&deployment_id(&first)).unwrap();
    let pool = &test.app.pool;
    let other = seed_account(pool, "other@example.test", "admin").await;
    sqlx::query("INSERT INTO environment_production_approvals
        (id,project_id,environment_id,deployment_id,approver_id,reason,created_at)
        SELECT $2,project_id,environment_id,id,$3,'Unconfirmed',now() FROM environment_deployments WHERE id=$1")
        .bind(id).bind(Uuid::now_v7()).bind(other).execute(pool).await.unwrap();
    sqlx::query("UPDATE environment_deployments SET approved_by=$2,snapshot=jsonb_set(snapshot,'{approval_count}','2'::jsonb) WHERE id=$1")
        .bind(id).bind(other).execute(pool).await.unwrap();
    let reply = test.approve(&beta, test.owner_headers.clone()).await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    let state: (String, i64, i64) = sqlx::query_as(
        "SELECT status,
        (SELECT count(*) FROM environment_production_approvals WHERE deployment_id=$1),
        (SELECT count(*) FROM environment_dispatch_claims WHERE deployment_id=$1)
        FROM environment_deployments WHERE id=$1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(state, ("queued".into(), 2, 0));
    assert_eq!(provider_dispatch_count(pool, &test.production).await, 0);
}

#[tokio::test]
async fn an_approval_with_the_wrong_environment_must_not_count_towards_dispatch() {
    let Some(db) = migrated_test_db_or_skip("env_wrong_lane_vote").await else {
        return;
    };
    let test = Delivery::new(&db, 3).await;
    let beta = test.beta("beta-1", true).await;
    let first = test.approve(&beta, test.headers.clone()).await;
    assert_eq!(first.body["status"], "queued");
    let id = Uuid::parse_str(&deployment_id(&first)).unwrap();
    let pool = &test.app.pool;
    let other = seed_account(pool, "other@example.test", "admin").await;
    // Independent foreign keys can each be valid while the vote does not
    // belong to the production environment of the referenced deployment.
    sqlx::query(
        "INSERT INTO environment_production_approvals
        (id,project_id,environment_id,deployment_id,approver_id,reason,created_at)
        VALUES ($1,$2,$3,$4,$5,'Wrong lane',now())",
    )
    .bind(Uuid::now_v7())
    .bind(test.project)
    .bind(Uuid::parse_str(&test.beta).unwrap())
    .bind(id)
    .bind(other)
    .execute(pool)
    .await
    .unwrap();
    let result = test.approve(&beta, test.owner_headers.clone()).await;
    assert_eq!(result.status, StatusCode::CONFLICT);
    test.check_production(1, 0).await;
}

#[tokio::test]
async fn a_stale_current_pointer_cannot_restore_an_older_success_as_latest() {
    let Some(db) = migrated_test_db_or_skip("env_stale_current_pointer").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let first = test.beta("older", true).await;
    let latest = test.beta("newer", true).await;
    assert_eq!(test.target().await.body["latest_stable_beta"]["id"], latest);
    sqlx::query("UPDATE environments SET current_deployment_id=$2 WHERE id=$1")
        .bind(Uuid::parse_str(&test.beta).unwrap())
        .bind(Uuid::parse_str(&first).unwrap())
        .execute(&test.app.pool)
        .await
        .unwrap();
    assert!(test.target().await.body["latest_stable_beta"].is_null());
    for id in [first, latest] {
        assert_eq!(
            test.approve(&id, test.headers.clone()).await.status,
            StatusCode::CONFLICT
        );
    }
    test.check_production(0, 0).await;
    assert_eq!(test.summary().await["deployed"], false);
}

#[tokio::test]
async fn a_dispatched_release_cannot_be_cancelled_as_an_unsubmitted_vote() {
    let Some(db) = migrated_test_db_or_skip("env_dispatched_cancel").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", true).await;
    let request = test.approve(&beta, test.headers.clone()).await;
    assert_eq!(request.body["status"], "building");
    let id = deployment_id(&request);
    for status in ["building", "queued"] {
        sqlx::query(
            "UPDATE environment_deployments SET status=$2,
            snapshot=jsonb_set(snapshot,'{approval_pending}','true') WHERE id=$1",
        )
        .bind(Uuid::parse_str(&id).unwrap())
        .bind(status)
        .execute(&test.app.pool)
        .await
        .unwrap();
        let response = cancel_deployment(
            &test.app,
            test.headers.clone(),
            test.project,
            &test.production,
            &id,
            "Cancel",
        )
        .await;
        assert_eq!(response.status, StatusCode::CONFLICT, "{}", response.text);
        let cancelled: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT FROM environment_deployment_events
            WHERE deployment_id=$1 AND to_status='cancelled')",
        )
        .bind(Uuid::parse_str(&id).unwrap())
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
        assert!(!cancelled);
        test.check_production(1, 1).await;
    }
}

#[tokio::test]
async fn a_failed_status_without_a_terminal_event_cannot_dispatch_a_retry() {
    let Some(db) = migrated_test_db_or_skip("env_invented_terminal").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", false).await;
    sqlx::query(
        "UPDATE environment_deployments SET status='failed',finished_at=updated_at,
        provider_status='failed',error='failure' WHERE id=$1",
    )
    .bind(Uuid::parse_str(&beta).unwrap())
    .execute(&test.app.pool)
    .await
    .unwrap();
    let response = promote_beta_candidate(
        &test.app,
        test.headers.clone(),
        test.project,
        &test.beta,
        &test.candidate,
        json!({"version_tag":"beta-1"}),
    )
    .await;
    assert_eq!(response.status, StatusCode::CONFLICT);
    assert_eq!(provider_dispatch_count(&test.app.pool, &test.beta).await, 1);
    assert_eq!(deployment_count(&test.app.pool, &test.beta).await, 1);
}

#[tokio::test]
async fn a_lost_commit_of_a_fresh_retry_cannot_generate_another_dispatch_key() {
    let Some(db) = migrated_test_db_or_skip("env_retry_commit").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let first = test.beta("beta-1", false).await;
    let cancelled = cancel_deployment(
        &test.app,
        test.headers.clone(),
        test.project,
        &test.beta,
        &first,
        "New attempt",
    )
    .await;
    assert_eq!(cancelled.body["status"], "cancelled", "{}", cancelled.text);
    let retry = || {
        promote_beta_candidate(
            &test.app,
            test.headers.clone(),
            test.project,
            &test.beta,
            &test.candidate,
            json!({"version_tag":"beta-1"}),
        )
    };
    let pool = &test.app.pool;
    sqlx::raw_sql(
        "CREATE FUNCTION fail_after_retry() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN RAISE EXCEPTION 'Lost commit after invoking provider'; END $$;
        CREATE CONSTRAINT TRIGGER fail_after_retry AFTER UPDATE ON environment_deployments
        DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.status='building')
        EXECUTE FUNCTION fail_after_retry();",
    )
    .execute(pool)
    .await
    .unwrap();
    let lost = retry().await;
    assert_eq!(
        lost.status,
        StatusCode::INTERNAL_SERVER_ERROR,
        "{}",
        lost.text
    );
    sqlx::query("DROP TRIGGER fail_after_retry ON environment_deployments")
        .execute(pool)
        .await
        .unwrap();
    for attempt in 1..=2 {
        let reply = retry().await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
        assert_eq!(
            reply.body["error"], "provider_dispatch_outcome_unknown",
            "retry {attempt}"
        );
        assert_eq!(reply.body["status"], "failed");
        let claims: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_dispatch_claims WHERE environment_id=$1",
        )
        .bind(Uuid::parse_str(&test.beta).unwrap())
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(claims, 2);
        assert_eq!(provider_dispatch_count(pool, &test.beta).await, 1);
        assert_eq!(deployment_count(pool, &test.beta).await, 2);
    }
}

#[tokio::test]
async fn a_rollback_cannot_confirm_after_losing_the_original_dispatch() {
    let Some(db) = migrated_test_db_or_skip("env_rollback_dispatch").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let original = test.beta("beta-1", true).await;
    let current = test.beta("beta-2", true).await;
    let request = rollback(
        &test.app,
        test.headers.clone(),
        test.project,
        &test.beta,
        json!({"target_deployment_id":original,"reason":"Restore beta"}),
    )
    .await;
    assert_eq!(request.body["status"], "building", "{}", request.text);
    sqlx::query("UPDATE environment_deployments SET provider_handle='{}' WHERE id=$1")
        .bind(Uuid::parse_str(&original).unwrap())
        .execute(&test.app.pool)
        .await
        .unwrap();
    let response = refresh(
        &test.app,
        test.headers.clone(),
        test.project,
        &test.beta,
        &deployment_id(&request),
    )
    .await;
    assert_eq!(
        response.body["error"], "deployment_evidence_mismatch",
        "{}",
        response.text
    );
    assert_eq!(response.body["status"], "failed");
    assert_eq!(
        current_deployment_pointer(&test.app.pool, &test.beta).await,
        Some(Uuid::parse_str(&current).unwrap())
    );
    assert_eq!(provider_dispatch_count(&test.app.pool, &test.beta).await, 3);
}

#[tokio::test]
async fn a_later_beta_does_not_replace_the_source_of_an_approved_production_release() {
    let Some(db) = migrated_test_db_or_skip("env_old_source").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let source = test.beta("beta-1", true).await;
    let request = test.approve(&source, test.headers.clone()).await;
    assert_eq!(request.body["status"], "building");
    let latest = test.beta("beta-2", true).await;
    let id = deployment_id(&request);
    let result = refresh(
        &test.app,
        test.headers.clone(),
        test.project,
        &test.production,
        &id,
    )
    .await;
    assert_eq!(result.body["status"], "succeeded", "{}", result.text);
    let target = test.target().await.body;
    assert_eq!(target["latest_stable_beta"]["id"], latest);
    assert_eq!(target["current_deployment"]["id"], id);
    assert_eq!(
        target["current_deployment"]["snapshot"]["beta_deployment_id"],
        source
    );
    sqlx::query("UPDATE environment_deployments SET provider_handle='{}' WHERE id=$1")
        .bind(Uuid::parse_str(&source).unwrap())
        .execute(&test.app.pool)
        .await
        .unwrap();
    let target = test.target().await.body;
    assert_eq!(target["latest_stable_beta"]["id"], latest);
    assert!(target["current_deployment"].is_null());
    test.check_production(1, 1).await;
}

#[tokio::test]
async fn a_changed_beta_dispatch_cannot_confirm_production() {
    let Some(db) = migrated_test_db_or_skip("env_broken_source_handle").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", true).await;
    let first = test.approve(&beta, test.headers.clone()).await;
    assert_eq!(first.body["status"], "building");
    sqlx::query("UPDATE environment_deployments SET provider_handle='{}' WHERE id=$1")
        .bind(Uuid::parse_str(&beta).unwrap())
        .execute(&test.app.pool)
        .await
        .unwrap();
    let response = refresh(
        &test.app,
        test.headers.clone(),
        test.project,
        &test.production,
        &deployment_id(&first),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["error"], "deployment_evidence_mismatch");
    assert_eq!(response.body["status"], "failed");
    assert_eq!(
        current_deployment_pointer(&test.app.pool, &test.production).await,
        None
    );
    test.check_production(1, 1).await;
}

#[tokio::test]
async fn live_task_badges_require_the_same_evidence_as_production() {
    let Some(db) = migrated_test_db_or_skip("env_live_task_badges").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", true).await;
    let production = test.confirmed_production(&beta).await;
    let summary = test.summary().await;
    assert_eq!(summary["deployed"], true);
    let rows = summary["deployments"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|d| d["deployed"] == true && d["is_current"] == true)
    );
    sqlx::query("DELETE FROM environment_candidate_tasks WHERE task_id=$1 RETURNING candidate_id")
        .bind(test.task)
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
    let summary = test.summary().await;
    assert_eq!(summary["deployed"], false);
    assert_eq!(summary["deployments"], json!([]));
    for (environment, id) in [(&test.beta, beta), (&test.production, production)] {
        assert_eq!(
            current_deployment_pointer(&test.app.pool, environment).await,
            Some(Uuid::parse_str(&id).unwrap())
        );
        assert_eq!(
            provider_dispatch_count(&test.app.pool, environment).await,
            1
        );
    }
}

#[tokio::test]
async fn live_environment_views_omit_damaged_releases_but_keep_the_attempt() {
    let Some(db) = migrated_test_db_or_skip("env_live_environment_views").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", true).await;
    let production = test.confirmed_production(&beta).await;
    let url = format!("/api/v1/projects/{}/environments", test.project);
    let records = test.get(&url).await;
    assert!(
        records["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["current_deployment"]["status"] == "succeeded")
    );
    sqlx::query("UPDATE environment_deployments SET confirmed_commit_sha=NULL WHERE id=$1")
        .bind(Uuid::parse_str(&beta).unwrap())
        .execute(&test.app.pool)
        .await
        .unwrap();
    let records = test.get(&url).await;
    for (env, id) in [(&test.beta, beta), (&test.production, production)] {
        let item = records["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == *env)
            .unwrap();
        let detail = test.get(&format!("{url}/{env}")).await;
        for projection in [item, &detail] {
            assert!(projection["current_deployment_id"].is_null());
            assert!(projection["current_deployment"].is_null());
            assert_eq!(projection["last_deployment"]["id"], id);
        }
        assert_eq!(
            current_deployment_pointer(&test.app.pool, env).await,
            Some(Uuid::parse_str(&id).unwrap())
        );
    }
    assert!(test.target().await.body["current_deployment"].is_null());
}

#[tokio::test]
async fn replay_cannot_return_success_when_the_provider_confirmation_was_lost() {
    let Some(db) = migrated_test_db_or_skip("env_missing_provider_confirmation").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", true).await;
    let production = test.confirmed_production(&beta).await;
    for id in [&production, &beta] {
        sqlx::query("UPDATE environment_deployments SET confirmed_version_tag=NULL WHERE id=$1")
            .bind(Uuid::parse_str(id).unwrap())
            .execute(&test.app.pool)
            .await
            .unwrap();
        let replay = if *id == production {
            test.approve(&beta, test.headers.clone()).await
        } else {
            promote_beta_candidate(
                &test.app,
                test.headers.clone(),
                test.project,
                &test.beta,
                &test.candidate,
                json!({"expected_revision":1,"version_tag":"beta-1"}),
            )
            .await
        };
        assert_eq!(replay.status, StatusCode::CONFLICT);
        assert!(replay.header("x-atrium-idempotent-replay").is_none());
    }
    test.check_production(1, 1).await;
    assert_eq!(provider_dispatch_count(&test.app.pool, &test.beta).await, 1);
}

async fn changed_evidence_before_confirmation(production: bool, review: bool) {
    let Some(db) = migrated_test_db_or_skip("env_confirmation_integrity").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", production).await;
    let (environment, id) = if production {
        (
            &test.production,
            deployment_id(&test.approve(&beta, test.headers.clone()).await),
        )
    } else {
        (&test.beta, beta)
    };
    let pool = &test.app.pool;
    let id_uuid = Uuid::parse_str(&id).unwrap();
    if review {
        sqlx::query(
            "INSERT INTO review_decisions(id,task_id,run_id,source,verdict,created_at)
            SELECT $2,task_id,run_id,'reviewer_agent','reject',created_at + interval '1 minute'
            FROM review_decisions WHERE task_id=$1 RETURNING id",
        )
        .bind(test.task)
        .bind(Uuid::now_v7())
        .fetch_one(pool)
        .await
        .unwrap();
    } else {
        sqlx::query("UPDATE environment_deployments SET snapshot=jsonb_set(snapshot,'{manifest,test_summary}',to_jsonb('Replaced'::text)) WHERE id=$1")
            .bind(id_uuid).execute(pool).await.unwrap();
    }
    let result = refresh(
        &test.app,
        test.headers.clone(),
        test.project,
        environment,
        &id,
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    assert_eq!(result.body["status"], "failed");
    assert_eq!(result.body["error"], "deployment_evidence_mismatch");
    let state:(String,Option<String>,i64)=sqlx::query_as("SELECT status,confirmed_commit_sha,
        (SELECT count(*) FROM environment_deployment_events WHERE deployment_id=$1 AND to_status='succeeded')
        FROM environment_deployments WHERE id=$1").bind(id_uuid).fetch_one(pool).await.unwrap();
    assert_eq!(state, ("failed".into(), None, 0));
    assert_eq!(current_deployment_pointer(pool, environment).await, None);
    assert_eq!(provider_dispatch_count(pool, environment).await, 1);
}

#[tokio::test]
async fn beta_confirmation_rejects_an_altered_manifest() {
    changed_evidence_before_confirmation(false, false).await;
}

#[tokio::test]
async fn beta_confirmation_rechecks_review() {
    changed_evidence_before_confirmation(false, true).await;
}

#[tokio::test]
async fn production_confirmation_rejects_an_altered_manifest() {
    changed_evidence_before_confirmation(true, false).await;
}

#[tokio::test]
async fn production_confirmation_rechecks_review() {
    changed_evidence_before_confirmation(true, true).await;
}

#[tokio::test]
async fn threshold_cannot_release_an_altered_pending_snapshot() {
    let Some(db) = migrated_test_db_or_skip("env_changed_pending").await else {
        return;
    };
    let test = Delivery::new(&db, 2).await;
    let beta = test.beta("beta-1", true).await;
    let first = test.approve(&beta, test.headers.clone()).await;
    assert_eq!(first.body["status"], "queued");
    let id = Uuid::parse_str(&deployment_id(&first)).unwrap();
    let snapshot: Value =
        sqlx::query_scalar("SELECT snapshot FROM environment_deployments WHERE id=$1")
            .bind(id)
            .fetch_one(&test.app.pool)
            .await
            .unwrap();
    for (path, value) in [
        ("{manifest,test_summary}", json!("Changed")),
        (
            "{candidate_identity,artifact_digest}",
            json!(format!("sha256:{}", "e".repeat(64))),
        ),
        ("{candidate_id}", json!(Uuid::now_v7())),
        ("{approval,confirmed}", json!(false)),
        ("{approval,approved_by}", json!(Uuid::now_v7())),
        ("{approval_count}", json!(2)),
        ("{rollback_of_deployment_id}", json!(Uuid::now_v7())),
    ] {
        sqlx::query("UPDATE environment_deployments SET snapshot=jsonb_set($2,$3::text::text[],$4) WHERE id=$1")
            .bind(id).bind(&snapshot).bind(path).bind(value).execute(&test.app.pool).await.unwrap();
        assert_eq!(
            test.approve(&beta, test.owner_headers.clone()).await.status,
            StatusCode::CONFLICT,
            "{path}"
        );
        test.check_production(1, 0).await;
    }
    sqlx::query("UPDATE environment_deployments SET snapshot=$2 WHERE id=$1")
        .bind(id)
        .bind(snapshot)
        .execute(&test.app.pool)
        .await
        .unwrap();
    let approved = test.approve(&beta, test.owner_headers.clone()).await;
    assert_eq!(approved.body["status"], "building", "{}", approved.text);
    test.check_production(2, 1).await;
}

#[tokio::test]
async fn a_revoked_session_cannot_dispatch_a_rollback() {
    let Some(db) = migrated_test_db_or_skip("env_revoked_rollback").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let first = test.beta("beta-1", true).await;
    let current = test.beta("beta-2", true).await;
    let action = rollback(
        &test.app,
        test.headers.clone(),
        test.project,
        &test.beta,
        json!({"target_deployment_id":first,"reason":"Return to first beta"}),
    );
    let reply = during_write(&test.app.pool, "audit_events", action, test.revoke()).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(provider_dispatch_count(&test.app.pool, &test.beta).await, 2);
    assert_eq!(deployment_count(&test.app.pool, &test.beta).await, 2);
    assert_eq!(
        current_deployment_pointer(&test.app.pool, &test.beta).await,
        Some(Uuid::parse_str(&current).unwrap())
    );
}

async fn revoke_while_waiting_for_environment(cancel: bool) {
    let Some(db) = migrated_test_db_or_skip("env_revoked_operator").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let active = test.beta("beta-1", false).await;
    let mut gate = test.app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM environments WHERE id=$1 FOR NO KEY UPDATE")
        .bind(Uuid::parse_str(&test.beta).unwrap())
        .fetch_one(gate.as_mut())
        .await
        .unwrap();
    let action = async {
        if cancel {
            cancel_deployment(
                &test.app,
                test.headers.clone(),
                test.project,
                &test.beta,
                &active,
                "Stop",
            )
            .await
        } else {
            refresh(
                &test.app,
                test.headers.clone(),
                test.project,
                &test.beta,
                &active,
            )
            .await
        }
    };
    tokio::pin!(action);
    tokio::select! {
        response=&mut action=> panic!("request did not wait for the environment: {}",response.status),
        ()=wait_for_row_waiter(&mut gate,"environment after authorization")=>{}
    }
    test.revoke().await;
    gate.commit().await.unwrap();
    let response = action.await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    let state: (String, i64) =
        sqlx::query_as("SELECT status,revision FROM environment_deployments WHERE id=$1")
            .bind(Uuid::parse_str(&active).unwrap())
            .fetch_one(&test.app.pool)
            .await
            .unwrap();
    assert_eq!(state, ("building".to_owned(), 2));
    assert_eq!(
        current_deployment_pointer(&test.app.pool, &test.beta).await,
        None
    );
}

#[tokio::test]
async fn refresh_rechecks_session_after_waiting_for_the_environment() {
    revoke_while_waiting_for_environment(false).await;
}

#[tokio::test]
async fn cancel_rechecks_session_after_waiting_for_the_environment() {
    revoke_while_waiting_for_environment(true).await;
}

#[tokio::test]
async fn a_candidate_request_must_not_fall_through_to_a_custom_trigger() {
    let Some(db) = migrated_test_db_or_skip("env_other_lane").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let other = env_id(&create_env(&test.app,test.headers.clone(),test.project,json!({
        "name":"Other", "slug":"other","kind":"custom","deploy_policy":"manual","provider_config":{"provider":"fake"}
    })).await);
    for source in ["candidate", "commit"] {
        let response = trigger(
            &test.app,
            test.headers.clone(),
            test.project,
            &other,
            json!({"source_type":source,"candidate_id":test.candidate,"commit_sha":MERGE_C}),
        )
        .await;
        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(provider_dispatch_count(&test.app.pool, &other).await, 0);
        assert_eq!(deployment_count(&test.app.pool, &other).await, 0);
    }
}

#[tokio::test]
async fn expiry_while_waiting_for_the_durable_dispatch_claim_leaves_no_intent() {
    let Some(db) = migrated_test_db_or_skip("env_expire_claim").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let pool = &test.app.pool;
    let action = promote_beta_candidate(
        &test.app,
        test.headers.clone(),
        test.project,
        &test.beta,
        &test.candidate,
        json!({"expected_revision":1}),
    );
    let response = during_write(pool, "environment_dispatch_claims", action, async {
        test.app.set_now(now() + time::Duration::days(365));
    })
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM environment_dispatch_claims),
                (SELECT count(*) FROM environment_deployments),
                (SELECT count(*) FROM environment_deployment_events),
                (SELECT count(*) FROM environment_candidates WHERE status='frozen')",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(counts, (0, 0, 0, 1));
}

#[tokio::test]
async fn a_changed_deploy_pat_cannot_publish_or_replay_a_deployment() {
    let Some(db) = migrated_test_db_or_skip("env_deploy_pat").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let pool = &test.app.pool;
    let (token, id) = create_pat(
        pool,
        test.manager,
        &[test.project],
        &["environment:deploy"],
        false,
        "delivery",
    )
    .await;
    let action = || {
        promote_beta_candidate(
            &test.app,
            bearer_headers(&token),
            test.project,
            &test.beta,
            &test.candidate,
            json!({"expected_revision":1}),
        )
    };
    let reply = during_write(pool, "audit_events", action(), async {
        sqlx::query("UPDATE personal_access_tokens SET read_only=true WHERE id=$1 RETURNING id")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap();
    })
    .await;
    reply.assert_error(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(deployment_count(pool, &test.beta).await, 0);
    sqlx::query("UPDATE personal_access_tokens SET read_only=false WHERE id=$1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    let deployed = action().await;
    assert_eq!(deployed.body["status"], "building", "{}", deployed.text);
    let mut gate = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM environments WHERE id=$1 FOR NO KEY UPDATE")
        .bind(Uuid::parse_str(&test.beta).unwrap())
        .fetch_one(gate.as_mut())
        .await
        .unwrap();
    let replay = action();
    tokio::pin!(replay);
    tokio::select! {
        response=&mut replay=>panic!("request did not wait for destination: {}",response.status),
        ()=wait_for_row_waiter(&mut gate,"replay destination")=>{}
    }
    sqlx::query(
        "DELETE FROM personal_access_token_projects WHERE token_id=$1 RETURNING project_id",
    )
    .bind(id)
    .fetch_one(gate.as_mut())
    .await
    .unwrap();
    gate.commit().await.unwrap();
    let denied = replay.await;
    denied.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert!(denied.header("x-atrium-idempotent-replay").is_none());
    assert_eq!(deployment_count(pool, &test.beta).await, 1);
    assert_eq!(provider_dispatch_count(pool, &test.beta).await, 1);
}

#[tokio::test]
async fn changed_production_snapshot_cannot_be_returned_on_replay() {
    let Some(db) = migrated_test_db_or_skip("env_replay_snapshot").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", true).await;
    let first = test.approve(&beta, test.headers.clone()).await;
    assert_eq!(first.body["status"], "building");
    let id = Uuid::parse_str(&deployment_id(&first)).unwrap();
    let snapshot: Value =
        sqlx::query_scalar("SELECT snapshot FROM environment_deployments WHERE id=$1")
            .bind(id)
            .fetch_one(&test.app.pool)
            .await
            .unwrap();
    for (path, value) in [
        ("{manifest,test_summary}", json!("Changed")),
        ("{candidate_identity,tree_sha}", json!(MERGE_D)),
        ("{approval,confirmed}", json!(false)),
        ("{approval,approved_by}", json!(Uuid::now_v7())),
        ("{approval_count}", json!(42)),
        ("{required_approvals}", json!(2)),
        ("{beta_commit_sha}", json!(MERGE_C)),
    ] {
        sqlx::query("UPDATE environment_deployments SET snapshot=jsonb_set($2,$3::text::text[],$4) WHERE id=$1")
            .bind(id).bind(&snapshot).bind(path).bind(value).execute(&test.app.pool).await.unwrap();
        let denied = test.approve(&beta, test.headers.clone()).await;
        assert_eq!(denied.status, StatusCode::CONFLICT, "{path}");
        assert!(denied.header("x-atrium-idempotent-replay").is_none());
        test.check_production(1, 1).await;
    }
    sqlx::query("UPDATE environment_deployments SET snapshot=$2 WHERE id=$1")
        .bind(id)
        .bind(snapshot)
        .execute(&test.app.pool)
        .await
        .unwrap();
    let replay = test.approve(&beta, test.headers.clone()).await;
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body, first.body);
    test.check_production(1, 1).await;
}

#[tokio::test]
async fn beta_rollback_and_replay_require_the_original_snapshot() {
    let Some(db) = migrated_test_db_or_skip("env_rollback_snapshot").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let first = test.beta("beta-1", true).await;
    let current = test.beta("beta-2", true).await;
    let action = || {
        rollback(
            &test.app,
            test.headers.clone(),
            test.project,
            &test.beta,
            json!({"target_deployment_id":first,"reason":"Restore original beta"}),
        )
    };
    let mut id = Uuid::parse_str(&first).unwrap();
    for dispatches in [2, 3] {
        let original: Value =
            sqlx::query_scalar("SELECT snapshot FROM environment_deployments WHERE id=$1")
                .bind(id)
                .fetch_one(&test.app.pool)
                .await
                .unwrap();
        sqlx::query("UPDATE environment_deployments SET snapshot=jsonb_set(snapshot,'{manifest,test_summary}',to_jsonb('Changed'::text)) WHERE id=$1")
            .bind(id).execute(&test.app.pool).await.unwrap();
        let denied = action().await;
        assert_eq!(denied.status, StatusCode::CONFLICT);
        assert!(denied.header("x-atrium-idempotent-replay").is_none());
        assert_eq!(
            provider_dispatch_count(&test.app.pool, &test.beta).await,
            dispatches
        );
        assert_eq!(
            deployment_count(&test.app.pool, &test.beta).await,
            dispatches
        );
        assert_eq!(
            current_deployment_pointer(&test.app.pool, &test.beta).await,
            Some(Uuid::parse_str(&current).unwrap())
        );
        sqlx::query("UPDATE environment_deployments SET snapshot=$2 WHERE id=$1")
            .bind(id)
            .bind(original)
            .execute(&test.app.pool)
            .await
            .unwrap();
        let restored = action().await;
        assert_eq!(restored.body["status"], "building", "{}", restored.text);
        if dispatches == 3 {
            assert_eq!(restored.header("x-atrium-idempotent-replay"), Some("true"));
            assert_eq!(restored.body["id"], json!(id));
        }
        id = Uuid::parse_str(&deployment_id(&restored)).unwrap();
    }
    assert_eq!(provider_dispatch_count(&test.app.pool, &test.beta).await, 3);
}

#[tokio::test]
async fn promotion_replay_and_production_target_require_the_original_links() {
    let Some(db) = migrated_test_db_or_skip("env_replay_links").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let beta = test.beta("beta-1", true).await;
    sqlx::query("DELETE FROM environment_candidate_tasks WHERE task_id=$1 RETURNING candidate_id")
        .bind(test.task)
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
    let replay = promote_beta_candidate(
        &test.app,
        test.headers.clone(),
        test.project,
        &test.beta,
        &test.candidate,
        json!({"version_tag":"beta-1","expected_revision":1}),
    )
    .await;
    assert_eq!(replay.status, StatusCode::CONFLICT);
    assert!(replay.header("x-atrium-idempotent-replay").is_none());
    let target = send(
        &test.app,
        Method::GET,
        &format!(
            "/api/v1/projects/{}/environments/{}/production-target",
            test.project, test.production
        ),
        test.headers.clone(),
        None,
    )
    .await;
    assert_eq!(target.status, StatusCode::OK);
    assert!(target.body["latest_stable_beta"].is_null());
    let candidates = send(
        &test.app,
        Method::GET,
        &format!("/api/v1/projects/{}/environment-candidates", test.project),
        test.headers.clone(),
        None,
    )
    .await;
    assert_eq!(candidates.status, StatusCode::OK);
    assert_eq!(candidates.body["items"][0]["id"], test.candidate);
    assert_eq!(candidates.body["items"][0]["manifest"]["verified"], false);
    assert_eq!(
        test.approve(&beta, test.headers.clone()).await.status,
        StatusCode::CONFLICT
    );
    test.check_production(0, 0).await;
}

#[tokio::test]
async fn direct_trigger_replays_after_confirmation_with_the_displayed_revision() {
    let Some(db) = migrated_test_db_or_skip("env_direct_revision").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let head: String = sqlx::query_scalar(
        "SELECT composed_commit_sha FROM environment_candidates WHERE project_id=$1",
    )
    .bind(test.project)
    .fetch_one(&test.app.pool)
    .await
    .unwrap();
    let action = || {
        trigger(
            &test.app,
            test.headers.clone(),
            test.project,
            &test.beta,
            json!({"source_type":"candidate","candidate_id":test.candidate,"commit_sha":head,"expected_revision":1}),
        )
    };
    let first = action().await;
    assert_eq!(first.body["status"], "building", "{}", first.text);
    let confirmed = refresh(
        &test.app,
        test.headers.clone(),
        test.project,
        &test.beta,
        &deployment_id(&first),
    )
    .await;
    assert_eq!(confirmed.body["status"], "succeeded");
    let replay = action().await;
    assert_eq!(
        replay.header("x-atrium-idempotent-replay"),
        Some("true"),
        "{}",
        replay.text
    );
    assert_eq!(replay.body, confirmed.body);
    assert_eq!(provider_dispatch_count(&test.app.pool, &test.beta).await, 1);
    let different = trigger(
        &test.app,
        test.headers.clone(),
        test.project,
        &test.beta,
        json!({"source_type":"candidate","candidate_id":test.candidate,"commit_sha":head,
            "version_tag":"new","expected_revision":1}),
    )
    .await;
    different.assert_error(StatusCode::CONFLICT, "revision_conflict");
}

async fn revoke_configuration(action: &str) {
    let Some(db) = migrated_test_db_or_skip("env_config_revocation").await else {
        return;
    };
    let test = Delivery::new(&db, 1).await;
    let pool = &test.app.pool;
    let base = format!("/api/v1/projects/{}", test.project);
    let binding = json!({
        "provider":"gitea_actions","secret_ref":"secret://atrium/fixture",
        "destination":"https://gitea.example.invalid/atrium/fixture"
    });
    let bindings = format!("{base}/environment-secret-bindings");
    let beta = format!("{base}/environments/{}", test.beta);
    let (method, url, body) = match action {
        "create" => (
            Method::POST,
            format!("{base}/environments"),
            Some(json!({
                "name":"New", "slug":"new","kind":"custom","deploy_policy":"manual","provider_config":{"provider":"fake"}
            })),
        ),
        "edit" => (
            Method::PATCH,
            beta,
            Some(json!({"name":"Edited","expected_revision":1})),
        ),
        "delete" => (Method::DELETE, format!("{beta}?expected_revision=1"), None),
        "grant" => (Method::POST, bindings, Some(binding)),
        "revoke" => {
            let created = send_json(
                &test.app,
                Method::POST,
                &bindings,
                test.owner_headers.clone(),
                Some(&binding),
            )
            .await;
            assert_eq!(created.status, StatusCode::OK);
            (
                Method::DELETE,
                format!("{bindings}/{}", created.body["id"].as_str().unwrap()),
                None,
            )
        }
        _ => unreachable!(),
    };
    let before = || async {
        sqlx::query_as::<_,(Value,Value,i64,i64)>(
            "SELECT (SELECT jsonb_agg(e ORDER BY e.id) FROM environments e WHERE project_id=$1),
                    COALESCE((SELECT jsonb_agg(b ORDER BY b.id) FROM environment_secret_bindings b WHERE project_id=$1),'[]'::jsonb),
                    (SELECT count(*) FROM events WHERE project_id=$1),
                    (SELECT count(*) FROM audit_events WHERE project_id=$1 AND action LIKE 'environment.%')"
        ).bind(test.project).fetch_one(pool).await.unwrap()
    };
    let saved = before().await;
    let response=during_write(pool,"audit_events",send_json(&test.app,method,&url,test.owner_headers.clone(),body.as_ref()),async {
        sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id IN (SELECT id FROM accounts WHERE global_role='owner') RETURNING id")
            .fetch_one(pool).await.unwrap();
    }).await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{action}");
    assert_eq!(saved, before().await);
}

#[tokio::test]
async fn creating_an_environment_requires_a_current_session() {
    revoke_configuration("create").await;
}
#[tokio::test]
async fn updating_an_environment_requires_a_current_session() {
    revoke_configuration("edit").await;
}
#[tokio::test]
async fn deleting_an_environment_requires_a_current_session() {
    revoke_configuration("delete").await;
}
#[tokio::test]
async fn granting_a_provider_binding_requires_a_current_session() {
    revoke_configuration("grant").await;
}
#[tokio::test]
async fn revoking_a_provider_binding_requires_a_current_session() {
    revoke_configuration("revoke").await;
}
