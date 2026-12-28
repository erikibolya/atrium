//! Automatic alpha must retain the exact approved checkout across queueing,
//! dispatch, provider confirmation and reads. All Git results are local fixtures.

use super::*;
use atrium_server::environments::reconcile_environment_deployments_once;
use p7_03_support::TestResponse;
use support::db::{TestDatabase, wait_for_row_waiter};

struct Alpha {
    app: TestApp,
    project: Uuid,
    owner: Uuid,
    worker: Uuid,
    env: Uuid,
    headers: HeaderMap,
    worker_headers: HeaderMap,
}

impl Alpha {
    async fn new(db: &TestDatabase) -> Self {
        Self::with_provider(
            db,
            EnvironmentProviderRegistry::with_fake(),
            json!({"provider":"fake","fake_outcome":"succeed"}),
        )
        .await
    }

    async fn with_provider(
        db: &TestDatabase,
        providers: EnvironmentProviderRegistry,
        config: Value,
    ) -> Self {
        let app = TestApp::new_with_providers(db, now(), providers);
        let pool = &app.pool;
        let owner = seed_account(pool, "auto@example.test", "owner").await;
        let project = seed_project(pool, "alpha-check", "Alpha check", owner).await;
        set_repository_url(
            pool,
            project,
            Some("ssh://git@git.example.invalid:2222/org/repo.git"),
        )
        .await;
        let headers = login(&app, "auto@example.test").await.mutation_headers();
        authorize_provider_config_bindings(pool, project, owner, &config).await;
        let response = create_env(
            &app,
            headers.clone(),
            project,
            json!({
                "name":"Alpha", "slug":"alpha", "kind":"alpha", "target_branch":"dev",
                "deploy_policy":"auto", "provider_config":config
            }),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let env = Uuid::parse_str(&env_id(&response)).unwrap();
        let worker = seed_worker(pool, "alpha-proof-worker").await;
        let (token, _) = create_agent_token(
            pool,
            owner,
            &[project],
            &["worker:register", "worker:execute"],
            Some(worker),
        )
        .await;
        let worker_headers = with_protocol_header(bearer_headers(&token));
        Self {
            app,
            project,
            owner,
            worker,
            env,
            headers,
            worker_headers,
        }
    }

    fn path(&self) -> String {
        format!(
            "/api/v1/projects/{}/environments/{}",
            self.project, self.env
        )
    }

    async fn complete(&self, commit: &str) -> (Uuid, TestResponse) {
        let task =
            seed_done_task_with_merge(&self.app.pool, self.project, commit, "done", Some(commit))
                .await;
        let completed = complete_checkout_sync_via_http(
            &self.app,
            &self.app.pool,
            self.owner,
            self.project,
            self.worker,
            &self.worker_headers,
            task,
            commit,
            None,
            "refs/heads/dev",
        )
        .await;
        (task, completed)
    }

    async fn synced(&self, commit: &str) -> Uuid {
        let (task, completed) = self.complete(commit).await;
        assert_eq!(completed.status, StatusCode::OK, "{}", completed.text);
        assert_eq!(completed.body["status"], "succeeded");
        task
    }

    async fn enqueue(&self, commit: &str) -> Uuid {
        let pool = &self.app.pool;
        let task =
            seed_done_task_with_merge(pool, self.project, commit, "done", Some(commit)).await;
        let run_id = sqlx::query_scalar("SELECT id FROM runs WHERE task_id=$1")
            .bind(task)
            .fetch_one(pool)
            .await
            .unwrap();
        let job = CheckoutSyncService::new(pool.clone())
            .enqueue(&EnqueueCheckoutSyncRequest {
                project_id: self.project,
                task_id: Some(task),
                run_id,
                merge_commit: commit.to_owned(),
                actor: QueueActor::User(self.owner),
                now: now(),
            })
            .await
            .unwrap()
            .job;
        Uuid::parse_str(&job.job_id).unwrap()
    }

    async fn claim(&self) -> TestResponse {
        send_json(
            &self.app,
            Method::POST,
            "/api/v1/worker/checkout-sync/claim",
            self.worker_headers.clone(),
            Some(&json!({"worker_id":self.worker})),
        )
        .await
    }

    async fn result(&self, job: Uuid, body: &Value) -> TestResponse {
        send_json(
            &self.app,
            Method::POST,
            &format!("/api/v1/worker/checkout-sync/{job}/result"),
            self.worker_headers.clone(),
            Some(body),
        )
        .await
    }

    async fn refresh(&self, commit: &str) -> TestResponse {
        let id: Uuid = sqlx::query_scalar(
            "SELECT id FROM environment_deployments WHERE environment_id=$1 AND commit_sha=$2",
        )
        .bind(self.env)
        .bind(commit)
        .fetch_one(&self.app.pool)
        .await
        .unwrap();
        refresh(
            &self.app,
            self.headers.clone(),
            self.project,
            &self.env.to_string(),
            &id.to_string(),
        )
        .await
    }

    async fn check(&self, dispatched: &[&str], pending: &[&str]) {
        let calls: Vec<String> = sqlx::query_scalar(
            "SELECT d.commit_sha FROM environment_deployment_events e
             JOIN environment_deployments d ON d.id=e.deployment_id
             WHERE e.environment_id=$1 AND e.event_type='provider_dispatched' ORDER BY e.id",
        )
        .bind(self.env)
        .fetch_all(&self.app.pool)
        .await
        .unwrap();
        let claims: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_dispatch_claims WHERE environment_id=$1",
        )
        .bind(self.env)
        .fetch_one(&self.app.pool)
        .await
        .unwrap();
        let fifo: Vec<String> = sqlx::query_scalar(
            "SELECT commit_sha FROM environment_pending_alpha_deployments
             WHERE environment_id=$1 ORDER BY queue_seq",
        )
        .bind(self.env)
        .fetch_all(&self.app.pool)
        .await
        .unwrap();
        assert_eq!(calls, dispatched);
        assert_eq!(
            usize::try_from(claims).unwrap(),
            dispatched.len(),
            "uncommitted dispatch"
        );
        assert_eq!(fifo, pending);
    }

    async fn staged(&self) -> Uuid {
        self.synced(MERGE_A).await;
        let b = self.synced(MERGE_B).await;
        self.check(&[MERGE_A], &[MERGE_B]).await;
        b
    }
}

#[tokio::test]
async fn checkout_requires_a_fresh_heartbeat_through_claim_publication() {
    let Some(db) = migrated_test_db_or_skip("env_git_heartbeat").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let job = test.enqueue(MERGE_A).await;
    let pool = &test.app.pool;
    let heartbeat = async |at: Option<OffsetDateTime>| {
        sqlx::query("UPDATE workers SET last_heartbeat_at=$2 WHERE id=$1")
            .bind(test.worker)
            .bind(at)
            .execute(pool)
            .await
            .unwrap();
    };
    let limit = time::Duration::milliseconds(
        i64::try_from(test.app.state.config().worker_offline_after_ms()).unwrap(),
    );
    for at in [None, Some(now() - limit)] {
        heartbeat(at).await;
        assert_eq!(test.claim().await.status, StatusCode::NO_CONTENT);
    }
    let second = time::Duration::seconds(1);
    heartbeat(Some(now() - limit + second)).await;
    let delayed = support::db::during_write(pool, "audit_events", test.claim(), async {
        test.app.clock.advance(second);
    })
    .await;
    assert_eq!(delayed.status, StatusCode::NO_CONTENT);
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT status='queued' AND attempt=0 AND NOT EXISTS(
            SELECT FROM audit_events WHERE target_id=$1 AND action='checkout.sync_claimed')
         FROM checkout_sync_jobs WHERE id=$1",
        )
        .bind(job)
        .fetch_one(pool)
        .await
        .unwrap()
    );
    heartbeat(Some(test.app.clock.current())).await;
    let claimed = test.claim().await;
    assert_eq!(claimed.status, StatusCode::OK);
    assert_eq!(claimed.body["job"]["attempt"], 1);
    // The existing checkout can still finish after a subsequent heartbeat gap.
    heartbeat(None).await;
    let result = test.result(job,&json!({
        "worker_id":test.worker, "lease_id":claimed.body["job"]["lease_id"],
        "lease_token":claimed.body["job"]["lease_token"], "status":"succeeded","remote_head":MERGE_A
    })).await;
    assert_eq!(result.body["status"], "succeeded");
    test.check(&[MERGE_A], &[]).await;
}

#[tokio::test]
async fn ops_counts_the_git_lease_without_consuming_a_command_slot() {
    let Some(db) = migrated_test_db_or_skip("env_git_counts").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    test.enqueue(MERGE_A).await;
    assert_eq!(test.claim().await.status, StatusCode::OK);
    let get = async |path: &str| {
        let response = send(&test.app, Method::GET, path, test.headers.clone(), None).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    };
    let assert_counts = async |leases: u64, slots: u64| {
        let detail = get(&format!("/api/v1/ops/workers/{}", test.worker)).await;
        let workers = get("/api/v1/ops/workers").await;
        for item in [&detail, &workers["workers"][0], &workers["summary"]] {
            assert_eq!(item["active_leases"], leases);
            assert_eq!(item["used_slots"], slots);
        }
        let queue = get("/api/v1/ops/queue").await;
        assert_eq!(queue["health"]["active_leases"], slots);
        let drain = get("/api/v1/ops/drain").await;
        assert_eq!(drain["active_leases"], leases);
        assert_eq!(drain["active_projects"], u64::from(leases > 0));
    };
    assert_counts(1, 0).await;
    let pool = &test.app.pool;
    let task =
        p7_03_support::seed_task(pool, test.project, "Another task", "running", 1, 0, 3, 3).await;
    p7_03_support::seed_command(
        pool,
        test.project,
        task,
        None,
        Some(test.worker),
        "claimed",
        Some(now() + time::Duration::seconds(60)),
        Some(&"a".repeat(64)),
    )
    .await;
    assert_counts(2, 1).await;
    test.app.clock.advance(time::Duration::seconds(60));
    assert_counts(1, 0).await;
    test.app.clock.advance(time::Duration::seconds(60));
    assert_counts(0, 0).await;
}

