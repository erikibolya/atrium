//! Manual recovery must fence a specific stopped worker and preserve its update history.
mod p3_09_support;
mod support;

use axum::http::{HeaderMap, Method, StatusCode};
use p3_09_support::{
    Session, TARGET_VERSION, TestApp, TestResponse, bearer_headers, create_pat,
    create_worker_agent_token, fixture_schedule_body, login, seed_account, seed_project,
    seed_worker, send_json, sha,
};
use serde_json::{Value, json};
use support::db::{during_write, migrated_test_db_or_skip};
use uuid::Uuid;

struct Job<'a> {
    app: &'a TestApp,
    owner: Uuid,
    project: Uuid,
    session: Session,
    worker: Uuid,
    agent: String,
    id: Uuid,
    body: Value,
}

impl<'a> Job<'a> {
    async fn new(app: &'a TestApp) -> Self {
        let pool = &app.pool;
        let owner = seed_account(pool, "owner@example.test", "owner").await;
        let session = login(app, "owner@example.test").await;
        let project = seed_project(pool, "updates", owner, None, "dev").await;
        let worker = seed_worker(pool, "stopped-worker").await;
        let agent = create_worker_agent_token(
            pool,
            worker,
            owner,
            &[project],
            &["worker:register", "worker:update"],
        )
        .await;
        let scheduled = send_json(
            app,
            Method::POST,
            "/api/v1/ops/updates",
            session.mutation_headers(),
            Some(&fixture_schedule_body(&[worker], "original")),
        )
        .await;
        assert_eq!(scheduled.status, StatusCode::OK, "{}", scheduled.text);
        let job = &scheduled.body["jobs"][0];
        assert_eq!(job["attempt"], 0);
        let id = Uuid::parse_str(job["job_id"].as_str().unwrap()).unwrap();
        let body = json!({"worker_id":worker,"expected_status":"requested",
            "attempt":job["attempt"],"sha256":job["sha256"],"worker_stopped":true});
        Self {
            app,
            owner,
            project,
            session,
            worker,
            agent,
            id,
            body,
        }
    }

    async fn post(&self, headers: HeaderMap, body: &Value) -> TestResponse {
        send_json(
            self.app,
            Method::POST,
            &format!("/api/v1/ops/updates/{}/abandon", self.id),
            headers,
            Some(body),
        )
        .await
    }

    async fn abandon(&self) -> TestResponse {
        self.post(self.session.mutation_headers(), &self.body).await
    }

