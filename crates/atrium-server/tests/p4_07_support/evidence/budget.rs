//! A complete preview and admission to a paid run have separate outcomes.

use super::*;
use atrium_core::budget::BudgetLimit;
use atrium_server::budgets::{
    BudgetActor, BudgetLimitService, ReplaceBudgetLimitsInput, TaskBudgetLimitRecord,
};
use atrium_server::supervisor::SupervisorService;

async fn limits(app: &TestApp, work: &Work, project: Option<u64>, task: Option<u64>) {
    BudgetLimitService::new(app.pool.clone())
        .replace_limits(
            work.project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(None, project),
                daily_limit: BudgetLimit::new(None, None),
                task_limits: task
                    .map(|tokens| TaskBudgetLimitRecord {
                        task_id: work.task,
                        limit: BudgetLimit::new(None, Some(tokens)),
                    })
                    .into_iter()
                    .collect(),
                expected_revision: None,
                if_match: None,
            },
            OffsetDateTime::now_utc(),
            None,
            &BudgetActor::system(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn both_http_claims_prepare_and_validate_design_evidence_on_one_connection() {
    let Some(db) = migrated_test_db_or_skip("single_connection_claim").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let builder = support::db::with_one_connection(&app.pool, work.claim(&app, "run_task"))
        .await
        .unwrap();
    let reference = work.rendered.preview_artifact_id.to_string();
    for prompt in [
        &builder["payload"]["agent_prompt"],
        &builder["payload"]["reviewer_template"]["prompt"],
    ] {
        assert!(prompt["text"].as_str().unwrap().contains(&reference));
    }
    work.finish(&app, &builder).await;
    let merge = support::db::with_one_connection(&app.pool, work.claim(&app, "merge_run"))
        .await
        .unwrap();
    assert_eq!(merge["run_id"], builder["run_id"]);
    let saved:bool=sqlx::query_scalar(
        "SELECT design_review_sha256 IS NOT NULL AND
           (SELECT count(*) FROM worker_commands WHERE run_id=r.id AND kind='merge_run' AND status='running')=1
         FROM runs r WHERE task_id=$1")
        .bind(work.task).fetch_one(&app.pool).await.unwrap();
    assert!(saved);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn merge_conflict_survives_a_project_budget_wait_and_retries_with_guidance() {
    conflict_without_funding(false).await;
}

#[tokio::test]
async fn merge_conflict_survives_a_task_budget_block_without_queueing_a_retry() {
    conflict_without_funding(true).await;
}

async fn conflict_without_funding(block: bool) {
    let Some(db) = migrated_test_db_or_skip("merge_conflict_budget").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let builder = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &builder).await;
    let merge = work.claim(&app, "merge_run").await.unwrap();
    limits(&app, &work, (!block).then_some(1), block.then_some(1)).await;
    for replay in [false, true] {
        let response = work.conflict(&app, &merge).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(
            response.header("x-atrium-idempotent-replay"),
            replay.then_some("true")
        );
    }
    let saved:bool = sqlx::query_scalar(
        "SELECT t.status=$2 AND t.attempts_used=1 AND t.infra_attempts=0 AND t.retry_guidance LIKE '%src/lib.rs%'
           AND r.status='failed' AND r.merge_commit IS NULL AND c.status='failed' AND c.result->>'status'='failed'
           AND EXISTS(SELECT FROM budget_waits WHERE task_id=t.id AND cleared_at IS NULL)=$3
           AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status IN ('queued','claimed','running'))
           AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
           AND (SELECT count(*) FROM events WHERE run_id=r.id AND payload->>'event_type'='merge.conflict'
               AND payload->>'task_status'=t.status AND payload->>'next_command_id' IS NULL)=1
           AND (SELECT count(*) FROM audit_events WHERE action='merge.conflict')=1
         FROM tasks t JOIN runs r ON r.task_id=t.id JOIN worker_commands c ON c.run_id=r.id AND c.kind='merge_run'
         WHERE t.id=$1")
        .bind(work.task).bind(if block {"blocked"}else{"ready"}).bind(!block)
        .fetch_one(&app.pool).await.unwrap();
    assert!(saved);
    assert!(work.claim(&app, "run_task").await.is_none());
    if !block {
        limits(&app, &work, None, None).await;
        let supervisor = SupervisorService::new(app.pool.clone())
            .with_artifact_store(app.state.artifact_store());
        supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
        let retry = work.claim(&app, "run_task").await.unwrap();
        assert_ne!(retry["run_id"], builder["run_id"]);
        assert!(
            retry["payload"]["agent_prompt"]["text"]
                .as_str()
                .unwrap()
                .contains("src/lib.rs")
        );
    }
    db.cleanup().await.unwrap();
}

async fn start(app: &TestApp, work: &Work) -> Value {
    let response = send_rebuild(
        app,
        work.admin.mutation_headers(),
        work.project,
        work.rendered.variant_id,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let command =
        p406::claim_design_render(app, &work.rendered.token, work.rendered.worker_id).await;
    let suspended: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1 AND status='active')",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(suspended);
    command
}

async fn finish(app: &TestApp, work: &Work, command: &Value, success: bool) {
    let result = prepare(app, work, command, success).await;
    deliver(app, work, command, result).await;
}

async fn prepare(app: &TestApp, work: &Work, command: &Value, success: bool) -> Option<Value> {
    if !success {
        return None;
    }
    Some(
        p407::upload_rebuild(
            app,
            &work.rendered.token,
            command,
            &work.rendered.preview_html,
            &work.rendered.screenshot_png,
            &[],
        )
        .await,
    )
}

async fn deliver(app: &TestApp, work: &Work, command: &Value, payload: Option<Value>) {
    let success = payload.is_some();
    let result = if success {
        p406::send_command_result(
            app,
            &work.rendered.token,
            work.rendered.worker_id,
            command,
            "succeeded",
            payload,
            None,
        )
        .await
    } else {
        fail_rebuild_command(
            app,
            &work.rendered.token,
            work.rendered.worker_id,
            command,
            "renderer_crash",
        )
        .await
    };
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    let state: String = preview_rebuild_row(app, work.rendered.variant_id)
        .await
        .get("state");
    assert_eq!(state, if success { "succeeded" } else { "failed" });
}

async fn assert_admitted_once(app: &TestApp, work: &Work) {
    let supervisor =
        SupervisorService::new(app.pool.clone()).with_artifact_store(app.state.artifact_store());
    for _ in 0..2 {
        supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
    }
    let admitted:bool=sqlx::query_scalar(
        "SELECT status='ready' AND attempts_used=0 AND infra_attempts=0
          AND NOT EXISTS(SELECT FROM budget_waits WHERE task_id=$1 AND cleared_at IS NULL)
          AND (SELECT count(*) FROM budget_reservations WHERE task_id=$1 AND status='active' AND run_id IS NULL)=1
          AND (SELECT count(*) FROM worker_commands WHERE task_id=$1 AND kind='run_task' AND status='queued')=1
         FROM tasks WHERE id=$1")
        .bind(work.task).fetch_one(&app.pool).await.unwrap();
    assert!(admitted);
    let claim = work
        .claim(app, "run_task")
        .await
        .expect("admitted implementation");
    assert_eq!(claim["task_id"], work.task.to_string());
    assert_eq!(capture::count_rows(&app.pool, "runs").await, 1);
}

#[tokio::test]
async fn recovery_rechecks_new_limits_and_keeps_unfunded_work_out_of_the_queue() {
    for (success, block) in [(true, false), (false, false), (true, true), (false, true)] {
        let Some(db) = migrated_test_db_or_skip("design_recovery_limits").await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let work = Work::create(&app).await;
        let cmd = start(&app, &work).await;
        limits(&app, &work, (!block).then_some(1), block.then_some(1)).await;
        finish(&app, &work, &cmd, success).await;
        let (status,waiting,funded,queued,attempts):(String,bool,bool,bool,i32)=sqlx::query_as(
            "SELECT status, EXISTS(SELECT FROM budget_waits WHERE task_id=$1 AND cleared_at IS NULL),
                EXISTS(SELECT FROM budget_reservations WHERE task_id=$1 AND status='active'),
                EXISTS(SELECT FROM worker_commands WHERE task_id=$1 AND status='queued'), attempts_used
             FROM tasks WHERE id=$1 AND NOT EXISTS(SELECT FROM design_implementation_holds WHERE task_id=$1)")
            .bind(work.task).fetch_one(&app.pool).await.unwrap();
        assert_eq!(status, if block { "blocked" } else { "ready" });
        assert_eq!(waiting, !block);
        assert!(!funded);
        assert!(
            !queued,
            "unfunded command kept a slot after success={success} block={block}"
        );
        assert_eq!(attempts, 0);
        assert!(work.claim(&app, "run_task").await.is_none());
        if !block {
            limits(&app, &work, None, None).await;
            assert_admitted_once(&app, &work).await;
        }
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn a_denied_recovered_command_releases_only_the_unclaimed_estimate() {
    for block in [true, false] {
        let Some(db) = migrated_test_db_or_skip("design_budget_withdrawn").await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let work = Work::create(&app).await;
        let cmd = start(&app, &work).await;
        finish(&app, &work, &cmd, true).await;
        let admission:Uuid=sqlx::query_scalar(
            "SELECT id FROM budget_reservations WHERE task_id=$1 AND status='active' AND run_id IS NULL")
            .bind(work.task).fetch_one(&app.pool).await.unwrap();
        limits(&app, &work, (!block).then_some(1), block.then_some(1)).await;
        let supervisor = SupervisorService::new(app.pool.clone())
            .with_artifact_store(app.state.artifact_store());
        supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
        let (status,finished,released):(String,bool,bool)=sqlx::query_as(
            "SELECT t.status,c.status='cancelled' AND c.finished_at IS NOT NULL,
                    b.status='released' AND b.released_at IS NOT NULL
             FROM tasks t JOIN worker_commands c ON c.task_id=t.id JOIN budget_reservations b ON b.task_id=t.id
             WHERE b.id=$1 AND c.kind='run_task'")
            .bind(admission).fetch_one(&app.pool).await.unwrap();
        assert_eq!(status, if block { "blocked" } else { "ready" });
        assert!(
            released && finished,
            "block={block} released={released} finished={finished}"
        );
        assert!(work.claim(&app, "run_task").await.is_none());
        if !block {
            limits(&app, &work, None, None).await;
            assert_admitted_once(&app, &work).await;
        }
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn a_deferred_design_command_cannot_starve_other_ready_work() {
    let Some(db) = migrated_test_db_or_skip("design_deferred_command").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let other = capture::create_task(
        &app.pool,
        work.project,
        work.owner,
        atrium_core::TaskKind::Implementation,
        "Independent implementation",
    )
    .await;
    sqlx::query("UPDATE tasks SET status='ready' WHERE id=$1")
        .bind(other)
        .execute(&app.pool)
        .await
        .unwrap();
    let mut tx = app.pool.begin().await.unwrap();
    atrium_server::budgets::release_reservations_for_scope_in_tx(
        &mut tx,
        Some(work.task),
        None,
        "released",
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let mut cancelling = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM worker_commands WHERE task_id=$1 AND kind='run_task' FOR UPDATE")
        .bind(work.task)
        .fetch_one(cancelling.as_mut())
        .await
        .unwrap();
    let supervisor = SupervisorService::with_config(
        app.pool.clone(),
        atrium_server::supervisor::SupervisorConfig {
            base_project_capacity: Some(1),
            ..Default::default()
        },
    )
    .with_artifact_store(app.state.artifact_store());
    let plan = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        supervisor.tick(OffsetDateTime::now_utc()),
    )
    .await
    .expect("planner waited on the recovering command")
    .unwrap()
    .plan
    .unwrap();
    assert!(plan.entries.iter().all(|e| e.task_id != work.task));
    assert!(
        plan.entries
            .iter()
            .any(|e| e.task_id == other && e.command_id.is_some()),
        "{plan:?}"
    );
    let claim = work.claim(&app, "run_task").await.unwrap();
    assert_eq!(claim["task_id"], other.to_string());
    sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE NOWAIT")
        .bind(work.task)
        .fetch_one(cancelling.as_mut())
        .await
        .unwrap();
    cancelling.rollback().await.unwrap();
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_budget_writer_and_design_planning_cannot_wait_on_each_other() {
    let Some(db) = migrated_test_db_or_skip("design_deferred_project").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let mut writer = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM projects WHERE id=$1 FOR NO KEY UPDATE")
        .bind(work.project)
        .fetch_one(writer.as_mut())
        .await
        .unwrap();
    let supervisor =
        SupervisorService::new(app.pool.clone()).with_artifact_store(app.state.artifact_store());
    let tick = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        supervisor.tick(OffsetDateTime::now_utc()),
    )
    .await
    .expect("supervisor waited while the project writer could need the locked task")
    .unwrap();
    assert!(
        tick.plan
            .unwrap()
            .entries
            .iter()
            .all(|e| e.task_id != work.task)
    );
    sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE NOWAIT")
        .bind(work.task)
        .fetch_one(writer.as_mut())
        .await
        .unwrap();
    writer.rollback().await.unwrap();
    assert_admitted_once(&app, &work).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_busy_preview_cannot_stall_planning_or_be_reported_as_missing() {
    let Some(db) = migrated_test_db_or_skip("design_busy_evidence").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    sqlx::query("UPDATE projects SET review_policy='human_approval' WHERE id=$1")
        .bind(work.project)
        .execute(&app.pool)
        .await
        .unwrap();
    let queued: Uuid =
        sqlx::query_scalar("SELECT id FROM worker_commands WHERE task_id=$1 AND status='queued'")
            .bind(work.task)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let supervisor =
        SupervisorService::new(app.pool.clone()).with_artifact_store(app.state.artifact_store());
    let mut editing = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM artifacts WHERE id=$1 FOR UPDATE")
        .bind(work.rendered.preview_artifact_id)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let check_tick = async || {
        tokio::time::timeout(
            std::time::Duration::from_secs(3),
            supervisor.tick(OffsetDateTime::now_utc()),
        )
        .await
        .expect("a temporary artifact lock stalled the supervisor")
        .unwrap();
        let unchanged: bool = sqlx::query_scalar(
            "SELECT NOT h.pending_rebuild AND t.infra_attempts=0 AND
               NOT EXISTS (SELECT FROM design_implementation_holds WHERE task_id=t.id)
             FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id WHERE t.id=$1",
        )
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert!(
            unchanged,
            "a locked preview must keep its evidence and attempts"
        );
    };
    check_tick().await;
    editing.rollback().await.unwrap();
    let claim = work.claim(&app, "run_task").await.unwrap();
    assert_eq!(claim["command_id"], json!(queued));
    work.finish(&app, &claim).await;
    let mut editing = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM artifacts WHERE id=$1 FOR UPDATE")
        .bind(work.rendered.preview_artifact_id)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    check_tick().await;
    editing.rollback().await.unwrap();
    assert_eq!(work.review(&app, &claim).await.status, StatusCode::OK);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn implementation_claim_requires_the_preview_through_prompt_assembly() {
    delay_with_expiring_proof("run_task").await;
}

#[tokio::test]
async fn merge_claim_requires_the_preview_through_its_audit() {
    delay_with_expiring_proof("merge_run").await;
}

#[tokio::test]
async fn reviewer_renewal_requires_the_preview_through_funding() {
    delay_with_expiring_proof("reviewer").await;
}

async fn delay_with_expiring_proof(kind: &str) {
    let Some(db) = migrated_test_db_or_skip("delayed_handoff_proof").await else {
        return;
    };
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let run = if kind == "run_task" {
        None
    } else {
        let claim = work.claim(&app, "run_task").await.unwrap();
        if kind == "merge_run" {
            work.finish(&app, &claim).await;
        }
        Some(claim)
    };
    let snapshot = async || {
        sqlx::query_scalar::<_,Value>(
        "SELECT jsonb_build_array(t.status,t.attempts_used,t.infra_attempts,
            (SELECT jsonb_agg(jsonb_build_array(c.id,c.status,c.attempt,c.lease_id,c.lease_expires_at) ORDER BY c.id)
               FROM worker_commands c WHERE c.task_id=t.id),
            (SELECT jsonb_agg(jsonb_build_array(r.id,r.status,r.expires_at,r.run_id) ORDER BY r.id)
               FROM budget_reservations r WHERE r.task_id=t.id),
            (SELECT count(*) FROM runs WHERE task_id=t.id)) FROM tasks t WHERE t.id=$1"
    ).bind(work.task).fetch_one(&app.pool).await.unwrap()
    };
    let before = snapshot().await;
    clock.advance(time::Duration::seconds(1));
    let expiry = clock.current() + time::Duration::seconds(3);
    sqlx::query("UPDATE artifacts SET retention_until=$2 WHERE id=$1")
        .bind(work.rendered.preview_artifact_id)
        .bind(expiry)
        .execute(&app.pool)
        .await
        .unwrap();
    let mut editing = app.pool.begin().await.unwrap();
    let wait = match kind {
        "run_task" => {
            sqlx::query("LOCK TABLE knowledge_documents IN ACCESS EXCLUSIVE MODE")
                .execute(editing.as_mut())
                .await
                .unwrap();
            "knowledge_documents"
        }
        "merge_run" => {
            sqlx::query("LOCK TABLE audit_events IN SHARE MODE")
                .execute(editing.as_mut())
                .await
                .unwrap();
            "INSERT INTO audit_events"
        }
        _ => {
            sqlx::query("SELECT id FROM budget_reservations WHERE task_id=$1 AND status='active' FOR UPDATE")
                .bind(work.task).fetch_one(editing.as_mut()).await.unwrap();
            "budget_reservations"
        }
    };
    let attempt = async || {
        if kind == "reviewer" {
            work.reviewer_lease(&app, run.as_ref().unwrap())
                .await
                .status
                == StatusCode::OK
        } else {
            work.claim(&app, kind).await.is_some()
        }
    };
    let pending = attempt();
    tokio::pin!(pending);
    tokio::select! {
        _=&mut pending => panic!("missing {kind} wait on {wait}"),
        ()=support::db::wait_for_lock_wait(&app.pool,wait,None,"delayed design proof")=>{}
    }
    clock.advance(time::Duration::seconds(3));
    editing.commit().await.unwrap();
    assert!(!pending.await, "{kind} authorized by an expired preview");
    assert_eq!(snapshot().await, before);
    sqlx::query("UPDATE artifacts SET retention_until=NULL WHERE id=$1")
        .bind(work.rendered.preview_artifact_id)
        .execute(&app.pool)
        .await
        .unwrap();
    assert!(
        attempt().await,
        "the unchanged {kind} assignment could not resume"
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_shared_claim_waits_for_the_approved_selection_and_its_receipt_to_be_stable() {
    let Some(db) = migrated_test_db_or_skip("design_selection_busy").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    sqlx::query("INSERT INTO agent_token_projects(token_id,project_id)
        SELECT a.id,p.id FROM agent_tokens a CROSS JOIN projects p WHERE a.worker_id=$1 AND p.id<>$2")
        .bind(work.worker).bind(work.project).execute(&app.pool).await.unwrap();
    let queued: (Uuid, Uuid) = sqlx::query_as(
        "SELECT c.id,b.id FROM worker_commands c JOIN budget_reservations b ON b.task_id=c.task_id
           WHERE c.task_id=$1 AND c.status='queued' AND b.status='active'",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    for lock in [
        "SELECT id FROM design_variants WHERE id=$1 FOR UPDATE",
        "SELECT id FROM design_handoffs WHERE variant_id=$1 FOR UPDATE",
        "SELECT id FROM design_decisions WHERE variant_id=$1 FOR UPDATE",
        "SELECT id FROM design_rounds WHERE id=(SELECT round_id FROM design_variants WHERE id=$1) FOR UPDATE",
        "SELECT id FROM design_studies WHERE selected_variant_id=$1 FOR UPDATE",
        "SELECT id FROM design_render_jobs WHERE id=(SELECT render_job_id FROM design_variants WHERE id=$1) FOR UPDATE",
        "SELECT id FROM worker_commands WHERE id=(SELECT j.command_id FROM design_render_jobs j JOIN design_variants v ON j.id=v.render_job_id WHERE v.id=$1) FOR UPDATE",
    ] {
        let mut editing = app.pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(lock))
            .bind(work.rendered.variant_id)
            .fetch_one(editing.as_mut())
            .await
            .unwrap();
        let claim = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            work.claim(&app, "run_task"),
        )
        .await
        .unwrap_or_else(|_| panic!("worker stalled on {lock}"));
        assert!(claim.is_none(), "worker raced {lock}");
        let preserved: bool = sqlx::query_scalar(
            "SELECT c.status='queued' AND c.attempt=0 AND c.worker_id IS NULL AND b.status='active'
                 AND t.status='ready' AND NOT h.pending_rebuild AND t.infra_attempts=0 AND t.attempts_used=0
                 AND NOT EXISTS(SELECT FROM runs WHERE task_id=t.id)
                 AND NOT EXISTS(SELECT FROM design_implementation_holds WHERE task_id=t.id)
             FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id
             JOIN worker_commands c ON c.task_id=t.id JOIN budget_reservations b ON b.task_id=t.id
             WHERE c.id=$1 AND b.id=$2")
            .bind(queued.0).bind(queued.1).fetch_one(editing.as_mut()).await.unwrap();
        assert!(
            preserved,
            "a busy selection changed evidence or admission: {lock}"
        );
        editing.rollback().await.unwrap();
    }
    let claim = work.claim(&app, "run_task").await.unwrap();
    assert_eq!(claim["command_id"], json!(queued.0));
    work.finish(&app, &claim).await;
    assert!(work.claim(&app, "merge_run").await.is_some());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn expired_rebuild_defers_its_audit_and_receipt_as_one_operation() {
    let Some(db) = migrated_test_db_or_skip("design_rebuild_expiry_audit").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let cmd = start(&app, &work).await;
    let id: Uuid = serde_json::from_value(cmd["command_id"].clone()).unwrap();
    let now = OffsetDateTime::now_utc() + time::Duration::seconds(140);
    let queue = QueueService::new(app.pool.clone());
    let state = async || {
        sqlx::query_as::<_, (String, String, String, bool, i64, i64)>(
        "SELECT c.status,j.state,b.state,c.result IS NULL AND c.finished_at IS NULL,
                (SELECT count(*) FROM audit_events a WHERE a.action='preview.rebuild.failed' AND a.target_id=b.id),
                (SELECT count(*) FROM events e WHERE e.type='preview.rebuild.failed' AND e.payload->>'rebuild_job_id'=b.id::text)
         FROM worker_commands c JOIN design_render_jobs j ON j.command_id=c.id
         JOIN preview_rebuild_jobs b ON b.design_render_job_id=j.id WHERE c.id=$1")
        .bind(id).fetch_one(&app.pool).await.unwrap()
    };
    let initial = state().await;
    assert_eq!(
        initial,
        (
            "running".into(),
            "running".into(),
            "running".into(),
            true,
            0,
            0
        )
    );
    let mut editing = app.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE audit_events IN SHARE MODE")
        .execute(editing.as_mut())
        .await
        .unwrap();
    tokio::time::timeout(
        std::time::Duration::from_secs(3),
        queue.recover_expired(now),
    )
    .await
    .expect("rebuild audit stalled expiry")
    .unwrap();
    assert_eq!(state().await, initial);
    editing.rollback().await.unwrap();
    for _ in 0..2 {
        queue.recover_expired(now).await.unwrap();
        assert_eq!(
            state().await,
            (
                "failed".into(),
                "failed".into(),
                "failed".into(),
                false,
                1,
                1
            )
        );
    }
    assert_admitted_once(&app, &work).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_busy_budget_cannot_block_a_rebuild_result_while_holding_the_task() {
    for success in [true, false] {
        let Some(db) = migrated_test_db_or_skip("design_recovery_budget_lock").await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let work = Work::create(&app).await;
        let cmd = start(&app, &work).await;
        let payload = prepare(&app, &work, &cmd, success).await;
        let mut writer = app.pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM projects WHERE id=$1 FOR NO KEY UPDATE")
            .bind(work.project)
            .fetch_one(writer.as_mut())
            .await
            .unwrap();
        tokio::time::timeout(
            std::time::Duration::from_secs(3),
            deliver(&app, &work, &cmd, payload),
        )
        .await
        .expect("recovery waited for a concurrent budget writer while holding the task");
        sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE NOWAIT")
            .bind(work.task)
            .fetch_one(writer.as_mut())
            .await
            .unwrap();
        writer.rollback().await.unwrap();
        assert_admitted_once(&app, &work).await;
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn a_changed_rebuild_retires_review_even_while_the_budget_is_being_written() {
    let Some(db) = migrated_test_db_or_skip("design_recovery_review_lock").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let run = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &run).await;
    let started = send_rebuild(
        &app,
        work.admin.mutation_headers(),
        work.project,
        work.rendered.variant_id,
    )
    .await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.text);
    let cmd = p406::claim_design_render(&app, &work.rendered.token, work.rendered.worker_id).await;
    let changed = p407::upload_rebuild(
        &app,
        &work.rendered.token,
        &cmd,
        b"<html><body>Changed</body></html>",
        &work.rendered.screenshot_png,
        &[],
    )
    .await;
    let mut writer = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM projects WHERE id=$1 FOR NO KEY UPDATE")
        .bind(work.project)
        .fetch_one(writer.as_mut())
        .await
        .unwrap();
    tokio::time::timeout(
        std::time::Duration::from_secs(3),
        deliver(&app, &work, &cmd, Some(changed)),
    )
    .await
    .expect("a new budget reservation held up the renderer receipt");
    let safe: bool = sqlx::query_scalar(
        "SELECT t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=1
           AND r.status='failed' AND r.failure_reason='artifact_io_failed'
           AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status='queued')
           AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
         FROM tasks t JOIN runs r ON r.task_id=t.id WHERE t.id=$1",
    )
    .bind(work.task)
    .fetch_one(writer.as_mut())
    .await
    .unwrap();
    assert!(safe);
    writer.rollback().await.unwrap();
    SupervisorService::new(app.pool.clone())
        .with_artifact_store(app.state.artifact_store())
        .tick(OffsetDateTime::now_utc())
        .await
        .unwrap();
    work.assert_fresh_attempt(&app, &run).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_busy_implementation_command_cannot_discard_the_renderer_receipt() {
    for success in [true, false] {
        let Some(db) = migrated_test_db_or_skip("design_recovery_command_lock").await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let work = Work::create(&app).await;
        let cmd = start(&app, &work).await;
        let payload = prepare(&app, &work, &cmd, success).await;
        let mut cancelling = app.pool.begin().await.unwrap();
        sqlx::query(
            "SELECT id FROM worker_commands WHERE task_id=$1 AND kind='run_task' FOR UPDATE",
        )
        .bind(work.task)
        .fetch_one(cancelling.as_mut())
        .await
        .unwrap();
        tokio::time::timeout(
            std::time::Duration::from_secs(3),
            deliver(&app, &work, &cmd, payload),
        )
        .await
        .expect("the renderer waited on a competing cancellation");
        let reserved: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1 AND status='active')",
        )
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert!(
            !reserved,
            "budget admission cannot precede the command lock"
        );
        cancelling.rollback().await.unwrap();
        assert_admitted_once(&app, &work).await;
        db.cleanup().await.unwrap();
    }
}