#[tokio::test]
async fn worker_drain_stops_fresh_checkouts_but_accepts_the_existing_result() {
    let Some(db) = migrated_test_db_or_skip("env_drain_worker").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let job = test.enqueue(MERGE_A).await;
    let set_state = async |status: &str| {
        sqlx::query("UPDATE workers SET status=$2 WHERE id=$1")
            .bind(test.worker)
            .bind(status)
            .execute(&test.app.pool)
            .await
            .unwrap();
    };
    for status in ["draining", "updating", "offline"] {
        set_state(status).await;
        assert_eq!(
            test.claim().await.status,
            StatusCode::NO_CONTENT,
            "{status}"
        );
    }
    set_state("idle").await;
    let claim = test.claim().await;
    assert_eq!(claim.status, StatusCode::OK);
    assert_eq!(claim.body["job"]["attempt"], 1);
    set_state("draining").await;
    let result = test.result(job,&json!({
        "worker_id":test.worker, "lease_id":claim.body["job"]["lease_id"],
        "lease_token":claim.body["job"]["lease_token"], "status":"succeeded","remote_head":MERGE_A
    })).await;
    assert_eq!(result.body["status"], "succeeded");
    test.check(&[MERGE_A], &[]).await;
}

#[tokio::test]
async fn worker_revocation_counts_the_live_git_lease_until_its_deadline() {
    let Some(db) = migrated_test_db_or_skip("env_revoke_worker").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let job = test.enqueue(MERGE_A).await;
    let claim = test.claim().await;
    assert_eq!(claim.status, StatusCode::OK);
    let revoke = async || {
        let response = send_json(
            &test.app,
            Method::POST,
            &format!("/api/v1/ops/actions/workers/{}/revoke", test.worker),
            test.headers.clone(),
            Some(&json!({"reason_code":"worker_compromised"})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    };
    let revoked = revoke().await;
    assert_eq!(revoked["active_leases"], 1);
    assert_eq!(revoked["revoked_agent_tokens"], 1);
    let refused = test.result(job,&json!({
        "worker_id":test.worker, "lease_id":claim.body["job"]["lease_id"],
        "lease_token":claim.body["job"]["lease_token"], "status":"succeeded","remote_head":MERGE_A
    })).await;
    assert!(matches!(
        refused.status,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
    ));
    test.check(&[], &[]).await;
    test.app
        .clock
        .advance(atrium_server::updates::sync_jobs::DEFAULT_SYNC_LEASE_TTL);
    assert_eq!(revoke().await["active_leases"], 0);
    let supervisor = atrium_server::supervisor::SupervisorService::new(test.app.pool.clone());
    let status = supervisor
        .start_deploy_drain(test.app.clock.current(), None, None, None)
        .await
        .unwrap();
    assert!(status.drained);
    assert_eq!(status.active_leases, 0);
}

#[tokio::test]
async fn drain_pauses_automatic_provider_status_checks_and_preserves_pending_order() {
    let Some(db) = migrated_test_db_or_skip("env_drain_poll").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    test.staged().await;
    let action = async |name: &str| {
        let result = send_json(
            &test.app,
            Method::POST,
            &format!("/api/v1/ops/drain/{name}"),
            test.headers.clone(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        result.body
    };
    assert_eq!(action("start").await["drained"], true);
    let sweep = || reconcile_environment_deployments_once(&test.app.state);
    let held = sweep().await.unwrap();
    assert_eq!(held.polled_deployments, 0);
    assert_eq!(held.failed_environments, 0);
    test.check(&[MERGE_A], &[MERGE_B]).await;
    assert_eq!(action("resume").await["active"], false);
    let resumed = sweep().await.unwrap();
    assert_eq!(resumed.confirmed_deployments, 1);
    assert_eq!(resumed.alpha_deployments_dispatched, 1);
    test.check(&[MERGE_A, MERGE_B], &[]).await;
}

#[tokio::test]
async fn deploy_drain_waits_for_an_inflight_status_write_without_blocking_ops() {
    let Some(db) = migrated_test_db_or_skip("env_drain_write").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    test.staged().await;
    let ops = async |action: &str| {
        let response = send_json(
            &test.app,
            Method::POST,
            &format!("/api/v1/ops/drain/{action}"),
            test.headers.clone(),
            Some(&json!({"timeout_ms":1000})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    };
    let report = support::db::during_write(
        &test.app.pool,
        "environment_deployment_events",
        Box::pin(reconcile_environment_deployments_once(&test.app.state)),
        async {
            let started = ops("start").await;
            assert_eq!(started["active"], true);
            assert_eq!(started["drained"], false, "delivery has not committed");
            assert_eq!(started["active_leases"], 0);
            test.app.clock.advance(time::Duration::seconds(1));
            for _ in 0..2 {
                let waiting = ops("wait").await;
                assert_eq!(waiting["timed_out"], true);
                assert_eq!(waiting["drained"], false);
                assert!(waiting["timed_out_at"].is_string());
            }
            let events: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM events WHERE type='supervisor.deploy_drain_drained'",
            )
            .fetch_one(&test.app.pool)
            .await
            .unwrap();
            assert_eq!(events, 0);
        },
    )
    .await
    .unwrap();
    assert_eq!(report.confirmed_deployments, 1);
    assert_eq!(report.alpha_deployments_dispatched, 0);
    test.check(&[MERGE_A], &[MERGE_B]).await;
    assert_eq!(ops("wait").await["drained"], true);
    assert_eq!(ops("wait").await["drained"], true);
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type='supervisor.deploy_drain_drained'",
    )
    .fetch_one(&test.app.pool)
    .await
    .unwrap();
    assert_eq!(events, 1);
    let timeouts: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM events WHERE type='supervisor.deploy_drain_timed_out'),
            (SELECT count(*) FROM audit_events WHERE action='supervisor.deploy_drain_timed_out')",
    )
    .fetch_one(&test.app.pool)
    .await
    .unwrap();
    assert_eq!(timeouts, (1, 1));
}

#[tokio::test]
async fn drain_timeout_cannot_disappear_when_the_last_write_finishes_before_the_next_tick() {
    let Some(db) = migrated_test_db_or_skip("env_drain_late_write").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    test.staged().await;
    let ops = async |action: &str| {
        let response = send_json(
            &test.app,
            Method::POST,
            &format!("/api/v1/ops/drain/{action}"),
            test.headers.clone(),
            Some(&json!({"timeout_ms":1000})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    };
    let pool = &test.app.pool;
    let report = support::db::during_write(
        pool,
        "environment_deployment_events",
        Box::pin(reconcile_environment_deployments_once(&test.app.state)),
        async {
            let started = ops("start").await;
            assert_eq!(started["drained"], false);
            assert_eq!(started["active_leases"], 0);
            test.app.clock.advance(time::Duration::seconds(1));
            let status = send(
                &test.app,
                Method::GET,
                "/api/v1/ops/drain",
                test.headers.clone(),
                None,
            )
            .await;
            assert_eq!(status.body["timed_out"], true);
            assert_eq!(status.body["drained"], false);
        },
    )
    .await
    .unwrap();
    assert_eq!(report.confirmed_deployments, 1);
    assert_eq!(report.alpha_deployments_dispatched, 0);
    for _ in 0..2 {
        let status = ops("wait").await;
        assert_eq!(status["drained"], true);
        assert_eq!(status["timed_out"], true);
        assert!(status["timed_out_at"].is_string());
    }
    let actions:Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_events WHERE action LIKE 'supervisor.deploy_drain_%' ORDER BY seq"
    ).fetch_all(pool).await.unwrap();
    assert_eq!(
        actions,
        [
            "supervisor.deploy_drain_started",
            "supervisor.deploy_drain_timed_out",
            "supervisor.deploy_drain_drained"
        ]
    );
}

#[tokio::test]
async fn deploy_drain_wins_before_a_checkout_lease_is_published() {
    let Some(db) = migrated_test_db_or_skip("env_drain_claim").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let job = test.enqueue(MERGE_A).await;
    let pool = &test.app.pool;
    let claim = support::db::during_write(pool, "checkout_sync_jobs", test.claim(), async {
        let started = send_json(
            &test.app,
            Method::POST,
            "/api/v1/ops/drain/start",
            test.headers.clone(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(started.status, StatusCode::OK);
        assert_eq!(started.body["active_leases"], 0);
        assert_eq!(started.body["drained"], true);
    })
    .await;
    assert_eq!(claim.status, StatusCode::NO_CONTENT);
    assert_eq!(test.claim().await.status, StatusCode::NO_CONTENT);
    let unissued: bool = sqlx::query_scalar(
        "SELECT status='queued' AND lease_id IS NULL AND attempt=0 AND NOT EXISTS(
            SELECT FROM audit_events WHERE target_id=$1 AND action='checkout.sync_claimed')
         FROM checkout_sync_jobs WHERE id=$1",
    )
    .bind(job)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(unissued);
    let resumed = send_json(
        &test.app,
        Method::POST,
        "/api/v1/ops/drain/resume",
        test.headers.clone(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(resumed.body["active"], false);
    let dispatch = test.claim().await;
    assert_eq!(dispatch.status, StatusCode::OK);
    assert_eq!(dispatch.body["job"]["attempt"], 1);
    assert_eq!(dispatch.body["job"]["job_id"], job.to_string());
}

#[tokio::test]
async fn deployment_and_project_drains_count_running_git_and_hold_the_next_alpha() {
    for global in [true, false] {
        let Some(db) = migrated_test_db_or_skip("env_drain_alpha").await else {
            return;
        };
        let test = Alpha::new(&db).await;
        let job = test.enqueue(MERGE_A).await;
        let claim = test.claim().await;
        assert_eq!(claim.status, StatusCode::OK);
        let second = test.enqueue(MERGE_B).await;
        let path = if global {
            "/api/v1/ops/drain".to_owned()
        } else {
            format!("/api/v1/projects/{}/loop", test.project)
        };
        let action = async |name: &str| {
            let response = send_json(
                &test.app,
                Method::POST,
                &format!("{path}/{name}"),
                test.headers.clone(),
                Some(&json!({})),
            )
            .await;
            assert_eq!(response.status, StatusCode::OK, "{}", response.text);
            response.body
        };
        if global {
            let started = action("start").await;
            assert_eq!(started["active_leases"], 1);
            assert_eq!(started["active_projects"], 1);
            assert_eq!(started["drained"], false);
        } else {
            assert_eq!(action("drain").await["state"], "draining");
            let waiting:bool = sqlx::query_scalar(
                "SELECT active_leases=1 AND drained_at IS NULL FROM supervisor_project_drains WHERE project_id=$1",
            ).bind(test.project).fetch_one(&test.app.pool).await.unwrap();
            assert!(waiting, "project drain ignored the running checkout");
        }
        assert_eq!(test.claim().await.status, StatusCode::NO_CONTENT);
        let result = test.result(job,&json!({
            "worker_id":test.worker, "lease_id":claim.body["job"]["lease_id"],
            "lease_token":claim.body["job"]["lease_token"], "status":"succeeded","remote_head":MERGE_A
        })).await;
        assert_eq!(result.body["status"], "succeeded", "{}", result.text);
        test.check(&[], &[MERGE_A]).await;
        let sweep = reconcile_environment_deployments_once(&test.app.state)
            .await
            .unwrap();
        assert_eq!(sweep.alpha_deployments_dispatched, 0);
        test.check(&[], &[MERGE_A]).await;
        if global {
            let finished = action("wait").await;
            assert_eq!(finished["active_leases"], 0);
            assert_eq!(finished["drained"], true);
        } else {
            let supervisor =
                atrium_server::supervisor::SupervisorService::new(test.app.pool.clone());
            supervisor
                .evaluate_project_drain(test.project, now())
                .await
                .unwrap();
            let finished:bool = sqlx::query_scalar(
                "SELECT active_leases=0 AND drained_at IS NOT NULL FROM supervisor_project_drains WHERE project_id=$1",
            ).bind(test.project).fetch_one(&test.app.pool).await.unwrap();
            assert!(finished);
        }
        action("resume").await;
        let sweep = reconcile_environment_deployments_once(&test.app.state)
            .await
            .unwrap();
        assert_eq!(sweep.alpha_deployments_dispatched, 1);
        test.check(&[MERGE_A], &[]).await;
        let resumed = test.claim().await;
        assert_eq!(resumed.status, StatusCode::OK);
        assert_eq!(resumed.body["job"]["job_id"], second.to_string());
        assert_eq!(resumed.body["job"]["attempt"], 1);
    }
}

#[tokio::test]
async fn checkout_completion_must_commit_before_the_first_dispatch() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_sync_commit").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    sqlx::raw_sql(
        "CREATE TABLE unfinished(status text PRIMARY KEY);
         INSERT INTO unfinished VALUES ('queued'), ('running');
         ALTER TABLE checkout_sync_jobs ADD CONSTRAINT alpha_sync_gate FOREIGN KEY(status)
         REFERENCES unfinished(status) DEFERRABLE INITIALLY DEFERRED;",
    )
    .execute(&test.app.pool)
    .await
    .unwrap();
    let (task, rejected) = test.complete(MERGE_A).await;
    assert!(
        rejected.status.is_server_error() || rejected.status == StatusCode::CONFLICT,
        "{}",
        rejected.text
    );
    let saved: String =
        sqlx::query_scalar("SELECT status FROM checkout_sync_jobs WHERE task_id=$1")
            .bind(task)
            .fetch_one(&test.app.pool)
            .await
            .unwrap();
    assert_eq!(saved, "running");
    test.check(&[], &[]).await;
    let report = reconcile_environment_deployments_once(&test.app.state)
        .await
        .unwrap();
    assert_eq!(report.alpha_deployments_dispatched, 0);
}

#[tokio::test]
async fn replay_after_commit_loss_does_not_report_a_second_provider_dispatch() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_claim_recovery").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    // The provider accepted the first request. Abort the transaction saving
    // the handle, leaving the independent claim and the original FIFO entry.
    sqlx::raw_sql(
        "CREATE TABLE statuses(status text PRIMARY KEY);
         INSERT INTO statuses VALUES ('queued'), ('failed');
         ALTER TABLE environment_deployments ADD CONSTRAINT alpha_receipt_gate FOREIGN KEY(status)
         REFERENCES statuses(status) DEFERRABLE INITIALLY DEFERRED;",
    )
    .execute(pool)
    .await
    .unwrap();
    test.synced(MERGE_A).await;
    let original: Uuid = sqlx::query_scalar(
        "SELECT deployment_id FROM environment_dispatch_claims WHERE environment_id=$1",
    )
    .bind(test.env)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO statuses VALUES ('building')")
        .execute(pool)
        .await
        .unwrap();
    let report = reconcile_environment_deployments_once(&test.app.state)
        .await
        .unwrap();
    assert_eq!(report.alpha_deployments_dispatched, 0);
    let rows: Vec<(String, String, Uuid)> = sqlx::query_as(
        "SELECT d.status,d.error,c.deployment_id FROM environment_deployments d
         JOIN environment_dispatch_claims c USING (environment_id, idempotency_key)
         WHERE d.environment_id=$1 AND d.commit_sha=$2",
    )
    .bind(test.env)
    .bind(MERGE_A)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![(
            "failed".into(),
            "provider_dispatch_outcome_unknown".into(),
            original
        )]
    );
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_events WHERE project_id=$1
         AND action IN ('environment.alpha_auto_deploy_triggered','environment.alpha_auto_deploy_failed')",
    ).bind(test.project).fetch_all(pool).await.unwrap();
    assert_eq!(actions, ["environment.alpha_auto_deploy_failed"]);
    assert_eq!(
        reconcile_environment_deployments_once(&test.app.state)
            .await
            .unwrap()
            .alpha_deployments_dispatched,
        0
    );
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id=$1",
    )
    .bind(test.env)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending, 0);
}

