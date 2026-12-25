//! A previously rejected child already queued by the released supervisor.
use super::*;
use atrium_server::db::migrations::{MIGRATOR, run};
use sqlx::migrate::Migrator;
use support::db::empty_test_db_or_skip;

async fn released_queue(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid, Uuid) {
    let legacy = Migrator::with_migrations(
        MIGRATOR
            .iter()
            .filter(|m| m.version <= 45)
            .cloned()
            .collect(),
    );
    legacy.run(pool).await.unwrap();
    let owner = seed_account(pool, "manager@released.test", "member").await;
    let project = seed_project(pool, "released-queue", owner).await;
    add_membership(pool, project, owner, "manager", owner).await;
    sqlx::query("UPDATE project_loops SET state='paused', revision=103 WHERE project_id=$1")
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE projects SET review_policy='full_autonomy', verify_command='git ls-files --error-unmatch docs/tasks/theme-picker.md' WHERE id=$1")
        .bind(project).execute(pool).await.unwrap();
    for (role, model) in [
        ("programmer", S02_AGENT_MODEL),
        ("reviewer", S02_REVIEWER_MODEL),
    ] {
        sqlx::query("UPDATE roles SET model=$1 WHERE project_id=$2 AND key=$3")
            .bind(model)
            .bind(project)
            .bind(role)
            .execute(pool)
            .await
            .unwrap();
    }
    let team: Uuid =
        sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 ORDER BY id LIMIT 1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    let parent = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks(id,project_id,team_id,title,status,role_key,revision,attempts_used,max_attempts)
        VALUES ($1,$2,$3,'Settings','backlog','orchestrator',5,1,5)")
        .bind(parent).bind(project).bind(team).execute(pool).await.unwrap();
    let task = seed_task(pool, project, "Settings theme").await;
    sqlx::query(
        "UPDATE tasks SET role_key='programmer',parent_id=$1,team_id=$2,revision=21,
        attempts_used=5,max_attempts=10,queue_epoch=6,branch_name=$3 WHERE id=$4",
    )
    .bind(parent)
    .bind(team)
    .bind(format!("atrium/task-{task}"))
    .bind(task)
    .execute(pool)
    .await
    .unwrap();
    for attempt in 1..=5 {
        sqlx::query("INSERT INTO runs(id,task_id,attempt_number,status,failure_class,failure_reason,finished_at)
            VALUES($1,$2,$3,'failed','review_rejection','review_rejected',now())")
            .bind(Uuid::now_v7()).bind(task).bind(attempt).execute(pool).await.unwrap();
    }
    for n in 1..=23 {
        seed_task(pool, project, &format!("Other ready item {n}")).await;
    }
    // The old release queued ordinary commands before it had model-call reservations.
    // The released queue uses UUIDv7 command IDs. A PostgreSQL gen_random_uuid()
    // would be v4 and be rejected during deserialization by the real client.
    let command = Uuid::now_v7();
    let ready: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM tasks WHERE project_id=$1 AND status='ready'")
            .bind(project)
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(ready.len(), 24);
    for id in ready {
        sqlx::query(
            "INSERT INTO worker_commands(id,project_id,task_id,kind,idempotency_key,priority)
             SELECT $1,project_id,id,'run_task','run_task:'||id||':'||queue_epoch,$2
             FROM tasks WHERE id=$3",
        )
        .bind(if id == task { command } else { Uuid::now_v7() })
        .bind(if id == task { 0 } else { 100 })
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    }
    run(pool).await.unwrap();
    (owner, project, parent, task, command)
}

fn prepare(
    fixture: &WorkerFixture,
    project: Uuid,
    task: Uuid,
) -> (String, String, Vec<&'static str>) {
    let repo = fixture.repo_root.join(project.to_string());
    let git =
        |args: &[&str]| run_fixture_git(&repo, args, &fixture.root.join("h"), &fixture.tmp_root);
    let branch = format!("atrium/task-{task}");
    // Optional repeat of the exact reviewed history in a fresh local repository.
    // CI generates a small two-parent commit with the same oversized context.
    let evidence = if let Ok(path) = std::env::var("ATRIUM_TEST_THEME_BUNDLE") {
        assert!(Path::new(&path).is_absolute() && Path::new(&path).is_file());
        git(&[
            "fetch",
            "--no-tags",
            &path,
            "refs/heads/fix/theme-review-evidence",
        ]);
        git(&["branch", "-m", "fixture"]);
        git(&[
            "checkout",
            "-b",
            "dev",
            "abfbbe619ef571e3c1a40a4cd7529f4872c5078a",
        ]);
        git(&[
            "branch",
            &branch,
            "b12d33d1a46385045bfd920b2f349b45bed605a6",
        ]);
        vec![
            "exit 1",
            "435 passed",
            "54 passed",
            "useDialogContentLayer",
            "pointer-events-auto",
        ]
    } else {
        fs::create_dir_all(repo.join("docs/tasks")).unwrap();
        let context = "unchanged row ".repeat(3500);
        fs::write(repo.join("docs/PLAN.md"), format!("{context}\n")).unwrap();
        git(&["add", "docs/PLAN.md"]);
        git(&["commit", "-m", "Existing plan"]);
        git(&["checkout", "-b", &branch]);
        fs::write(
            repo.join("docs/PLAN.md"),
            format!("{context}\nReview theme\n"),
        )
        .unwrap();
        fs::write(
            repo.join("docs/tasks/theme-picker.md"),
            "Use the modal layer.\n",
        )
        .unwrap();
        fs::write(repo.join("theme.css"), ".menu { pointer-events: auto; }\n").unwrap();
        git(&["add", "docs", "theme.css"]);
        git(&["commit", "-m", "Prepare theme"]);
        git(&["checkout", "dev"]);
        git(&["commit", "--allow-empty", "-m", "Advance the base"]);
        git(&["checkout", &branch]);
        git(&["merge", "--no-edit", "dev"]);
        git(&["checkout", "dev"]);
        vec!["+Use the modal layer.", "+.menu { pointer-events: auto; }"]
    };
    let oid = |name: &str| {
        let out = fixture_git_output(
            &repo,
            &["rev-parse", "--verify", name],
            &fixture.root.join("h"),
            &fixture.tmp_root,
        );
        String::from_utf8(out).unwrap().trim().to_owned()
    };
    (oid("dev"), oid(&branch), evidence)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_upgrades_a_queued_child_and_requests_goal_acceptance_after_approved_merge()
{
    Box::pin(check_released_merge(false)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_existing_renews_only_the_expired_selection_after_approval() {
    Box::pin(check_released_merge(true)).await;
}

async fn check_released_merge(expire_during_review: bool) {
    let Some(db) = empty_test_db_or_skip("adopt-released").await else {
        return;
    };
    let pool = db.pool();
    let (owner, project, parent, task, command) = released_queue(pool).await;
    let app = TestApp::new(&db);
    let session = login(&app, "manager@released.test").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let fixture = WorkerFixture::new(project, &token);
    let (base, head, mut evidence) = prepare(&fixture, project, task);
    let supervisor = SupervisorService::new(pool.clone());
    supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
    let server = LiveServer::spawn(app.router.clone()).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let response = client
        .post(format!(
            "{}/api/v1/projects/{project}/loop/resume",
            server.url
        ))
        .headers(session.mutation_headers())
        .json(&json!({
            "expected_revision":103, "only_task_id":task,
            "deadline_at":p3_04_support::wire_timestamp_from_now(1800),
            "verify_existing":{"expected_revision":21,"commit_sha":head,"evidence_ref":"ticket:123"}
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "{}", response.text().await.unwrap());
    let reserved: (String,i64) = sqlx::query_as(
        "SELECT payload->>'verify_existing_sha',(SELECT count(*) FROM budget_reservations
         WHERE task_id=$2 AND status='active') FROM worker_commands WHERE id=$1 AND status='queued'"
    ).bind(command).bind(task).fetch_one(pool).await.unwrap();
    assert_eq!(reserved, (head.clone(), 1));
    let fake = Arc::new(FakeRuntime::new(
        s02_reviewer_script(approve_json()).with_usage(10, 4, 17),
    ));
    let runtime = WorkerRuntime::new(
        fixture.config_with_lease_ttl(&server.url, "60000"),
        Arc::new(AtriumExecutor::with_runtime(fake.clone())),
    )
    .unwrap();
    let stop = Cancellation::new();
    let shutdown = stop.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(shutdown).await });
    wait_status(pool, task, "review").await;
    let before: (Uuid, String, i32, String, String, i64) = sqlx::query_as(
        "SELECT r.id,t.status,r.attempt_number,r.base_commit,r.head_commit,
         (SELECT count(*) FROM worker_commands WHERE task_id=$1 AND kind='merge_run')
         FROM runs r JOIN tasks t ON t.id=$2 WHERE r.task_id=$1 AND r.status='waiting_for_approval'
         AND r.verify_exit_code=0",
    )
    .bind(task)
    .bind(parent)
    .fetch_one(pool)
    .await
    .unwrap();
    let run_id = before.0;
    assert_eq!(
        before,
        (run_id, "backlog".to_owned(), 6, base, head.clone(), 0)
    );
    let recorded = fake.recorded();
    assert_eq!(recorded.prompts.len(), 1);
    assert_eq!(
        recorded.sessions[0].model.as_deref(),
        Some(S02_REVIEWER_MODEL)
    );
    let prompt = &recorded.prompts[0];
    evidence.extend([
        "docs/tasks/theme-picker.md",
        "exit_code: Some(0)",
        "=== VERDICT CONTRACT ===",
    ]);
    for term in evidence {
        eprintln!(
            "Reviewer prompt: {term} at {:?}, {} bytes",
            prompt.find(term),
            prompt.len()
        );
        assert!(prompt.contains(term), "missing {term}");
    }
    if expire_during_review {
        // Use the supervisor's clock throughout: the PostgreSQL host can be ahead.
        let tick_at = OffsetDateTime::now_utc();
        sqlx::query("UPDATE project_loops SET deadline_at=$2 WHERE project_id=$1")
            .bind(project)
            .bind(tick_at - time::Duration::SECOND)
            .execute(pool)
            .await
            .unwrap();
        supervisor.tick(tick_at).await.unwrap();
        let gate: (String, Option<String>, Option<Uuid>) = sqlx::query_as(
            "SELECT state,stop_reason,only_task_id FROM project_loops WHERE project_id=$1",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            gate,
            ("stopped".into(), Some("deadline".into()), Some(task))
        );
    }
    let response = client
        .post(format!("{}/api/v1/runs/{run_id}/review", server.url))
        .headers(session.mutation_headers())
        .json(&json!({"decision":"approve"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "{}", response.text().await.unwrap());
    if expire_during_review {
        let revision: i64 = sqlx::query_scalar(
            "SELECT revision FROM project_loops WHERE project_id=$1 AND only_task_id=$2
             AND state='stopped' AND stop_reason='deadline' AND EXISTS (
               SELECT 1 FROM worker_commands WHERE run_id=$3 AND kind='merge_run' AND status='queued')",
        )
        .bind(project)
        .bind(task)
        .bind(run_id)
        .fetch_one(pool)
        .await
        .unwrap();
        let url = format!("/api/v1/projects/{project}/loop/resume");
        let deadline = p3_04_support::wire_timestamp_from_now(600);
        for invalid in [
            json!({"expected_revision":revision}),
            json!({"expected_revision":revision,"deadline_at":deadline}),
            json!({"only_task_id":task,"deadline_at":deadline}),
            json!({"expected_revision":revision-1,"only_task_id":task,"deadline_at":deadline}),
            json!({"expected_revision":revision,"only_task_id":task}),
            json!({"expected_revision":revision,"only_task_id":task,"deadline_at":p3_04_support::wire_timestamp_from_now(90_000)}),
            json!({"expected_revision":revision,"only_task_id":task,"deadline_at":deadline,
                "verify_existing":{"expected_revision":21,"commit_sha":head,"evidence_ref":"ticket:123"}}),
        ] {
            let denied = send_json(
                &app,
                Method::POST,
                &url,
                session.mutation_headers(),
                Some(&invalid),
            )
            .await;
            assert!(denied.status.is_client_error(), "{}", denied.text);
        }
        let renewed = send_json(
            &app,
            Method::POST,
            &url,
            session.mutation_headers(),
            Some(&json!({"expected_revision":revision,"only_task_id":task,"deadline_at":deadline})),
        )
        .await;
        assert_eq!(renewed.status, 200, "{}", renewed.text);
        assert_eq!(renewed.body["only_task_id"], json!(task));
        assert_eq!(renewed.body["deadline_at"], deadline);
        assert_eq!(renewed.body["revision"], revision + 1);
    }
    wait_status(pool, task, "done").await;
    supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
    stop.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
    let result: (String,String,i64,i64,i64,i64) = sqlx::query_as(
        "SELECT l.state,p.status,p.revision,
         (SELECT count(*) FROM worker_commands WHERE project_id=$1 AND task_id<>$2
          AND status='queued' AND attempt=0 AND payload='{}' AND claimed_at IS NULL),
         (SELECT count(*) FROM runs WHERE task_id=$2 AND status='failed' AND failure_reason='review_rejected'),
         (SELECT count(*) FROM budget_reservations WHERE project_id=$1 AND status='active')
         FROM project_loops l JOIN tasks p ON p.project_id=l.project_id AND p.id=$3
         WHERE l.project_id=$1 AND l.only_task_id=$2"
    ).bind(project).bind(task).bind(parent).fetch_one(pool).await.unwrap();
    assert_eq!(result, ("paused".into(), "blocked".into(), 6, 23, 5, 0));
    assert_eq!(
        ledger_rows(pool, project).await,
        vec![("reviewer_usage".to_owned(), 17, 10, 4, true, true)]
    );
    run_fixture_git(
        &fixture.repo_root.join(project.to_string()),
        &["merge-base", "--is-ancestor", &head, "dev"],
        &fixture.root.join("h"),
        &fixture.tmp_root,
    );
    drop(server);
    db.cleanup().await.unwrap();
}