    async fn detail(&self, headers: HeaderMap) -> Value {
        let response = send_json(
            self.app,
            Method::GET,
            &format!("/api/v1/ops/workers/{}", self.worker),
            headers,
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    }

    async fn recovery(&self, active: Option<Uuid>, available: bool) {
        let detail = self.detail(self.session.read_headers()).await;
        assert_eq!(detail["wire_status"], "offline");
        assert_eq!(detail["active_update_job_id"], json!(active));
        assert_eq!(detail["update_recovery_available"], available);
    }

    async fn stopped(&self) {
        sqlx::query(
            "UPDATE workers SET status='offline',registered_at=now()-interval '2 days',
            last_heartbeat_at=now()-interval '1 day' WHERE id=$1 RETURNING id",
        )
        .bind(self.worker)
        .fetch_one(&self.app.pool)
        .await
        .unwrap();
    }

    async fn report(&self, status: &str) -> TestResponse {
        let mut body = json!({"worker_id":self.worker,"status":status});
        if matches!(status, "installed" | "restarted") {
            body["installed_version"] = json!(TARGET_VERSION);
            body["drained"] = json!(true);
            body["restart_scheduled"] = json!(status == "restarted");
        }
        send_json(
            self.app,
            Method::POST,
            &format!("/api/v1/worker/update-jobs/{}/state", self.id),
            bearer_headers(&self.agent),
            Some(&body),
        )
        .await
    }

    async fn advance(&mut self, stage: &str) {
        let claim = send_json(
            self.app,
            Method::POST,
            "/api/v1/worker/update-jobs/claim",
            bearer_headers(&self.agent),
            Some(&json!({"worker_id":self.worker})),
        )
        .await;
        assert_eq!(claim.body["job"]["attempt"], 1, "{}", claim.text);
        self.body["attempt"] = json!(1);
        for status in ["verified", "draining", "installed"] {
            let response = self.report(status).await;
            assert_eq!(response.status, StatusCode::OK, "{}", response.text);
            self.body["expected_status"] = json!(status);
            if status == stage {
                return;
            }
        }
        panic!("unknown stage {stage}");
    }

    async fn stored(&self) -> Value {
        sqlx::query_scalar("SELECT to_jsonb(j) FROM worker_update_jobs j WHERE id=$1")
            .bind(self.id)
            .fetch_one(&self.app.pool)
            .await
            .unwrap()
    }

    async fn counts(&self) -> (i64, i64, i64) {
        sqlx::query_as("SELECT (SELECT count(*) FROM active_worker_updates WHERE id=$1),
            (SELECT count(*) FROM events WHERE type='worker.update_failed' AND resource_id=$1::uuid::text),
            (SELECT count(*) FROM audit_events WHERE action='worker.update_failed' AND target_id=$1)")
            .bind(self.id).fetch_one(&self.app.pool).await.unwrap()
    }

    async fn check_failure(&self, response: &TestResponse, before: &Value, actor: Uuid) {
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let after = self.stored().await;
        assert_eq!(response.body["job_id"], json!(self.id));
        for key in [
            "worker_id",
            "attempt",
            "sha256",
            "installed_version",
            "drained",
            "restart_scheduled",
        ] {
            assert_eq!(response.body[key], before[key], "{key}");
        }
        for row in [&response.body, &after] {
            assert_eq!(row["status"], "failed");
            assert_eq!(row["last_error_code"], "operator_abandoned");
            assert!(!row["finished_at"].is_null());
        }
        for (key, value) in before.as_object().unwrap() {
            if !matches!(
                key.as_str(),
                "status" | "last_error_code" | "last_error_message" | "finished_at" | "updated_at"
            ) {
                assert_eq!(&after[key], value, "{key}");
            }
        }
        assert_eq!(self.counts().await, (0, 1, 1));
        let evidence: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT FROM events e JOIN audit_events a ON a.target_id=$1
              WHERE e.resource_id=$1::uuid::text AND e.worker_id=$2
                AND e.type='worker.update_failed' AND a.action=e.type
                AND e.actor_type='user' AND e.actor_id=$3::uuid::text
                AND a.actor_type='user' AND a.actor_account_id=$3 AND a.outcome='success'
                AND e.payload->'attempt'=$4::jsonb AND e.payload->>'error_code'='operator_abandoned'
                AND a.metadata->>'error_code'='operator_abandoned')",
        )
        .bind(self.id)
        .bind(self.worker)
        .bind(actor)
        .bind(&before["attempt"])
        .fetch_one(&self.app.pool)
        .await
        .unwrap();
        assert!(evidence);
    }
}