#[tokio::test]
async fn previous_terminal_state_must_commit_before_releasing_the_next_checkout() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_terminal_commit").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    test.staged().await;
    sqlx::raw_sql(
        "CREATE TABLE unfinished(status text PRIMARY KEY);
         INSERT INTO unfinished VALUES ('building'), ('queued'), ('deploying');
         ALTER TABLE environment_deployments ADD CONSTRAINT alpha_finish_gate FOREIGN KEY(status)
         REFERENCES unfinished(status) DEFERRABLE INITIALLY DEFERRED;",
    )
    .execute(&test.app.pool)
    .await
    .unwrap();
    let failed = test.refresh(MERGE_A).await;
    assert!(
        failed.status.is_server_error() || failed.status == StatusCode::CONFLICT,
        "{}",
        failed.text
    );
    test.check(&[MERGE_A], &[MERGE_B]).await;
    sqlx::query("INSERT INTO unfinished VALUES ('succeeded')")
        .execute(&test.app.pool)
        .await
        .unwrap();
    assert_eq!(test.refresh(MERGE_A).await.body["status"], "succeeded");
    test.check(&[MERGE_A, MERGE_B], &[]).await;
}

#[tokio::test]
async fn archiving_a_project_suspends_pending_automatic_deployments() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_archive").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    test.staged().await;
    sqlx::query("UPDATE projects SET status='archived',archived_at=now() WHERE id=$1 RETURNING id")
        .bind(test.project)
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
    let report = reconcile_environment_deployments_once(&test.app.state)
        .await
        .unwrap();
    assert_eq!(report.alpha_deployments_dispatched, 0);
    test.check(&[MERGE_A], &[MERGE_B]).await;
    sqlx::query("UPDATE projects SET status='active',archived_at=NULL WHERE id=$1 RETURNING id")
        .bind(test.project)
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
    reconcile_environment_deployments_once(&test.app.state)
        .await
        .unwrap();
    test.check(&[MERGE_A, MERGE_B], &[]).await;
}

