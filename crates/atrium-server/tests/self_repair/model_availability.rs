//! A selected repair must never switch models to make progress.
use super::*;

// Use the HTTP registration contract to supply a worker catalog. No model runtime
// is started for these claims; a missing model must be caught before a lease.
async fn catalog_worker(client: &WorkerClient, key: &str, models: &[&str]) -> WorkerId {
    client
        .register(&RegisterRequest {
            protocol_version: WORKER_PROTOCOL_VERSION,
            worker_id: None,
            worker_key: Some(key.to_owned()),
            name: key.to_owned(),
            version: worker_version().to_owned(),
            build_commit: build_commit(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            capabilities: WorkerCapabilities {
                hardware: None,
                labels: Vec::new(),
                disk: None,
                opencode_live: None,
                command_kinds: CommandKind::P2_KINDS.to_vec(),
                sandboxes: Vec::new(),
                toolchains: Vec::new(),
                renderers: Vec::new(),
                opencode: OpencodeCapability {
                    models: Some(models.iter().map(|m| (*m).to_owned()).collect()),
                    version: "test".to_owned(),
                },
                git: None,
                shell: None,
            },
            capacity: WorkerCapacity {
                build_capacity_slots: None,
                recommended_slots: None,
                slots: 1,
                labels: vec!["worker".to_owned()],
            },
        })
        .await
        .unwrap()
        .worker_id
}

#[tokio::test]
async fn self_repair_waits_for_both_models_without_spending_or_switching_tasks_until_deadline() {
    let Some(db) = migrated_test_db_or_skip("repair-catalog").await else {
        return;
    };
    let pool = db.pool();
    let app = TestApp::new(&db);
    let (owner, project, task, other) = scoped_repair(&app, "repair-catalog").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let client = WorkerClient::new(&fixture.config(&server.url)).unwrap();
    let supervisor = SupervisorService::new(pool.clone());
    let mut reservation = None;
    let key = format!("self-repair-{}", Uuid::now_v7());
    for (available, missing, reason) in [
        (
            S02_REVIEWER_MODEL,
            S02_AGENT_MODEL,
            "agent_model_not_offered",
        ),
        (
            S02_AGENT_MODEL,
            S02_REVIEWER_MODEL,
            "reviewer_model_not_offered",
        ),
    ] {
        let worker_id = catalog_worker(&client, &key, &[available, "other/expensive"]).await;
        let claim = ClaimRequest {
            worker_id,
            available_slots: 1,
            supported_kinds: CommandKind::P2_KINDS.to_vec(),
            wait_ms: 0,
        };
        for _ in 0..2 {
            supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
            assert!(client.claim(&claim).await.unwrap().is_none());
            let pauses: Vec<(String, String)> = sqlx::query_as(
                "SELECT reason,required_model FROM model_availability_pauses \
                 WHERE worker_id=$1 AND task_id=$2 AND status='active'",
            )
            .bind(worker_id.as_uuid())
            .bind(task)
            .fetch_all(pool)
            .await
            .unwrap();
            assert_eq!(pauses, [(reason.into(), missing.into())]);
            let held: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM budget_reservations WHERE project_id=$1 AND task_id=$2 \
                 AND run_id IS NULL AND status='active'",
            )
            .bind(project)
            .bind(task)
            .fetch_all(pool)
            .await
            .unwrap();
            assert_eq!(held.len(), 1);
            assert_eq!(*reservation.get_or_insert(held[0]), held[0]);
        }
    }
    supervisor
        .tick(OffsetDateTime::now_utc() + time::Duration::minutes(31))
        .await
        .unwrap();
    let stopped: (String, String, Uuid) = sqlx::query_as(
        "SELECT state,stop_reason,only_task_id FROM project_loops WHERE project_id=$1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(stopped, ("stopped".into(), "deadline".into(), task));
    for id in [task, other] {
        let state: (String, i32, i32, i64, i64, i64) = sqlx::query_as(
            "SELECT status,attempts_used,infra_attempts, \
             (SELECT count(*) FROM runs WHERE task_id=$1), \
             (SELECT count(*) FROM spend_ledger WHERE task_id=$1), \
             (SELECT count(*) FROM worker_commands WHERE task_id=$1 AND status='queued') \
             FROM tasks WHERE id=$1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(state, ("ready".into(), 0, 0, 0, 0, i64::from(id == task)));
    }
    drop(server);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn self_repair_missing_builder_at_runtime_stops_before_prompt_and_refunds_the_attempt() {
    Box::pin(runtime_model_missing(Missing::Builder)).await;
}

#[tokio::test]
async fn self_repair_missing_reviewer_at_runtime_keeps_only_the_builder_charge_and_never_merges() {
    Box::pin(runtime_model_missing(Missing::Reviewer)).await;
}

#[tokio::test]
async fn self_repair_missing_correction_model_retains_the_first_review_charge() {
    Box::pin(runtime_model_missing(Missing::Correction)).await;
}

#[tokio::test]
async fn self_repair_model_error_after_prompt_preserves_the_provider_charge() {
    Box::pin(runtime_model_missing(Missing::DuringReview)).await;
}

#[tokio::test]
async fn self_repair_started_reviewer_without_stats_stays_unknown() {
    Box::pin(runtime_model_missing(Missing::DuringReviewWithoutStats)).await;
}

enum Missing {
    Builder,
    Reviewer,
    Correction,
    DuringReview,
    DuringReviewWithoutStats,
}

async fn runtime_model_missing(scenario: Missing) {
    let Some(db) = migrated_test_db_or_skip("repair-runtime").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task, other) = scoped_repair(&app, "repair-runtime").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let mut scripts = Vec::new();
    let reviewer = !matches!(scenario, Missing::Builder);
    let mut expected_ledger = Vec::new();
    if reviewer {
        scripts.push(
            s02_agent_script("Prepared a change.")
                .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n")
                .with_usage(23, 7, 45),
        );
    }
    if matches!(
        scenario,
        Missing::Correction | Missing::DuringReview | Missing::DuringReviewWithoutStats
    ) {
        let mut first = s02_reviewer_script("Malformed decision").with_usage(11, 3, 5);
        if matches!(
            scenario,
            Missing::DuringReview | Missing::DuringReviewWithoutStats
        ) {
            first.stream_error = Some(OpenCodeError::model_unavailable(
                S02_REVIEWER_MODEL,
                "provider stopped responding after prompt",
            ));
        }
        if matches!(scenario, Missing::DuringReviewWithoutStats) {
            first = first.with_stats_error(OpenCodeError::model_unavailable(
                S02_REVIEWER_MODEL,
                "no counters available",
            ));
            expected_ledger.push(("reviewer_usage".to_owned(), 0, 0, 0, false, false));
        } else {
            expected_ledger.push(("reviewer_usage".to_owned(), 5, 11, 3, true, true));
        }
        scripts.push(first);
    }
    if reviewer {
        expected_ledger.push(("run_usage".to_owned(), 45, 23, 7, true, true));
    }
    scripts.push(
        FakeScript::success("Must never be prompted").with_available_models(["other/expensive"]),
    );
    let fake = Arc::new(FakeRuntime::with_scripts(scripts));
    let runtime = WorkerRuntime::new(
        fixture.config_with_lease_ttl(&server.url, "60000"),
        Arc::new(AtriumExecutor::with_runtime(fake.clone())),
    )
    .unwrap();
    assert!(runtime.capabilities().opencode.models.is_none());
    let stop = Cancellation::new();
    let shutdown = stop.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(shutdown).await });
    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    let supervisor = SupervisorService::new(pool.clone());
    supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
    let result = tokio::time::timeout(Duration::from_secs(45), async {
        loop {
            let status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id=$1")
                .bind(task)
                .fetch_one(pool)
                .await
                .unwrap();
            if matches!(status.as_str(), "done" | "blocked" | "cancelled" | "review") {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    stop.cancel(CommandCancelReason::Shutdown);
    tokio::time::timeout(Duration::from_secs(10), worker)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(result.unwrap(), "blocked");
    supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), expected_ledger.len());
    assert_eq!(recorded.prompts.len(), expected_ledger.len());
    if reviewer {
        assert_eq!(recorded.sessions[0].model.as_deref(), Some(S02_AGENT_MODEL));
    }
    if let Some(review) = recorded.sessions.get(1) {
        assert_eq!(review.model.as_deref(), Some(S02_REVIEWER_MODEL));
    }
    let expected = if reviewer {
        "reviewer_config_failed"
    } else {
        "configuration_failed"
    };
    let runs: Vec<(String, String, String, i32, i32, String)> = sqlx::query_as(
        "SELECT l.state,r.failure_reason,t.needs_attention_reason,t.attempts_used,t.infra_attempts,c.status \
         FROM tasks t JOIN project_loops l ON l.project_id=t.project_id AND l.only_task_id=t.id \
         JOIN runs r ON r.task_id=t.id JOIN worker_commands c ON c.run_id=r.id \
         WHERE t.id=$1 AND r.merge_commit IS NULL AND r.escalation_model IS NULL",
    ).bind(task).fetch_all(pool).await.unwrap();
    assert_eq!(
        runs,
        [(
            "paused".into(),
            expected.into(),
            expected.into(),
            0,
            0,
            "failed".into()
        )]
    );
    let saved: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM worker_commands WHERE project_id=$1), \
         (SELECT count(*) FROM budget_reservations WHERE project_id=$1 AND status='active'), \
         (SELECT count(*) FROM review_decisions WHERE task_id=$2), \
         (SELECT count(*) FROM tasks WHERE id=$3 AND status='ready' AND attempts_used=0)",
    )
    .bind(project)
    .bind(task)
    .bind(other)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(saved, (1, 0, 0, 1));
    assert_eq!(ledger_rows(pool, project).await, expected_ledger);
    drop(server);
    db.cleanup().await.unwrap();
}