#[tokio::test]
async fn worker_detail_finds_an_active_job_outside_the_recent_updates_page() {
    let Some(db) = migrated_test_db_or_skip("p309_recovery_page").await else {
        return;
    };
    let app = TestApp::new(&db);
    let job = Job::new(&app).await;
    job.stopped().await;
    let mut others = Vec::new();
    for index in 0..50 {
        others.push(seed_worker(&app.pool, &format!("other-{index}")).await);
    }
    let scheduled = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        job.session.mutation_headers(),
        Some(&fixture_schedule_body(&others, "newer")),
    )
    .await;
    assert_eq!(scheduled.status, StatusCode::OK, "{}", scheduled.text);
    let recent = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/updates?limit=50",
        job.session.read_headers(),
        None,
    )
    .await;
    assert_eq!(recent.status, StatusCode::OK);
    let rows = recent.body["items"].as_array().unwrap();
    assert_eq!(rows.len(), 50);
    assert!(rows.iter().all(|row| row["job_id"] != json!(job.id)));
    job.recovery(Some(job.id), true).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn recovery_hint_is_visible_to_readers_and_defaults_closed_on_old_responses() {
    let Some(db) = migrated_test_db_or_skip("p309_recovery_hint").await else {
        return;
    };
    let app = TestApp::new(&db);
    let job = Job::new(&app).await;
    job.stopped().await;
    sqlx::query("UPDATE workers SET last_heartbeat_at=NULL WHERE id=$1")
        .bind(job.worker)
        .execute(&app.pool)
        .await
        .unwrap();
    let reader =
        bearer_headers(&create_pat(&app.pool, job.owner, &[], &["ops:read"], true, "reader").await);
    let mut detail = job.detail(reader.clone()).await;
    assert_eq!(detail["active_update_job_id"], json!(job.id));
    assert_eq!(detail["update_recovery_available"], true);
    assert_eq!(
        job.post(reader, &job.body).await.status,
        StatusCode::FORBIDDEN
    );
    let fields = detail.as_object_mut().unwrap();
    fields.remove("active_update_job_id");
    fields.remove("update_recovery_available");
    let legacy: atrium_contracts::ops::OpsWorkerDetailView =
        serde_json::from_value(detail).unwrap();
    let encoded = json!(legacy);
    assert!(encoded["active_update_job_id"].is_null());
    assert_eq!(encoded["update_recovery_available"], false);

    sqlx::query("UPDATE workers SET revoked_at=now() WHERE id=$1")
        .bind(job.worker)
        .execute(&app.pool)
        .await
        .unwrap();
    let revoked = job.detail(job.session.read_headers()).await;
    assert_eq!(revoked["wire_status"], "revoked");
    assert!(revoked["active_update_job_id"].is_null());
    assert_eq!(revoked["update_recovery_available"], false);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn lost_update_scope_requires_explicit_recovery_without_activation_or_revocation() {
    let Some(db) = migrated_test_db_or_skip("p309_abandon_installed").await else {
        return;
    };
    let app = TestApp::new(&db);
    let mut job = Job::new(&app).await;
    job.advance("installed").await;
    let before = job.stored().await;
    assert_eq!(before["installed_version"], TARGET_VERSION);
    assert_eq!(before["restart_scheduled"], false);
    let forged = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/update-jobs/{}/state", job.id),
        bearer_headers(&job.agent),
        Some(&json!({"worker_id":job.worker,"status":"failed",
            "error_code":"operator_abandoned"})),
    )
    .await;
    assert_eq!(forged.status, StatusCode::CONFLICT, "{}", forged.text);
    assert_eq!(job.stored().await, before);
    assert_eq!(job.counts().await, (1, 0, 0));
    sqlx::query(
        "UPDATE agent_tokens SET scopes=array_remove(scopes,'worker:update')
        WHERE worker_id=$1 AND revoked_at IS NULL RETURNING id",
    )
    .bind(job.worker)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    job.report("restarted")
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let next = fixture_schedule_body(&[job.worker], "replacement");
    let schedule = async || {
        send_json(
            &app,
            Method::POST,
            "/api/v1/ops/updates",
            job.session.mutation_headers(),
            Some(&next),
        )
        .await
    };
    assert_eq!(schedule().await.status, StatusCode::CONFLICT);
    assert_eq!(job.stored().await, before);
    assert_eq!(job.counts().await, (1, 0, 0));
    job.stopped().await;
    let registration = async || {
        sqlx::query_scalar::<_, Value>(
            "SELECT jsonb_build_array(to_jsonb(w),to_jsonb(t)) FROM workers w
         JOIN agent_tokens t ON t.worker_id=w.id WHERE w.id=$1 AND w.revoked_at IS NULL
         AND t.revoked_at IS NULL AND t.scopes=ARRAY['worker:register']",
        )
        .bind(job.worker)
        .fetch_one(&app.pool)
        .await
        .unwrap()
    };
    let original = registration().await;
    job.recovery(Some(job.id), true).await;
    job.check_failure(&job.abandon().await, &before, job.owner)
        .await;
    job.recovery(None, false).await;
    // Do not include worker or token rows in assertion diagnostics.
    let unchanged = registration().await == original;
    assert!(unchanged, "abandon changed the registration or its token");
    let failed = job.stored().await;
    let replacement = schedule().await;
    assert_eq!(replacement.status, StatusCode::OK, "{}", replacement.text);
    let new_id = &replacement.body["jobs"][0]["job_id"];
    assert_ne!(*new_id, json!(job.id));
    job.recovery(Some(serde_json::from_value(new_id.clone()).unwrap()), true)
        .await;
    assert_eq!(job.abandon().await.status, StatusCode::CONFLICT);
    assert_eq!(job.stored().await, failed);
    assert_eq!(job.counts().await, (0, 1, 1));
    let active: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM active_worker_updates WHERE worker_id=$1 AND status='requested'",
    )
    .bind(job.worker)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(json!(active), json!([new_id]));
    let restarts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type='worker.update_restarted' AND worker_id=$1",
    )
    .bind(job.worker)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(restarts, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn only_current_ops_writers_can_abandon_and_losing_the_grant_rolls_back_evidence() {
    let Some(db) = migrated_test_db_or_skip("p309_abandon_auth").await else {
        return;
    };
    let app = TestApp::new(&db);
    let mut job = Job::new(&app).await;
    job.advance("verified").await;
    job.stopped().await;
    let before = job.stored().await;
    let admin = seed_account(&app.pool, "admin@example.test", "admin").await;
    let member = seed_account(&app.pool, "member@example.test", "member").await;
    let pat = async |user, scope: &str, read_only, name: &str| {
        bearer_headers(&create_pat(&app.pool, user, &[], &[scope], read_only, name).await)
    };
    for headers in [
        job.session.read_headers(),
        bearer_headers(&job.agent),
        pat(member, "ops:admin", false, "member").await,
        pat(admin, "ops:read", false, "read").await,
        pat(admin, "ops:admin", true, "readonly").await,
    ] {
        assert_eq!(
            job.post(headers, &job.body).await.status,
            StatusCode::FORBIDDEN
        );
    }
    let revoked = pat(admin, "ops:admin", false, "changing").await;
    let denied=during_write(&app.pool,"audit_events",job.post(revoked,&job.body),async {
        sqlx::query("UPDATE personal_access_tokens SET read_only=true WHERE account_id=$1 AND name='changing' RETURNING id")
            .bind(admin).fetch_one(&app.pool).await.unwrap();
    }).await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);
    assert_eq!(job.stored().await, before);
    assert_eq!(job.counts().await, (1, 0, 0));
    let accepted = job
        .post(pat(admin, "ops:admin", false, "valid").await, &job.body)
        .await;
    job.check_failure(&accepted, &before, admin).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn confirmation_is_strict_and_two_operators_cannot_fail_the_same_version_twice() {
    use StatusCode as S;
    let Some(db) = migrated_test_db_or_skip("p309_abandon_version").await else {
        return;
    };
    let app = TestApp::new(&db);
    let job = Job::new(&app).await;
    job.stopped().await;
    let before = job.stored().await;
    let post = async |body: &Value| job.post(job.session.mutation_headers(), body).await;
    for key in job.body.as_object().unwrap().keys() {
        let mut missing = job.body.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert_eq!(post(&missing).await.status, S::BAD_REQUEST, "{key}");
    }
    let other = seed_worker(&app.pool, "other").await;
    for (field, value, status) in [
        ("force", json!(true), S::BAD_REQUEST),
        ("attempt", json!(-1), S::BAD_REQUEST),
        ("worker_id", json!("invalid"), S::BAD_REQUEST),
        ("worker_stopped", json!("true"), S::BAD_REQUEST),
        ("worker_stopped", json!(false), S::UNPROCESSABLE_ENTITY),
        ("expected_status", json!("failed"), S::UNPROCESSABLE_ENTITY),
        (
            "expected_status",
            json!("restarted"),
            S::UNPROCESSABLE_ENTITY,
        ),
        ("worker_id", json!(other), S::NOT_FOUND),
        ("worker_id", json!(Uuid::now_v7()), S::NOT_FOUND),
        ("expected_status", json!("verified"), S::CONFLICT),
        ("attempt", json!(1), S::CONFLICT),
        ("sha256", json!(sha('a')), S::CONFLICT),
    ] {
        let mut body = job.body.clone();
        body[field] = value;
        let response = post(&body).await;
        assert_eq!(response.status, status, "{field}: {}", response.text);
    }
    let missing = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/updates/{}/abandon", Uuid::now_v7()),
        job.session.mutation_headers(),
        Some(&job.body),
    )
    .await;
    assert_eq!(missing.status, S::NOT_FOUND);
    assert_eq!(job.stored().await, before);
    assert_eq!(job.counts().await, (1, 0, 0));
    let (a, b) = tokio::join!(job.abandon(), job.abandon());
    let (winner, loser) = if a.status == S::OK { (a, b) } else { (b, a) };
    assert_eq!(loser.status, S::CONFLICT);
    job.check_failure(&winner, &before, job.owner).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn registration_heartbeat_status_and_command_lease_independently_block_recovery() {
    let Some(db) = migrated_test_db_or_skip("p309_abandon_live").await else {
        return;
    };
    let app = TestApp::new(&db);
    let mut job = Job::new(&app).await;
    job.advance("draining").await;
    let before = job.stored().await;
    for sql in [
        "UPDATE workers SET status='idle' WHERE id=$1",
        "UPDATE workers SET status='updating' WHERE id=$1",
        "UPDATE workers SET last_heartbeat_at=now() WHERE id=$1",
        "UPDATE workers SET registered_at=now() WHERE id=$1",
    ] {
        job.stopped().await;
        job.recovery(Some(job.id), true).await;
        sqlx::query(sql)
            .bind(job.worker)
            .execute(&app.pool)
            .await
            .unwrap();
        job.recovery(Some(job.id), false).await;
        assert_eq!(job.abandon().await.status, StatusCode::CONFLICT, "{sql}");
    }
    job.stopped().await;
    sqlx::query(
        "WITH task AS (INSERT INTO tasks(id,project_id,title,status)
        VALUES ($1,$2,'Active command','running') RETURNING id)
        INSERT INTO worker_commands(id,project_id,task_id,kind,status,idempotency_key,
            worker_id,lease_id,lease_token_hash,lease_expires_at,attempt,claimed_at)
        SELECT $3,$2,id,'run_task','running','active-command',$4,$5,repeat('a',64),
            now()+interval '1 minute',1,now() FROM task",
    )
    .bind(Uuid::now_v7())
    .bind(job.project)
    .bind(Uuid::now_v7())
    .bind(job.worker)
    .bind(Uuid::now_v7())
    .execute(&app.pool)
    .await
    .unwrap();
    job.recovery(Some(job.id), false).await;
    assert_eq!(job.abandon().await.status, StatusCode::CONFLICT);
    assert_eq!(job.stored().await, before);
    assert_eq!(job.counts().await, (1, 0, 0));
    sqlx::query(
        "UPDATE worker_commands SET lease_expires_at=now()-interval '1 second'
        WHERE worker_id=$1 AND status='running' RETURNING id",
    )
    .bind(job.worker)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    job.recovery(Some(job.id), true).await;
    job.check_failure(&job.abandon().await, &before, job.owner)
        .await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn checkout_lease_alone_blocks_recovery_until_expiry() {
    let Some(db) = migrated_test_db_or_skip("p309_abandon_checkout").await else {
        return;
    };
    let app = TestApp::new(&db);
    let job = Job::new(&app).await;
    job.stopped().await;
    let before = job.stored().await;
    let checkout = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO checkout_sync_jobs(id,project_id,target_commit,idempotency_key,status,
            worker_id,lease_id,lease_token_hash,lease_expires_at,attempt,claimed_at,started_at)
         VALUES ($1,$2,repeat('a',40),'active-checkout','running',$3,$4,repeat('b',64),
            now()+interval '1 hour',1,now()-interval '2 minutes',now()-interval '2 minutes')",
    )
    .bind(checkout)
    .bind(job.project)
    .bind(job.worker)
    .bind(Uuid::now_v7())
    .execute(&app.pool)
    .await
    .unwrap();

    let leases = async || {
        sqlx::query_as::<_, (Uuid, bool)>(
            "SELECT project_id,uses_slot FROM live_worker_leases(now(),$2) WHERE worker_id=$1",
        )
        .bind(job.worker)
        .bind(atrium_server::queue::DEFAULT_LEASE_TTL)
        .fetch_all(&app.pool)
        .await
        .unwrap()
    };
    // Only commands use slots; the checkout still fences the worker.
    assert_eq!(leases().await, [(job.project, false)]);
    job.recovery(Some(job.id), false).await;
    let denied = job.abandon().await;
    assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
    assert_eq!(job.stored().await, before);
    assert_eq!(job.counts().await, (1, 0, 0));

    sqlx::query(
        "UPDATE checkout_sync_jobs SET lease_expires_at=now()-interval '1 second'
         WHERE id=$1 AND worker_id=$2 AND status='running' AND lease_expires_at>now() RETURNING id",
    )
    .bind(checkout)
    .bind(job.worker)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(leases().await, [] as [(Uuid, bool); 0]);
    job.recovery(Some(job.id), true).await;
    job.check_failure(&job.abandon().await, &before, job.owner)
        .await;
    let failed = job.stored().await;
    assert_eq!(job.abandon().await.status, StatusCode::CONFLICT);
    assert_eq!(job.stored().await, failed);
    assert_eq!(job.counts().await, (0, 1, 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn an_ack_that_won_the_race_cannot_be_replaced_by_a_stale_confirmation() {
    let Some(db) = migrated_test_db_or_skip("p309_abandon_terminal").await else {
        return;
    };
    let app = TestApp::new(&db);
    let mut job = Job::new(&app).await;
    job.advance("installed").await;
    let ack = job.report("restarted").await;
    assert_eq!(ack.status, StatusCode::OK, "{}", ack.text);
    let terminal = job.stored().await;
    assert_eq!(terminal["status"], "restarted");
    job.stopped().await;
    job.recovery(None, false).await;
    assert_eq!(job.abandon().await.status, StatusCode::CONFLICT);
    assert_eq!(job.stored().await, terminal);
    assert_eq!(job.counts().await, (0, 0, 0));
    db.cleanup().await.unwrap();
}