#[tokio::test]
async fn preview_only_holds_pending_deployments_including_the_terminal_wakeup() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_preview_only").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    test.staged().await;
    let pool = &test.app.pool;
    sqlx::query("INSERT INTO project_loops(project_id,only_generation_job_id,generation_attempts_used)
        VALUES ($1,$2,0) ON CONFLICT(project_id) DO UPDATE SET only_generation_job_id=$2,generation_attempts_used=0")
        .bind(test.project).bind(Uuid::now_v7()).execute(pool).await.unwrap();
    assert_eq!(test.refresh(MERGE_A).await.body["status"], "succeeded");
    test.check(&[MERGE_A], &[MERGE_B]).await;
    let sweep = || reconcile_environment_deployments_once(&test.app.state);
    assert_eq!(sweep().await.unwrap().alpha_deployments_dispatched, 0);
    test.check(&[MERGE_A], &[MERGE_B]).await;
    sqlx::query("UPDATE project_loops SET only_generation_job_id=NULL,generation_attempts_used=NULL WHERE project_id=$1")
        .bind(test.project).execute(pool).await.unwrap();
    let mut choosing = pool.begin().await.unwrap();
    sqlx::query("SELECT project_id FROM project_loops WHERE project_id=$1 FOR UPDATE")
        .bind(test.project)
        .fetch_one(choosing.as_mut())
        .await
        .unwrap();
    assert_eq!(sweep().await.unwrap().alpha_deployments_dispatched, 0);
    test.check(&[MERGE_A], &[MERGE_B]).await;
    choosing.rollback().await.unwrap();
    assert_eq!(sweep().await.unwrap().alpha_deployments_dispatched, 1);
    test.check(&[MERGE_A, MERGE_B], &[]).await;
}

#[tokio::test]
async fn changing_the_project_remote_never_sends_a_deferred_checkout_to_a_new_repository() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_remote").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    test.staged().await;
    set_repository_url(
        &test.app.pool,
        test.project,
        Some("ssh://git@git.example.invalid:2222/org/other.git"),
    )
    .await;
    let report = reconcile_environment_deployments_once(&test.app.state)
        .await
        .unwrap();
    assert_eq!(report.alpha_deployments_dispatched, 0);
    test.check(&[MERGE_A], &[]).await;
}

#[tokio::test]
async fn changing_both_remote_copies_cannot_replace_the_checkout_receipt() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_substitute_repository").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let task = test.staged().await;
    let other = "ssh://git@git.example.invalid:2222/org/replaced.git";
    set_repository_url(&test.app.pool, test.project, Some(other)).await;
    sqlx::query(
        "UPDATE checkout_sync_jobs SET source_repository_url=$2 WHERE task_id=$1 RETURNING id",
    )
    .bind(task)
    .bind(other)
    .fetch_one(&test.app.pool)
    .await
    .unwrap();
    let report = reconcile_environment_deployments_once(&test.app.state)
        .await
        .unwrap();
    assert_eq!(report.alpha_deployments_dispatched, 0);
    test.check(&[MERGE_A], &[]).await;
}

#[tokio::test]
async fn checkout_claim_requires_the_repository_from_the_original_request() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_claim_url").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    let job = test.enqueue(MERGE_A).await;
    let other = "ssh://git@git.example.invalid:2222/org/not-approved.git";
    set_repository_url(pool, test.project, Some(other)).await;
    sqlx::query("UPDATE checkout_sync_jobs SET source_repository_url=$2 WHERE id=$1 RETURNING id")
        .bind(job)
        .bind(other)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(test.claim().await.status, StatusCode::NO_CONTENT);
    let saved: (String, i32, bool, String) = sqlx::query_as(
        "SELECT status,attempt,lease_id IS NULL,last_error_code FROM checkout_sync_jobs WHERE id=$1",
    )
    .bind(job)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        saved,
        (
            "needs_attention".into(),
            0,
            true,
            "sync_target_changed".into()
        )
    );
    test.check(&[], &[]).await;
}

#[tokio::test]
async fn checkout_claim_rejects_a_rewritten_target_before_granting_a_lease() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_claim_rewrite").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    for (commit, change) in [
        (
            MERGE_A,
            "UPDATE checkout_sync_jobs SET target_branch='other' WHERE id=$1 RETURNING id",
        ),
        (
            MERGE_B,
            "UPDATE checkout_sync_jobs SET merge_commit=repeat('c',40),target_commit=repeat('c',40) WHERE id=$1 RETURNING id",
        ),
        (
            MERGE_C,
            "UPDATE checkout_sync_jobs SET idempotency_key='unrelated' WHERE id=$1 RETURNING id",
        ),
    ] {
        let job = test.enqueue(commit).await;
        sqlx::query(change)
            .bind(job)
            .fetch_one(&test.app.pool)
            .await
            .unwrap();
        assert_eq!(test.claim().await.status, StatusCode::NO_CONTENT);
        let saved: (String, i32, bool, String) = sqlx::query_as(
            "SELECT status,attempt,lease_id IS NULL,last_error_code FROM checkout_sync_jobs WHERE id=$1",
        )
        .bind(job)
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
        assert_eq!(
            saved,
            (
                "needs_attention".into(),
                0,
                true,
                "sync_target_changed".into()
            )
        );
    }
    test.check(&[], &[]).await;
}

async fn legacy_request(test: &Alpha) -> Uuid {
    let pool = &test.app.pool;
    // Generate the pre-0090 audit shape on INSERT, preserving append-only history.
    sqlx::raw_sql(
        "CREATE FUNCTION legacy_request() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           SELECT jsonb_object_agg(key,value) INTO NEW.metadata
           FROM jsonb_each(NEW.metadata) WHERE key IN ('job_id','project_id','task_id','run_id',
               'target_branch','target_commit','status','attempt','remote_ref','remote_head',
               'error_code','error_message');
           RETURN NEW;
         END; $$;
         CREATE TRIGGER legacy_request BEFORE INSERT ON audit_events
         FOR EACH ROW WHEN (NEW.action='checkout.sync_requested') EXECUTE FUNCTION legacy_request();",
    )
    .execute(pool)
    .await
    .unwrap();
    let job = test.enqueue(MERGE_A).await;
    sqlx::query(
        "UPDATE checkout_sync_jobs SET source_repository_url=NULL WHERE id=$1 RETURNING id",
    )
    .bind(job)
    .fetch_one(pool)
    .await
    .unwrap();
    job
}

#[tokio::test]
async fn a_legacy_checkout_without_a_recorded_repository_needs_operator_review_before_push() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_legacy_remote").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    let job = legacy_request(&test).await;
    assert_eq!(test.claim().await.status, StatusCode::NO_CONTENT);
    let saved: (String, i32, String) =
        sqlx::query_as("SELECT status,attempt,last_error_code FROM checkout_sync_jobs WHERE id=$1")
            .bind(job)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        saved,
        ("needs_attention".into(), 0, "sync_target_changed".into())
    );
    test.check(&[], &[]).await;
}

#[tokio::test]
async fn historical_checkout_result_replays_without_claiming_or_deducing_a_repository() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_old_replay").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    let job = legacy_request(&test).await;
    let lease = Uuid::now_v7();
    let token = atrium_server::auth::generate_session_token().unwrap();
    let mut result = json!({
        "status":"succeeded","remote_ref":"refs/heads/dev","remote_head":MERGE_A,"error_code":null,
    });
    result["fingerprint"] = result.clone();
    result["classification"] = Value::Null;
    result["retryable"] = json!(false);
    result["error_message"] = Value::Null;
    sqlx::query(
        "UPDATE checkout_sync_jobs SET worker_id=$2,lease_id=$3,lease_token_hash=$4,attempt=1,
         status='succeeded',remote_head=target_commit,remote_ref='refs/heads/dev',
         result=$5, claimed_at=now(),started_at=now(),finished_at=now() WHERE id=$1 RETURNING id",
    )
    .bind(job)
    .bind(test.worker)
    .bind(lease)
    .bind(atrium_server::auth::hash_secret(&token))
    .bind(result)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO audit_events (id,actor_type,actor_id,project_id,action,target_type,target_id,metadata)
         SELECT $2,'worker',$3,project_id,'checkout.sync_completed',target_type,target_id,
            metadata || jsonb_build_object('status','succeeded','attempt',1,
                'remote_ref','refs/heads/dev','remote_head',metadata->>'target_commit')
         FROM audit_events WHERE target_id=$1 AND action='checkout.sync_requested' RETURNING seq",
    ).bind(job).bind(Uuid::now_v7()).bind(test.worker).fetch_one(pool).await.unwrap();
    let body = json!({
        "worker_id":test.worker, "lease_id":lease, "lease_token":token, "status":"succeeded",
        "remote_head":MERGE_A, "remote_ref":"refs/heads/dev"
    });
    let replay = test.result(job, &body).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["job"]["remote_head"], MERGE_A);
    let unchanged: bool = sqlx::query_scalar(
        "SELECT source_repository_url IS NULL AND attempt=1 AND
            (SELECT count(*) FROM audit_events WHERE target_id=$1)=2
         FROM checkout_sync_jobs WHERE id=$1",
    )
    .bind(job)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(unchanged);
    sqlx::query(
        "UPDATE checkout_sync_jobs SET remote_head=repeat('b',40) WHERE id=$1 RETURNING id",
    )
    .bind(job)
    .fetch_one(pool)
    .await
    .unwrap();
    test.result(job, &body)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    test.check(&[], &[]).await;
}

#[tokio::test]
async fn checkout_receipts_preserve_an_omitted_ref_and_original_case_without_a_remote_url() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_wire_receipt").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let job = test.enqueue(MERGE_A).await;
    let claim = test.claim().await;
    assert_eq!(claim.status, StatusCode::OK);
    assert_eq!(claim.body["job"]["job_id"], job.to_string());
    let body = json!({
        "worker_id":test.worker, "lease_id":claim.body["job"]["lease_id"],
        "lease_token":claim.body["job"]["lease_token"], "status":"succeeded",
        "remote_head":MERGE_A.to_ascii_uppercase()
    });
    for replayed in [false, true] {
        let done = test.result(job, &body).await;
        assert_eq!(done.status, StatusCode::OK);
        assert_eq!(done.body["status"], "succeeded");
        assert_eq!(done.body["replayed"], replayed);
        assert_eq!(done.body["job"]["remote_head"], MERGE_A);
        assert_eq!(done.body["job"]["remote_ref"], "refs/heads/dev");
    }
    test.check(&[MERGE_A], &[]).await;
    let receipts: Vec<Value> = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE target_id=$1
           AND action IN ('checkout.sync_requested','checkout.sync_completed') ORDER BY seq",
    )
    .bind(job)
    .fetch_all(&test.app.pool)
    .await
    .unwrap();
    assert_eq!(receipts.len(), 2);
    for receipt in &receipts {
        assert_eq!(
            receipt["repository_sha256"],
            atrium_server::artifacts::sha256_hex(
                b"ssh://git@git.example.invalid:2222/org/repo.git"
            )
        );
        assert!(!receipt.to_string().contains("git.example.invalid"));
    }
    assert_eq!(
        receipts[1]["result_sha256"].as_str().map(str::len),
        Some(64)
    );
    assert_eq!(test.refresh(MERGE_A).await.body["status"], "succeeded");
}

#[tokio::test]
async fn a_mutated_checkout_result_cannot_be_replayed_as_a_different_worker_success() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_replay_result").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let job = test.enqueue(MERGE_A).await;
    let claim = test.claim().await;
    assert_eq!(claim.status, StatusCode::OK);
    let mut body = json!({
        "worker_id":test.worker, "lease_id":claim.body["job"]["lease_id"],
        "lease_token":claim.body["job"]["lease_token"], "status":"succeeded",
        "remote_head":MERGE_A, "remote_ref":"refs/heads/dev"
    });
    assert_eq!(test.result(job, &body).await.body["status"], "succeeded");
    test.check(&[MERGE_A], &[]).await;
    sqlx::query(
        "UPDATE checkout_sync_jobs SET result=jsonb_set(jsonb_set(result,'{remote_ref}','null'),
            '{fingerprint,remote_ref}', 'null') WHERE id=$1 RETURNING id",
    )
    .bind(job)
    .fetch_one(&test.app.pool)
    .await
    .unwrap();
    body.as_object_mut().unwrap().remove("remote_ref");
    test.result(job, &body)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        test.refresh(MERGE_A).await.body["error"],
        "deployment_evidence_mismatch"
    );
    test.check(&[MERGE_A], &[]).await;
}

#[tokio::test]
async fn checkout_retry_cannot_rewind_an_attempt_or_substitute_the_recorded_failure() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_claim_after_retry").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    let mut invalid = Vec::new();
    for (n, change) in [
        "UPDATE checkout_sync_jobs SET attempt=0 WHERE id=$1",
        "UPDATE checkout_sync_jobs SET max_attempts=max_attempts+1 WHERE id=$1",
        "UPDATE checkout_sync_jobs SET result=result-'error_code' WHERE id=$1",
        "UPDATE checkout_sync_jobs SET next_attempt_at=next_attempt_at-interval '15 seconds' WHERE id=$1",
    ].into_iter().enumerate() {
        let job = test.enqueue(&format!("{:040x}", n+1)).await;
        let claim = test.claim().await;
        assert_eq!(claim.status, StatusCode::OK);
        assert_eq!(claim.body["job"]["attempt"],1);
        let failed = test.result(job,&json!({
            "worker_id":test.worker, "lease_id":claim.body["job"]["lease_id"],
            "lease_token":claim.body["job"]["lease_token"], "status":"failed",
            "error_code":"network_timeout","retryable":true
        })).await;
        assert_eq!(failed.status,StatusCode::OK,"{}",failed.text);
        assert_eq!(failed.body["status"],"queued");
        assert_eq!(sqlx::query(change).bind(job).execute(pool).await.unwrap().rows_affected(),1);
        test.app.set_now(now()+time::Duration::minutes(i64::try_from(n+1).unwrap()));
        if test.claim().await.status != StatusCode::NO_CONTENT {
            invalid.push(change);
        }
    }
    assert!(invalid.is_empty(), "{invalid:?}");
    let held: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM checkout_sync_jobs WHERE project_id=$1
         AND status='needs_attention' AND lease_id IS NULL AND last_error_code='sync_target_changed'",
    ).bind(test.project).fetch_one(pool).await.unwrap();
    assert_eq!(held, 4);
    test.check(&[], &[]).await;
}

#[tokio::test]
async fn an_issued_lease_cannot_be_rolled_back_to_an_unclaimed_request() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_rewind").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let job = test.enqueue(MERGE_A).await;
    let claim = test.claim().await;
    assert_eq!(claim.status, StatusCode::OK);
    sqlx::query(
        "UPDATE checkout_sync_jobs SET status='queued',worker_id=NULL,lease_id=NULL,lease_token_hash=NULL,
         lease_expires_at=NULL,claimed_at=NULL,started_at=NULL,attempt=0 WHERE id=$1 RETURNING id",
    ).bind(job).fetch_one(&test.app.pool).await.unwrap();
    assert_eq!(test.claim().await.status, StatusCode::NO_CONTENT);
    let held: bool = sqlx::query_scalar(
        "SELECT status='needs_attention' AND lease_id IS NULL AND last_error_code='sync_target_changed'
         FROM checkout_sync_jobs WHERE id=$1",
    ).bind(job).fetch_one(&test.app.pool).await.unwrap();
    assert!(held);
    test.check(&[], &[]).await;
}

#[tokio::test]
async fn recovery_and_failure_reports_must_not_replace_a_changed_lease_with_a_fresh_retry() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_claim_recovery").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    let reconnect = async |minute| {
        let at = now() + time::Duration::minutes(minute);
        test.app.set_now(at);
        sqlx::query("UPDATE workers SET last_heartbeat_at=$2 WHERE id=$1 RETURNING id")
            .bind(test.worker)
            .bind(at)
            .fetch_one(pool)
            .await
            .unwrap();
    };
    for (commit, expire) in [(MERGE_A, false), (MERGE_B, true)] {
        let job = test.enqueue(commit).await;
        let claim = test.claim().await;
        assert_eq!(claim.status, StatusCode::OK);
        sqlx::query("UPDATE checkout_sync_jobs SET lease_expires_at=lease_expires_at + interval '10 seconds'
                     WHERE id=$1 RETURNING id").bind(job).fetch_one(pool).await.unwrap();
        if expire {
            reconnect(5).await;
            assert_eq!(test.claim().await.status, StatusCode::NO_CONTENT);
        } else {
            let response = test
                .result(
                    job,
                    &json!({
                        "worker_id":test.worker,"lease_id":claim.body["job"]["lease_id"],
                        "lease_token":claim.body["job"]["lease_token"],"status":"failed",
                        "error_code":"network_timeout","retryable":true
                    }),
                )
                .await;
            assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        }
    }
    let held: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM checkout_sync_jobs WHERE project_id=$1
         AND status='needs_attention' AND attempt=1 AND last_error_code='sync_target_changed'",
    )
    .bind(test.project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(held, 2);
    reconnect(10).await;
    assert_eq!(test.claim().await.status, StatusCode::NO_CONTENT);
    test.check(&[], &[]).await;
}

#[tokio::test]
async fn a_terminal_failure_replay_requires_the_original_worker_receipt() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_replay_failure").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let job = test.enqueue(MERGE_A).await;
    let claim = test.claim().await;
    assert_eq!(claim.status, StatusCode::OK);
    let body = json!({
        "worker_id":test.worker,"lease_id":claim.body["job"]["lease_id"],
        "lease_token":claim.body["job"]["lease_token"],"status":"failed","error_code":"remote_diverged"
    });
    for replay in [false, true] {
        let response = test.result(job, &body).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["replayed"], replay);
        assert_eq!(response.body["status"], "needs_attention");
    }
    sqlx::query(
        "UPDATE checkout_sync_jobs SET status='failed',
         result=jsonb_set(result,'{classification}','\"infrastructure\"') WHERE id=$1 RETURNING id",
    )
    .bind(job)
    .fetch_one(&test.app.pool)
    .await
    .unwrap();
    test.result(job, &body)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    test.check(&[], &[]).await;
}

#[tokio::test]
async fn changing_the_checkout_repository_while_the_worker_is_pushing_requires_review() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_result_remote").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    let job = test.enqueue(MERGE_A).await;
    let claim = test.claim().await;
    assert_eq!(claim.status, StatusCode::OK);
    let other = "ssh://git@git.example.invalid:2222/org/not-approved.git";
    set_repository_url(pool, test.project, Some(other)).await;
    sqlx::query("UPDATE checkout_sync_jobs SET source_repository_url=$2 WHERE id=$1 RETURNING id")
        .bind(job)
        .bind(other)
        .fetch_one(pool)
        .await
        .unwrap();
    let result = test
        .result(
            job,
            &json!({
                "worker_id":test.worker, "lease_id":claim.body["job"]["lease_id"],
                "lease_token":claim.body["job"]["lease_token"], "status":"succeeded",
                "remote_head":MERGE_A, "remote_ref":"refs/heads/dev"
            }),
        )
        .await;
    assert_eq!(result.status, StatusCode::OK);
    assert_eq!(result.body["status"], "needs_attention");
    assert_eq!(result.body["job"]["last_error_code"], "sync_target_changed");
    let proofs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE target_id=$1 AND action='checkout.sync_completed'",
    )
    .bind(job)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(proofs, 0);
    test.check(&[], &[]).await;
}

#[tokio::test]
async fn historical_design_and_audit_merges_never_reach_automatic_delivery() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_task_kind").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    for (kind, commit) in [("design_study", MERGE_A), ("audit", MERGE_B)] {
        let task = seed_done_task_with_merge(pool, test.project, kind, "done", Some(commit)).await;
        sqlx::query("UPDATE tasks SET kind=$2 WHERE id=$1 RETURNING id")
            .bind(task)
            .bind(kind)
            .fetch_one(pool)
            .await
            .unwrap();
        let response = complete_checkout_sync_via_http(
            &test.app,
            pool,
            test.owner,
            test.project,
            test.worker,
            &test.worker_headers,
            task,
            commit,
            None,
            "refs/heads/dev",
        )
        .await;
        assert_eq!(response.body["status"], "succeeded", "{}", response.text);
        test.check(&[], &[]).await;
    }
}

#[tokio::test]
async fn a_busy_alpha_destination_or_binding_defers_dispatch_and_poll_without_a_failure() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_busy_binding").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![fixture_response(
        json!({
            "id":601,"html_url":"https://git.example.invalid/org/repo/actions/runs/601"
        }),
    )]));
    let registry = EnvironmentProviderRegistry::with_fake_and_gitea(GiteaActionsProvider::new(
        Some(transport.clone()),
        Some(Arc::new(MapSecretResolver::new([(
            "secret://alpha/dispatch".to_owned(),
            "TEST_FIXTURE_VALUE".to_owned(),
        )]))),
    ));
    let test = Alpha::with_provider(
        &db,
        registry,
        json!({
            "provider":"gitea_actions","base_url":"https://git.example.invalid",
            "repository":"org/repo","workflow":"deploy.yml","secret_ref":"secret://alpha/dispatch"
        }),
    )
    .await;
    let binding = "SELECT id FROM environment_secret_bindings WHERE project_id=$1 FOR UPDATE";
    let destination = "SELECT id FROM environments WHERE project_id=$1 FOR UPDATE";
    let mut editing = test.app.pool.begin().await.unwrap();
    sqlx::query(binding)
        .bind(test.project)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let completed =
        tokio::time::timeout(std::time::Duration::from_secs(3), test.synced(MERGE_A)).await;
    editing.rollback().await.unwrap();
    completed.expect("checkout completion must leave the work in the FIFO");
    test.check(&[], &[MERGE_A]).await;
    let mut unexpected = Vec::new();
    for dispatched in [false, true] {
        let row = if dispatched {
            "SELECT id FROM environment_deployments WHERE project_id=$1 FOR UPDATE"
        } else {
            "SELECT id FROM environment_pending_alpha_deployments WHERE project_id=$1 FOR UPDATE"
        };
        for sql in [binding, row, destination] {
            let mut gate = test.app.pool.begin().await.unwrap();
            sqlx::query(sql)
                .bind(test.project)
                .fetch_one(gate.as_mut())
                .await
                .unwrap();
            let sweep = tokio::time::timeout(
                std::time::Duration::from_secs(3),
                reconcile_environment_deployments_once(&test.app.state),
            )
            .await;
            gate.rollback().await.unwrap();
            if !matches!(sweep,Ok(Ok(ref r)) if r.failed_environments==0 && r.transient_failures==0
                && r.polled_deployments==0 && r.alpha_deployments_dispatched==0)
            {
                unexpected.push((dispatched, sql));
            }
            assert_eq!(transport.request_count(), usize::from(dispatched));
            if dispatched {
                test.check(&[MERGE_A], &[]).await;
            } else {
                test.check(&[], &[MERGE_A]).await;
            }
        }
        if !dispatched {
            let report = reconcile_environment_deployments_once(&test.app.state)
                .await
                .unwrap();
            assert_eq!(report.alpha_deployments_dispatched, 1);
            assert_eq!(transport.request_count(), 1);
        }
    }
    let failures: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id=$1 AND action IN
         ('environment.alpha_auto_deploy_failed','environment.alpha_auto_deploy_discarded')",
    )
    .bind(test.project)
    .fetch_one(&test.app.pool)
    .await
    .unwrap();
    assert_eq!(failures, 0);
    assert!(
        unexpected.is_empty(),
        "busy evidence stalled the sweep or counted as failure: {unexpected:?}"
    );
}

#[tokio::test]
async fn duplicate_checkout_wakes_the_original_pending_alpha_and_rechecks_its_review() {
    for rejected in [false, true] {
        let Some(db) = migrated_test_db_or_skip("env_alpha_duplicate_wakeup").await else {
            return;
        };
        let test = Alpha::new(&db).await;
        let pool = &test.app.pool;
        let job = test.enqueue(MERGE_A).await;
        let claim = test.claim().await;
        assert_eq!(claim.status, StatusCode::OK);

        // Force the first post-commit wakeup to miss its lock. Both checkouts
        // can still commit, just as when the second one holds the environment.
        let mut gate = pool.begin().await.unwrap();
        sqlx::query("SELECT project_id FROM project_loops WHERE project_id=$1 FOR UPDATE")
            .bind(test.project)
            .fetch_one(gate.as_mut())
            .await
            .unwrap();
        let result = test
            .result(
                job,
                &json!({
                    "worker_id":test.worker, "lease_id":claim.body["job"]["lease_id"],
                    "lease_token":claim.body["job"]["lease_token"], "status":"succeeded",
                    "remote_head":MERGE_A
                }),
            )
            .await;
        assert_eq!(result.status, StatusCode::OK);
        assert_eq!(result.body["status"], "succeeded");
        test.check(&[], &[MERGE_A]).await;
        let original: Uuid = sqlx::query_scalar(
            "SELECT task_id FROM environment_pending_alpha_deployments
             WHERE environment_id=$1 AND snapshot->>'checkout_sync_job_id'=$2",
        )
        .bind(test.env)
        .bind(job.to_string())
        .fetch_one(pool)
        .await
        .unwrap();
        gate.rollback().await.unwrap();
        if rejected {
            sqlx::query(
                "UPDATE review_decisions SET verdict='reject' WHERE task_id=$1 RETURNING id",
            )
            .bind(original)
            .fetch_one(pool)
            .await
            .unwrap();
        }

        assert_ne!(test.synced(MERGE_A).await, original);
        let dispatched = if rejected { vec![] } else { vec![MERGE_A] };
        test.check(&dispatched, &[]).await;
        let tasks: Vec<Uuid> = sqlx::query_scalar(
            "SELECT task_id FROM environment_deployments WHERE environment_id=$1",
        )
        .bind(test.env)
        .fetch_all(pool)
        .await
        .unwrap();
        assert_eq!(tasks, if rejected { vec![] } else { vec![original] });
        let actions: Vec<String> = sqlx::query_scalar(
            "SELECT action FROM audit_events WHERE project_id=$1
             AND action LIKE 'environment.alpha_auto_deploy_%' ORDER BY seq",
        )
        .bind(test.project)
        .fetch_all(pool)
        .await
        .unwrap();
        let outcome = if rejected {
            "environment.alpha_auto_deploy_discarded"
        } else {
            "environment.alpha_auto_deploy_triggered"
        };
        assert_eq!(actions, ["environment.alpha_auto_deploy_queued", outcome]);
        let sweep = reconcile_environment_deployments_once(&test.app.state)
            .await
            .unwrap();
        assert_eq!(sweep.alpha_deployments_dispatched, 0);
        test.check(&dispatched, &[]).await;
    }
}

#[tokio::test]
async fn uncommitted_review_change_defers_the_first_dispatch_until_reconciliation() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_busy_first").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    let task = seed_done_task_with_merge(pool, test.project, "A", "done", Some(MERGE_A)).await;
    let mut editing = pool.begin().await.unwrap();
    sqlx::query("UPDATE review_decisions SET verdict='reject' WHERE task_id=$1 RETURNING id")
        .bind(task)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let completed = complete_checkout_sync_via_http(
        &test.app,
        pool,
        test.owner,
        test.project,
        test.worker,
        &test.worker_headers,
        task,
        MERGE_A,
        None,
        "refs/heads/dev",
    )
    .await;
    assert_eq!(completed.body["status"], "succeeded", "{}", completed.text);
    test.check(&[], &[MERGE_A]).await;
    editing.rollback().await.unwrap();
    let report = reconcile_environment_deployments_once(&test.app.state)
        .await
        .unwrap();
    assert_eq!(report.alpha_deployments_dispatched, 1);
    test.check(&[MERGE_A], &[]).await;
}

#[tokio::test]
async fn pending_first_checkout_is_visible_and_cannot_be_deleted_or_overtaken() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_waiting").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    let task = seed_done_task_with_merge(pool, test.project, "A", "done", Some(MERGE_A)).await;
    let mut editing = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM review_decisions WHERE task_id=$1 FOR UPDATE")
        .bind(task)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let completed = complete_checkout_sync_via_http(
        &test.app,
        pool,
        test.owner,
        test.project,
        test.worker,
        &test.worker_headers,
        task,
        MERGE_A,
        None,
        "refs/heads/dev",
    )
    .await;
    assert_eq!(completed.body["status"], "succeeded", "{}", completed.text);
    test.check(&[], &[MERGE_A]).await;
    let path = test.path();
    let before = send(&test.app, Method::GET, &path, test.headers.clone(), None).await;
    assert_eq!(before.body["last_deployment"], Value::Null);
    assert_eq!(before.body["current_deployment_id"], Value::Null);
    let trigger = send_json(
        &test.app,
        Method::POST,
        &format!("{path}/deployments"),
        test.headers.clone(),
        Some(&json!({"source_type":"commit","commit_sha":MERGE_B,"expected_revision":1})),
    )
    .await;
    let deleted = send(
        &test.app,
        Method::DELETE,
        &format!("{path}?expected_revision=1"),
        test.headers.clone(),
        None,
    )
    .await;
    assert_eq!(trigger.status, StatusCode::CONFLICT, "{}", trigger.text);
    assert_eq!(deleted.status, StatusCode::CONFLICT, "{}", deleted.text);
    assert_eq!(before.body["pending_alpha"], true, "{}", before.text);
    test.check(&[], &[MERGE_A]).await;
    editing.rollback().await.unwrap();
    reconcile_environment_deployments_once(&test.app.state)
        .await
        .unwrap();
    let after = send(&test.app, Method::GET, &path, test.headers.clone(), None).await;
    assert_eq!(after.body["pending_alpha"], false, "{}", after.text);
    assert_eq!(after.body["last_deployment"]["commit_sha"], MERGE_A);
    test.check(&[MERGE_A], &[]).await;
}

#[tokio::test]
async fn deleting_an_environment_never_cascades_through_a_waiting_checkout() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_delete_pending").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    let task = seed_done_task_with_merge(pool, test.project, "A", "done", Some(MERGE_A)).await;
    let mut editing = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM review_decisions WHERE task_id=$1 FOR UPDATE")
        .bind(task)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let response = complete_checkout_sync_via_http(
        &test.app,
        pool,
        test.owner,
        test.project,
        test.worker,
        &test.worker_headers,
        task,
        MERGE_A,
        None,
        "refs/heads/dev",
    )
    .await;
    assert_eq!(response.body["status"], "succeeded");
    test.check(&[], &[MERGE_A]).await;
    let path = test.path();
    let deleted = send(
        &test.app,
        Method::DELETE,
        &format!("{path}?expected_revision=1"),
        test.headers.clone(),
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::CONFLICT, "{}", deleted.text);
    test.check(&[], &[MERGE_A]).await;
    editing.rollback().await.unwrap();
}

#[tokio::test]
async fn rejection_while_sync_waits_for_the_environment_prevents_dispatch() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_racing_review").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    let mut gate = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM environments WHERE id=$1 FOR UPDATE")
        .bind(test.env)
        .fetch_one(gate.as_mut())
        .await
        .unwrap();
    let action = test.synced(MERGE_A);
    tokio::pin!(action);
    tokio::select! {
        _=&mut action => panic!("checkout skipped the environment lock"),
        ()=wait_for_row_waiter(&mut gate, "checkout sync waiting to deploy") => {}
    }
    sqlx::query("UPDATE review_decisions SET verdict='reject' RETURNING id")
        .fetch_one(gate.as_mut())
        .await
        .unwrap();
    gate.commit().await.unwrap();
    action.await;
    test.check(&[], &[]).await;
}

async fn invalid_pending(change: &'static str) {
    let Some(db) = migrated_test_db_or_skip("env_alpha_source").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let task = test.staged().await;
    sqlx::query(change)
        .bind(task)
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
    test.synced(MERGE_C).await;
    let response = test.refresh(MERGE_A).await;
    assert_eq!(response.body["status"], "succeeded", "{}", response.text);
    test.check(&[MERGE_A, MERGE_C], &[]).await;
    let discarded: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE target_id=$1
         AND action='environment.alpha_auto_deploy_discarded'
         AND metadata->>'commit_sha'=$2 AND metadata->>'reason'='checkout_evidence_mismatch'",
    )
    .bind(test.env)
    .bind(MERGE_B)
    .fetch_one(&test.app.pool)
    .await
    .unwrap();
    assert_eq!(discarded, 1);
}

#[tokio::test]
async fn direct_delivery_requires_a_unique_worker_receipt_for_the_push_phase() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_bad_completion").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let pool = &test.app.pool;
    sqlx::raw_sql(
        "CREATE FUNCTION wrong_completion() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           IF NEW.metadata->>'target_commit'=repeat('a',40) THEN
             NEW.metadata := NEW.metadata || '{\"sync_phase\":\"verify_merge\"}'::jsonb;
           ELSIF NEW.metadata->>'target_commit'=repeat('b',40) THEN
             NEW.actor_type := 'system';
           ELSE
             NEW.metadata := NEW.metadata - 'result_sha256';
           END IF;
           RETURN NEW;
         END; $$;
         CREATE TRIGGER wrong_completion BEFORE INSERT ON audit_events
         FOR EACH ROW WHEN (NEW.action='checkout.sync_completed') EXECUTE FUNCTION wrong_completion();",
    ).execute(pool).await.unwrap();
    for commit in [MERGE_A, MERGE_B, MERGE_C] {
        test.synced(commit).await;
        test.check(&[], &[]).await;
    }
    let discarded: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE target_id=$1
           AND action='environment.alpha_auto_deploy_discarded'
           AND metadata->>'reason'='checkout_evidence_mismatch'",
    )
    .bind(test.env)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(discarded, 3);
}

#[tokio::test]
async fn deferred_checkout_must_still_be_confirmed() {
    invalid_pending(
        "UPDATE checkout_sync_jobs SET status='needs_attention' WHERE task_id=$1 RETURNING id",
    )
    .await;
}

#[tokio::test]
async fn deferred_checkout_cannot_change_remote_head() {
    invalid_pending(
        "UPDATE checkout_sync_jobs SET remote_head=repeat('d',40) WHERE task_id=$1 RETURNING id",
    )
    .await;
}

#[tokio::test]
async fn deferred_checkout_must_keep_the_worker_result_identity_used_for_replay() {
    invalid_pending(
        "UPDATE checkout_sync_jobs SET result=jsonb_set(result, '{fingerprint,remote_head}',to_jsonb(repeat('e',40)))
         WHERE task_id=$1 RETURNING id",
    ).await;
}

#[tokio::test]
async fn replacing_both_result_copies_with_a_different_wire_identity_invalidates_the_checkout() {
    invalid_pending(
        "UPDATE checkout_sync_jobs SET result=jsonb_set(jsonb_set(result,'{remote_ref}', 'null'),
            '{fingerprint,remote_ref}', 'null') WHERE task_id=$1 RETURNING id",
    )
    .await;
}

#[tokio::test]
async fn erasing_a_present_worker_does_not_remove_the_checkout_actor_requirement() {
    invalid_pending("UPDATE checkout_sync_jobs SET worker_id=NULL WHERE task_id=$1 RETURNING id")
        .await;
}

#[tokio::test]
async fn removing_the_disposable_worker_preserves_its_audited_checkout() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_past_worker").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    // The usual events.worker_id reference prevents deleting a worker. Seed
    // history with only its immutable actor identity, leaving the optional
    // event link unset at INSERT so the actual job FK can apply SET NULL.
    sqlx::raw_sql(
        "CREATE FUNCTION unlinked_event() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           NEW.worker_id := NULL;
           RETURN NEW;
         END; $$;
         CREATE TRIGGER unlinked_event BEFORE INSERT ON events
         FOR EACH ROW WHEN (NEW.type='checkout.sync_completed') EXECUTE FUNCTION unlinked_event();",
    )
    .execute(&test.app.pool)
    .await
    .unwrap();
    test.staged().await;
    sqlx::query("DELETE FROM workers WHERE id=$1 RETURNING id")
        .bind(test.worker)
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
    let proofs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM checkout_sync_jobs j JOIN audit_events a ON a.target_id=j.id
         WHERE j.worker_id IS NULL AND j.project_id=$1 AND a.action='checkout.sync_completed'
           AND a.actor_type='worker' AND a.actor_id=$2",
    )
    .bind(test.project)
    .bind(test.worker)
    .fetch_one(&test.app.pool)
    .await
    .unwrap();
    assert_eq!(proofs, 2);
    assert_eq!(test.refresh(MERGE_A).await.body["status"], "succeeded");
    test.check(&[MERGE_A, MERGE_B], &[]).await;
    assert_eq!(test.refresh(MERGE_B).await.body["status"], "succeeded");
}

#[tokio::test]
async fn deferred_checkout_is_bound_to_the_worker_that_completed_it() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_worker").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let task = test.staged().await;
    let other = seed_worker(&test.app.pool, "unrelated-worker").await;
    sqlx::query("UPDATE checkout_sync_jobs SET worker_id=$2 WHERE task_id=$1 RETURNING id")
        .bind(task)
        .bind(other)
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
    assert_eq!(test.refresh(MERGE_A).await.body["status"], "succeeded");
    test.check(&[MERGE_A], &[]).await;
}

#[tokio::test]
async fn deferred_checkout_requires_its_original_dispatch_key() {
    invalid_pending(
        "UPDATE environment_pending_alpha_deployments SET idempotency_key='other'
                     WHERE task_id=$1 RETURNING id",
    )
    .await;
}

#[tokio::test]
async fn deferred_checkout_rejects_a_contradictory_snapshot() {
    invalid_pending("UPDATE environment_pending_alpha_deployments
                     SET snapshot=snapshot || '{\"checkout_sync_confirmed\":false,\"synchronized_ref\":\"refs/heads/other\"}'::jsonb
                     WHERE task_id=$1 RETURNING id").await;
}

#[tokio::test]
async fn deferred_checkout_cannot_substitute_an_unsynced_reviewed_commit() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_substitution").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let task = test.staged().await;
    let other = seed_done_task_with_merge(
        &test.app.pool,
        test.project,
        "Unsynced",
        "done",
        Some(MERGE_C),
    )
    .await;
    let key = deployment_idempotency_key(
        &test.env.to_string(),
        CoreDeploymentSourceType::Commit,
        MERGE_C,
        None,
    );
    sqlx::query(
        "UPDATE environment_pending_alpha_deployments p
         SET task_id=$2, commit_sha=$3, idempotency_key=$4, snapshot=p.snapshot ||
             jsonb_build_object('task_id',$2::uuid,'run_id',r.id,'commit_sha',$3::text)
         FROM runs r WHERE p.task_id=$1 AND r.task_id=$2 RETURNING p.id",
    )
    .bind(task)
    .bind(other)
    .bind(MERGE_C)
    .bind(key)
    .fetch_one(&test.app.pool)
    .await
    .unwrap();
    assert_eq!(test.refresh(MERGE_A).await.body["status"], "succeeded");
    test.check(&[MERGE_A], &[]).await;
}

#[tokio::test]
async fn busy_review_preserves_the_pending_fifo_across_refresh_and_another_sync() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_busy").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let task = test.staged().await;
    let mut editing = test.app.pool.begin().await.unwrap();
    sqlx::query("UPDATE review_decisions SET verdict='reject' WHERE task_id=$1 RETURNING id")
        .bind(task)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let response = test.refresh(MERGE_A).await;
    assert_eq!(response.body["status"], "succeeded", "{}", response.text);
    test.check(&[MERGE_A], &[MERGE_B]).await;
    test.synced(MERGE_C).await;
    test.check(&[MERGE_A], &[MERGE_B, MERGE_C]).await;
    editing.rollback().await.unwrap();
    let report = reconcile_environment_deployments_once(&test.app.state)
        .await
        .unwrap();
    assert_eq!(report.alpha_deployments_dispatched, 1);
    test.check(&[MERGE_A, MERGE_B], &[MERGE_C]).await;
    assert_eq!(test.refresh(MERGE_B).await.body["status"], "succeeded");
    test.check(&[MERGE_A, MERGE_B, MERGE_C], &[]).await;
}

#[tokio::test]
async fn reactivation_must_commit_before_deferred_work_can_reach_the_provider() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_enable_commit").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    test.staged().await;
    let path = test.path();
    let disabled = send_json(
        &test.app,
        Method::PATCH,
        &path,
        test.headers.clone(),
        Some(&json!({"status":"disabled","expected_revision":1})),
    )
    .await;
    assert_eq!(disabled.status, StatusCode::OK, "{}", disabled.text);
    assert_eq!(test.refresh(MERGE_A).await.body["status"], "succeeded");
    test.check(&[MERGE_A], &[MERGE_B]).await;
    // A real deferred FK violation aborts COMMIT after the last permission check.
    sqlx::raw_sql(
        "CREATE TABLE only_disabled(status text PRIMARY KEY);
         INSERT INTO only_disabled VALUES ('disabled');
         ALTER TABLE environments ADD CONSTRAINT alpha_enable_gate FOREIGN KEY(status)
         REFERENCES only_disabled(status) DEFERRABLE INITIALLY DEFERRED;",
    )
    .execute(&test.app.pool)
    .await
    .unwrap();
    let body = json!({"status":"active","expected_revision":3});
    let failed = send_json(
        &test.app,
        Method::PATCH,
        &path,
        test.headers.clone(),
        Some(&body),
    )
    .await;
    assert!(
        failed.status.is_server_error() || failed.status == StatusCode::CONFLICT,
        "{}",
        failed.text
    );
    test.check(&[MERGE_A], &[MERGE_B]).await;
    sqlx::query("INSERT INTO only_disabled VALUES ('active')")
        .execute(&test.app.pool)
        .await
        .unwrap();
    let enabled = send_json(
        &test.app,
        Method::PATCH,
        &path,
        test.headers.clone(),
        Some(&body),
    )
    .await;
    assert_eq!(enabled.status, StatusCode::OK, "{}", enabled.text);
    assert_eq!(enabled.body["revision"], 4);
    test.check(&[MERGE_A, MERGE_B], &[]).await;
}

async fn invalid_confirmation(change: &'static str) {
    let Some(db) = migrated_test_db_or_skip("env_alpha_confirmation").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let task = test.synced(MERGE_A).await;
    test.check(&[MERGE_A], &[]).await;
    sqlx::query(change)
        .bind(task)
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
    let reply = test.refresh(MERGE_A).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    assert_eq!(reply.body["status"], "failed");
    assert_eq!(reply.body["error"], "deployment_evidence_mismatch");
    let current: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id=$1")
            .bind(test.env)
            .fetch_one(&test.app.pool)
            .await
            .unwrap();
    assert_eq!(current, None);
}

#[tokio::test]
async fn a_provider_success_cannot_replace_the_checkout_confirmation() {
    invalid_confirmation(
        "UPDATE checkout_sync_jobs SET remote_ref='refs/heads/other' WHERE task_id=$1 RETURNING id",
    )
    .await;
}

#[tokio::test]
async fn a_provider_success_cannot_replace_the_review() {
    invalid_confirmation(
        "UPDATE review_decisions SET verdict='reject' WHERE task_id=$1 RETURNING id",
    )
    .await;
}

#[tokio::test]
async fn a_provider_success_cannot_replace_the_verified_run() {
    invalid_confirmation("UPDATE runs SET verify_exit_code=1 WHERE task_id=$1 RETURNING id").await;
}

#[tokio::test]
async fn a_provider_success_cannot_replace_the_original_repository_receipt() {
    invalid_confirmation(
        "UPDATE checkout_sync_jobs SET source_repository_url='ssh://git@git.example.invalid:2222/org/other.git'
         WHERE task_id=$1 RETURNING id",
    ).await;
}

#[tokio::test]
async fn manual_replay_of_an_automatic_checkout_still_requires_the_original_evidence() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_replay").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let task = test.synced(MERGE_A).await;
    let confirmed = test.refresh(MERGE_A).await;
    assert_eq!(confirmed.body["status"], "succeeded");
    let path = format!("{}/deployments", test.path());
    let body =
        json!({"task_id":task, "source_type":"commit","source_ref":"dev","commit_sha":MERGE_A});
    let replay = send_json(
        &test.app,
        Method::POST,
        &path,
        test.headers.clone(),
        Some(&body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["id"], confirmed.body["id"]);
    sqlx::query("UPDATE review_decisions SET verdict='reject' WHERE task_id=$1 RETURNING id")
        .bind(task)
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
    let stale = send_json(
        &test.app,
        Method::POST,
        &path,
        test.headers.clone(),
        Some(&body),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "conflict");
    test.check(&[MERGE_A], &[]).await;
}

#[tokio::test]
async fn queued_checkout_cannot_be_overtaken_by_rollback_after_releasing_the_previous_build() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_pending_rollback").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    test.synced(MERGE_A).await;
    let confirmed = test.refresh(MERGE_A).await;
    assert_eq!(confirmed.body["status"], "succeeded");
    test.synced(MERGE_B).await;
    let task = test.synced(MERGE_C).await;
    let mut editing = test.app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM review_decisions WHERE task_id=$1 FOR UPDATE")
        .bind(task)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    assert_eq!(test.refresh(MERGE_B).await.body["status"], "succeeded");
    test.check(&[MERGE_A, MERGE_B], &[MERGE_C]).await;
    let res = send_json(&test.app, Method::POST, &format!("{}/rollback", test.path()), test.headers.clone(),
        Some(&json!({"target_deployment_id": confirmed.body["id"], "reason":"Restore A","expected_revision":3}))).await;
    assert_eq!(res.status, StatusCode::CONFLICT, "{}", res.text);
    test.check(&[MERGE_A, MERGE_B], &[MERGE_C]).await;
    editing.rollback().await.unwrap();
    reconcile_environment_deployments_once(&test.app.state)
        .await
        .unwrap();
    test.check(&[MERGE_A, MERGE_B, MERGE_C], &[]).await;
}

#[tokio::test]
async fn a_lost_checkout_hides_the_live_version_and_blocks_its_rollback() {
    let Some(db) = migrated_test_db_or_skip("env_alpha_live").await else {
        return;
    };
    let test = Alpha::new(&db).await;
    let task = test.synced(MERGE_A).await;
    let confirmed = test.refresh(MERGE_A).await;
    assert_eq!(confirmed.body["status"], "succeeded");
    let path = test.path();
    let before = send(&test.app, Method::GET, &path, test.headers.clone(), None).await;
    assert_eq!(before.body["current_deployment_id"], confirmed.body["id"]);
    sqlx::query("DELETE FROM checkout_sync_jobs WHERE task_id=$1 RETURNING id")
        .bind(task)
        .fetch_one(&test.app.pool)
        .await
        .unwrap();
    let after = send(&test.app, Method::GET, &path, test.headers.clone(), None).await;
    assert_eq!(after.status, StatusCode::OK);
    assert_eq!(after.body["current_deployment_id"], Value::Null);
    assert_eq!(after.body["last_deployment"]["id"], confirmed.body["id"]);
    let summary = send(
        &test.app,
        Method::GET,
        &format!("/api/v1/tasks/{task}/deployments"),
        test.headers.clone(),
        None,
    )
    .await;
    assert_eq!(summary.body["deployed"], false);
    test.synced(MERGE_B).await;
    assert_eq!(test.refresh(MERGE_B).await.body["status"], "succeeded");
    let denied = send_json(&test.app, Method::POST, &format!("{path}/rollback"), test.headers.clone(),
        Some(&json!({"target_deployment_id": confirmed.body["id"], "reason":"Restore A","expected_revision":3}))).await;
    denied.assert_error(StatusCode::CONFLICT, "conflict");
    test.check(&[MERGE_A, MERGE_B], &[]).await;
}
