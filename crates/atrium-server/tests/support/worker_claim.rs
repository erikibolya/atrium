//! Exercise the HTTP authorization / worker capacity race against PostgreSQL.
use crate::support::db::{wait_for_lock_wait, wait_for_row_waiter};
use atrium_server::auth::ManualClock;
use atrium_server::supervisor::SupervisorService;
use atrium_server::tokens::{TokenKind, TokenRepository, generate_token};
use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

enum Edit {
    Projects,
    Teams,
    ClaimScope,
    Drain,
    CommandKinds,
    Heartbeat,
    Status(&'static str),
}

/// Every call starts with a valid worker and the same original command. The
/// edit commits after authentication, while the actual claim waits on capacity.
pub async fn check(
    pool: &PgPool,
    clock: &ManualClock,
    project: Uuid,
    worker: Uuid,
    command: Uuid,
    claimed: impl AsyncFn() -> bool,
) {
    let token: Uuid = sqlx::query_scalar("SELECT id FROM agent_tokens WHERE worker_id=$1")
        .bind(worker)
        .fetch_one(pool)
        .await
        .unwrap();
    let team = Uuid::now_v7();
    sqlx::query("INSERT INTO teams (id,project_id,name,slug) VALUES($1,$2,'Isolated','isolated')")
        .bind(team)
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    let supervisor = SupervisorService::new(pool.clone());
    let (capabilities, status): (Value, String) =
        sqlx::query_as("SELECT capabilities,status FROM workers WHERE id=$1")
            .bind(worker)
            .fetch_one(pool)
            .await
            .unwrap();
    let snapshot = async || {
        sqlx::query_scalar::<_, serde_json::Value>(
            "SELECT jsonb_build_array(c.status,c.attempt,c.lease_id,c.worker_id,c.run_id,
                (SELECT count(*) FROM runs),
                (SELECT jsonb_agg(jsonb_build_array(b.id,b.status,b.expires_at) ORDER BY b.id)
                 FROM budget_reservations b WHERE b.project_id=c.project_id))
             FROM worker_commands c WHERE c.id=$1",
        )
        .bind(command)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    let before = snapshot().await;
    assert_eq!(before[0], "queued");
    for edit in [
        Edit::Projects,
        Edit::Teams,
        Edit::ClaimScope,
        Edit::Drain,
        Edit::CommandKinds,
        Edit::Status("draining"),
        Edit::Status("updating"),
        Edit::Status("offline"),
        Edit::Heartbeat,
    ] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM workers WHERE id=$1 FOR NO KEY UPDATE")
            .bind(worker)
            .fetch_one(tx.as_mut())
            .await
            .unwrap();
        let pending = claimed();
        tokio::pin!(pending);
        tokio::select! {
            _=&mut pending => panic!("worker capacity was not checked under lock"),
            ()=wait_for_lock_wait(pool,"FROM workers",Some(false),"worker capacity lock") => {}
        }
        let reason = match edit {
            Edit::Projects => {
                sqlx::query("DELETE FROM agent_token_projects WHERE token_id=$1 AND project_id=$2")
                    .bind(token)
                    .bind(project)
                    .execute(tx.as_mut())
                    .await
                    .unwrap();
                "project access removed"
            }
            Edit::Teams => {
                sqlx::query("INSERT INTO agent_token_teams(token_id,team_id) VALUES($1,$2)")
                    .bind(token)
                    .bind(team)
                    .execute(tx.as_mut())
                    .await
                    .unwrap();
                "team restriction added"
            }
            Edit::ClaimScope => {
                sqlx::query("UPDATE agent_tokens SET scopes=array_remove(scopes,'worker:claim') WHERE id=$1")
                    .bind(token).execute(tx.as_mut()).await.unwrap();
                "claim scope removed"
            }
            Edit::Drain => {
                supervisor
                    .start_deploy_drain(OffsetDateTime::now_utc(), None, None, None)
                    .await
                    .unwrap();
                "deploy started"
            }
            Edit::CommandKinds => {
                sqlx::query("UPDATE workers SET capabilities=jsonb_set(capabilities,'{command_kinds}','[\"worker.update\"]') WHERE id=$1")
                    .bind(worker).execute(tx.as_mut()).await.unwrap();
                "advertised command kind removed"
            }
            Edit::Heartbeat => {
                // Recovery skips this busy worker. The claim must still
                // enforce the heartbeat deadline once the row is unlocked.
                sqlx::query("UPDATE workers SET last_heartbeat_at=$2 WHERE id=$1")
                    .bind(worker)
                    .bind(clock.current() - time::Duration::minutes(5))
                    .execute(tx.as_mut())
                    .await
                    .unwrap();
                "heartbeat elapsed"
            }
            Edit::Status(state) => {
                sqlx::query("UPDATE workers SET status=$2 WHERE id=$1")
                    .bind(worker)
                    .bind(state)
                    .execute(tx.as_mut())
                    .await
                    .unwrap();
                state
            }
        };
        tx.commit().await.unwrap();
        assert!(!pending.await, "command dispatched after {reason}");
        assert_eq!(before, snapshot().await, "state changed after {reason}");
        match edit {
            Edit::Projects => {
                sqlx::query("INSERT INTO agent_token_projects(token_id,project_id) VALUES($1,$2)")
                    .bind(token)
                    .bind(project)
                    .execute(pool)
                    .await
                    .unwrap();
            }
            Edit::Teams => {
                sqlx::query("DELETE FROM agent_token_teams WHERE token_id=$1 AND team_id=$2")
                    .bind(token)
                    .bind(team)
                    .execute(pool)
                    .await
                    .unwrap();
            }
            Edit::ClaimScope => {
                sqlx::query("UPDATE agent_tokens SET scopes=array_append(scopes,'worker:claim') WHERE id=$1")
                    .bind(token).execute(pool).await.unwrap();
            }
            Edit::Drain => {
                supervisor
                    .resume_deploy_drain(OffsetDateTime::now_utc(), None)
                    .await
                    .unwrap();
            }
            Edit::CommandKinds | Edit::Status(_) => {
                sqlx::query("UPDATE workers SET capabilities=$2,status=$3 WHERE id=$1")
                    .bind(worker)
                    .bind(&capabilities)
                    .bind(&status)
                    .execute(pool)
                    .await
                    .unwrap();
            }
            Edit::Heartbeat => {
                sqlx::query("UPDATE workers SET last_heartbeat_at=$2 WHERE id=$1")
                    .bind(worker)
                    .bind(clock.current() - time::Duration::seconds(297))
                    .execute(pool)
                    .await
                    .unwrap();
            }
        }
    }
    let late = crate::support::db::during_write(pool, "audit_events", claimed(), async {
        clock.advance(time::Duration::seconds(3));
    })
    .await;
    assert!(!late, "heartbeat expired during the claim");
    assert_eq!(
        before,
        snapshot().await,
        "a stale claim changed the command or its funding"
    );
    sqlx::query("UPDATE workers SET last_heartbeat_at=$2 WHERE id=$1")
        .bind(worker)
        .bind(clock.current())
        .execute(pool)
        .await
        .unwrap();
    let mut deploying = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM supervisor_state WHERE id=1 FOR UPDATE")
        .fetch_one(deploying.as_mut())
        .await
        .unwrap();
    assert!(
        !tokio::time::timeout(std::time::Duration::from_secs(3), claimed())
            .await
            .expect("worker waited in reverse order for the supervisor")
    );
    deploying.rollback().await.unwrap();
    assert_eq!(before, snapshot().await);
    assert!(claimed().await, "access restored but queue stopped");
    let after = snapshot().await;
    assert_eq!(after[0], "running");
    assert_eq!(after[1], 1);
    assert_eq!(after[3], serde_json::json!(worker));
}

#[derive(Clone, Copy, Debug)]
pub enum Delivery {
    Renewal,
    Events,
    Result,
    Heartbeat,
    PaidResult,
    PaidGrant,
    ExpiringHold,
}

impl Delivery {
    fn request(self, worker: Uuid, command: &Value) -> (String, Value) {
        let id = command["command_id"].as_str().unwrap();
        let lease = command["lease_id"].as_str().unwrap();
        let secret = &command["lease_token"];
        let issued = &command["issued_at"];
        match self {
            Self::Renewal | Self::ExpiringHold => (
                format!("/api/v1/worker/leases/{lease}/extend"),
                json!({"worker_id":worker,"lease_token":secret,"extend_ms":60000}),
            ),
            Self::Events => (
                format!("/api/v1/worker/commands/{id}/events"),
                json!({"worker_id":worker,"lease_id":lease,"lease_token":secret,
                    "events":[{"worker_seq":1,"type":"run.progress","occurred_at":issued,
                    "payload":{"percent":30}}]}),
            ),
            Self::Heartbeat => (
                "/api/v1/worker/heartbeat".into(),
                json!({"worker_id":worker,"status":"busy",
                    "active_leases":[{"command_id":id,"lease_id":lease,"progress":0.0,"started_at":issued}],
                    "load":{"used_slots":1,"capacity_slots":1},"version":"0.2.0",
                    "build_commit":"delivery-test","capabilities_digest":"sha256:fixture"}),
            ),
            Self::Result | Self::PaidResult | Self::PaidGrant => (
                format!("/api/v1/worker/commands/{id}/result"),
                json!({"worker_id":worker,"lease_id":lease,"lease_token":secret,
                    "idempotency_key":format!("result:{id}:1"),
                    "started_at":issued,"finished_at":issued,"status":"failed","artifacts":[],
                    "error":{"code":"opencode_offline","classification":"infrastructure",
                    "retryable":true,"message":"No runtime","details":{"model_session_started":false}}}),
            ),
        }
    }
}

// Neither the live completion hook nor the late accounting path may retain a
// charge made after the reporting credential ceased to authorize that project.
async fn delayed_paid_grant(
    pool: &PgPool,
    clock: &ManualClock,
    id: Uuid,
    post: impl AsyncFn() -> (StatusCode, Value),
) {
    let (token, project, scopes): (Uuid,Uuid,Vec<String>) = sqlx::query_as(
        "SELECT a.id,c.project_id,a.scopes FROM worker_commands c JOIN agent_tokens a ON a.worker_id=c.worker_id WHERE c.id=$1"
    ).bind(id).fetch_one(pool).await.unwrap();
    let snapshot = async || {
        sqlx::query_scalar::<_,Value>(
        "SELECT jsonb_build_array(c.status,c.result IS NULL,c.finished_at,r.id,r.status,r.expires_at,r.spend_entry_id,
             (SELECT count(*) FROM spend_ledger),(SELECT count(*) FROM audit_events WHERE action='budget.spend_recorded'),
             (SELECT count(*) FROM worker_commands),(SELECT count(*) FROM events WHERE project_id=c.project_id))
           FROM worker_commands c JOIN budget_reservations r ON r.project_id=c.project_id WHERE c.id=$1"
    ).bind(id).fetch_one(pool).await.unwrap()
    };
    let before = snapshot().await;
    for late in [false, true] {
        if late {
            clock.advance(time::Duration::minutes(3));
        }
        for edit in ["scope", "project", "expiry"] {
            let expires = clock.current() + time::Duration::seconds(2);
            sqlx::query("UPDATE agent_tokens SET scopes=$2,expires_at=$3 WHERE id=$1")
                .bind(token)
                .bind(&scopes)
                .bind((edit == "expiry").then_some(expires))
                .execute(pool)
                .await
                .unwrap();
            let mut editing = pool.begin().await.unwrap();
            sqlx::query("SELECT id FROM budget_reservations WHERE project_id=$1 FOR UPDATE")
                .bind(project)
                .fetch_one(editing.as_mut())
                .await
                .unwrap();
            let pending = post();
            tokio::pin!(pending);
            tokio::select! {
                (status, _)=&mut pending => panic!("missing accounting lock: {status}"),
                ()=wait_for_row_waiter(&mut editing, "delayed billing grant") => {}
            }
            match edit {
                "scope" => {
                    sqlx::query("UPDATE agent_tokens SET scopes=array_remove(scopes,'worker:result') WHERE id=$1")
                        .bind(token).execute(editing.as_mut()).await.unwrap();
                }
                "project" => {
                    sqlx::query(
                        "DELETE FROM agent_token_projects WHERE token_id=$1 AND project_id=$2",
                    )
                    .bind(token)
                    .bind(project)
                    .execute(editing.as_mut())
                    .await
                    .unwrap();
                }
                _ => clock.advance(time::Duration::seconds(2)),
            }
            editing.commit().await.unwrap();
            let (status, response) = pending.await;
            assert_eq!(status, StatusCode::CONFLICT, "{edit} late={late}");
            assert_eq!(response["error"]["code"], "lease_lost");
            assert_eq!(
                snapshot().await,
                before,
                "{edit} late={late} changed assignment or charges"
            );
            if edit == "project" {
                sqlx::query("INSERT INTO agent_token_projects(token_id,project_id) VALUES($1,$2)")
                    .bind(token)
                    .bind(project)
                    .execute(pool)
                    .await
                    .unwrap();
            }
        }
    }
    sqlx::query("UPDATE agent_tokens SET expires_at=NULL WHERE id=$1")
        .bind(token)
        .execute(pool)
        .await
        .unwrap();
    for _ in 0..2 {
        assert_eq!(post().await.0, StatusCode::CONFLICT);
    }
    let measured: (i64,i64,i64) = sqlx::query_as(
        "SELECT count(*),sum(cost_micros)::bigint,sum(tokens_in+tokens_out)::bigint FROM spend_ledger"
    ).fetch_one(pool).await.unwrap();
    assert_eq!(measured, (1, 25, 50));
    let after = snapshot().await;
    assert_eq!(after[0], "running");
    assert_eq!(after[1], true);
}

// Delivery has already locked the command. Expiry of the admission during a
// second lock wait must never be hidden by extending the hold in place.
async fn delayed_funding(
    pool: &PgPool,
    clock: &ManualClock,
    id: Uuid,
    paid: bool,
    post: impl AsyncFn() -> (StatusCode, Value),
) {
    let expires = clock.current() + time::Duration::seconds(5);
    let reservation: Uuid = sqlx::query_scalar(
        "UPDATE budget_reservations SET expires_at=$2 WHERE status='active'
            AND project_id=(SELECT project_id FROM worker_commands WHERE id=$1) RETURNING id",
    )
    .bind(id)
    .bind(expires)
    .fetch_one(pool)
    .await
    .unwrap();
    let mut editing = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM budget_reservations WHERE id=$1 FOR UPDATE")
        .bind(reservation)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let pending = post();
    tokio::pin!(pending);
    tokio::select! {
        (status, _)=&mut pending => panic!("missing accounting lock: {status}"),
        ()=wait_for_row_waiter(&mut editing, "delivery accounting") => {}
    }
    clock.advance(time::Duration::seconds(if paid { 125 } else { 6 }));
    editing.rollback().await.unwrap();
    let assert_lost = |(status, response): (StatusCode, Value)| {
        assert_eq!(
            status,
            StatusCode::CONFLICT,
            "operation survived an expired lease or reservation"
        );
        assert_eq!(response["error"]["code"], "lease_lost");
    };
    assert_lost(pending.await);
    let settled: bool =
        sqlx::query_scalar("SELECT status <> 'active' FROM budget_reservations WHERE id=$1")
            .bind(reservation)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(
        settled,
        "expired hold was only released on a second request"
    );
    assert_lost(post().await);
    let (unchanged,status,entries,cost,tokens):(bool,String,i64,i64,i64) = sqlx::query_as(
        "SELECT c.status='running' AND c.result IS NULL AND c.lease_expires_at=c.claimed_at+interval '120 seconds'
                  AND r.expires_at=$3 AND c.attempt=1 AND c.finished_at IS NULL,
                r.status,(SELECT count(*) FROM spend_ledger),
                (SELECT COALESCE(sum(cost_micros),0)::bigint FROM spend_ledger),
                (SELECT COALESCE(sum(tokens_in+tokens_out),0)::bigint FROM spend_ledger)
             FROM worker_commands c JOIN budget_reservations r ON r.project_id=c.project_id
            WHERE c.id=$1 AND r.id=$2"
    ).bind(id).bind(reservation).bind(expires).fetch_one(pool).await.unwrap();
    assert!(
        unchanged,
        "expired work changed the command or extended a reservation"
    );
    if paid {
        assert_eq!((entries, cost, tokens), (1, 25, 50));
        assert_ne!(status, "active");
    } else {
        assert_eq!((entries, cost, tokens), (0, 0, 0));
        assert_eq!(status, "released");
    }
}

async fn delayed_heartbeat(
    pool: &PgPool,
    worker: Uuid,
    id: Uuid,
    post: impl AsyncFn() -> (StatusCode, Value),
) {
    let (status, reply) = post().await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reply["cancel_requested"], json!([]));
    let mut edit = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM workers WHERE id=$1 FOR NO KEY UPDATE")
        .bind(worker)
        .fetch_one(edit.as_mut())
        .await
        .unwrap();
    let pending = post();
    tokio::pin!(pending);
    tokio::select! {
        (status, _)=&mut pending => panic!("heartbeat skipped worker lock: {status}"),
        ()=wait_for_lock_wait(pool,"FROM workers",Some(false),"worker heartbeat") => {}
    }
    sqlx::query("DELETE FROM agent_token_projects WHERE token_id IN (SELECT id FROM agent_tokens WHERE worker_id=$1)")
        .bind(worker).execute(edit.as_mut()).await.unwrap();
    edit.commit().await.unwrap();
    let (status, reply) = pending.await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        reply["cancel_requested"],
        json!([id]),
        "worker still running after access removal"
    );
    let active: bool = sqlx::query_scalar(
        "SELECT status='running' AND result IS NULL FROM worker_commands WHERE id=$1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        active,
        "a heartbeat cannot settle or cancel the durable command"
    );
}

// Each operation starts with a live lease and a valid project credential.
// The request has passed its middleware and is waiting for the command lock.
pub async fn delayed_delivery(
    pool: &PgPool,
    clock: &ManualClock,
    worker: Uuid,
    command: &Value,
    delivery: Delivery,
    post: impl AsyncFn(&str, &Value) -> (StatusCode, Value),
) {
    let id: Uuid = serde_json::from_value(command["command_id"].clone()).unwrap();
    let (path, mut body) = delivery.request(worker, command);
    if matches!(delivery, Delivery::Heartbeat) {
        return delayed_heartbeat(pool, worker, id, async || post(&path, &body).await).await;
    }
    if matches!(
        delivery,
        Delivery::PaidResult | Delivery::PaidGrant | Delivery::ExpiringHold
    ) {
        let paid = !matches!(delivery, Delivery::ExpiringHold);
        if paid {
            body["error"]["details"] = json!({"model_session_started":true});
            body["usage"] = json!({"input_tokens":40,"output_tokens":10,"cost_micros":25});
        }
        if matches!(delivery, Delivery::PaidGrant) {
            return delayed_paid_grant(pool, clock, id, async || post(&path, &body).await).await;
        }
        return delayed_funding(pool, clock, id, paid, async || post(&path, &body).await).await;
    }
    let snapshot = async || {
        sqlx::query_scalar::<_, Value>(
            "SELECT jsonb_build_array(c.status,c.attempt,c.lease_expires_at,c.lease_renewed_at,
                    c.updated_at,c.result IS NULL,
                    (SELECT count(*) FROM events WHERE command_id=c.id AND worker_seq IS NOT NULL),
                    (SELECT jsonb_agg(jsonb_build_array(b.id,b.status,b.expires_at) ORDER BY b.id)
                     FROM budget_reservations b WHERE b.project_id=c.project_id))
               FROM worker_commands c WHERE c.id=$1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    let before = snapshot().await;
    assert_eq!(before[0], "running");
    let (token, project, scopes, initial_hash,initial_prefix): (Uuid,Uuid,Vec<String>,String,String) = sqlx::query_as(
        "SELECT a.id,c.project_id,a.scopes,a.token_hash,a.token_prefix FROM agent_tokens a JOIN worker_commands c ON a.worker_id=c.worker_id
           WHERE c.id=$1"
    ).bind(id).fetch_one(pool).await.unwrap();
    let needed = match delivery {
        Delivery::Renewal => "worker:lease",
        Delivery::Events => "worker:events",
        Delivery::Result => "worker:result",
        _ => unreachable!(),
    };
    // Busy is a rolled-back request, distinct from a lost lease. The
    // identical batch/result/extension can still be submitted after release.
    let mut lock = pool.begin().await.unwrap();
    sqlx::query("SELECT project_id FROM agent_token_projects WHERE token_id=$1 AND project_id=$2 FOR UPDATE")
        .bind(token).bind(project).fetch_one(lock.as_mut()).await.unwrap();
    let (status, response) =
        tokio::time::timeout(std::time::Duration::from_secs(5), post(&path, &body))
            .await
            .expect("grant contention must not stall delivery");
    lock.commit().await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(response["error"]["code"], "conflict");
    assert_eq!(
        snapshot().await,
        before,
        "committed {delivery:?} with a busy grant"
    );
    assert_eq!(
        response["error"]["retryable"], true,
        "busy {delivery:?}: {}",
        response["error"]["message"]
    );
    assert!(
        response["error"]["details"]["retry_after_ms"]
            .as_u64()
            .is_some_and(|ms| (1..=1000).contains(&ms))
    );
    let team = Uuid::now_v7();
    sqlx::query("INSERT INTO teams (id,project_id,name,slug) VALUES($1,$2,'Isolated','isolated')")
        .bind(team)
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    for edit in ["revoke", "scope", "rotate", "team", "expire"] {
        let mut editing = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM worker_commands WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_one(editing.as_mut())
            .await
            .unwrap();
        let pending = post(&path, &body);
        tokio::pin!(pending);
        tokio::select! {
            (status, _)=&mut pending => panic!("missing command lock for {delivery:?}: {status}"),
            ()=wait_for_lock_wait(pool,"FROM worker_commands",Some(false),"worker delivery") => {}
        }
        match edit {
            "revoke" => {
                sqlx::query("DELETE FROM agent_token_projects WHERE token_id=$1 AND project_id=$2")
                    .bind(token)
                    .bind(project)
                    .execute(editing.as_mut())
                    .await
                    .unwrap();
            }
            "scope" => {
                sqlx::query("UPDATE agent_tokens SET scopes=array_remove(scopes,$2) WHERE id=$1")
                    .bind(token)
                    .bind(needed)
                    .execute(editing.as_mut())
                    .await
                    .unwrap();
            }
            "rotate" => {
                let fresh = generate_token(TokenKind::Agent).unwrap();
                TokenRepository::replace_agent_token_secret_in_tx(
                    &mut editing,
                    token,
                    &fresh.token_hash,
                    &fresh.token_prefix,
                    clock.current(),
                )
                .await
                .unwrap();
            }
            "team" => {
                sqlx::query("INSERT INTO agent_token_teams(token_id,team_id) VALUES($1,$2)")
                    .bind(token)
                    .bind(team)
                    .execute(editing.as_mut())
                    .await
                    .unwrap();
            }
            _ => clock.advance(time::Duration::minutes(3)),
        }
        editing.commit().await.unwrap();
        let (status, response) = pending.await;
        assert_eq!(
            status,
            StatusCode::CONFLICT,
            "{delivery:?} accepted after {edit}"
        );
        assert_eq!(response["error"]["code"], "lease_lost");
        assert_eq!(response["error"]["retryable"], false);
        assert_eq!(
            before,
            snapshot().await,
            "persisted {delivery:?} after {edit}"
        );
        match edit {
            "revoke" => {
                sqlx::query("INSERT INTO agent_token_projects(token_id,project_id) VALUES($1,$2)")
                    .bind(token)
                    .bind(project)
                    .execute(pool)
                    .await
                    .unwrap();
            }
            "scope" => {
                sqlx::query("UPDATE agent_tokens SET scopes=$2 WHERE id=$1")
                    .bind(token)
                    .bind(&scopes)
                    .execute(pool)
                    .await
                    .unwrap();
            }
            "rotate" => {
                let mut restore = pool.begin().await.unwrap();
                TokenRepository::replace_agent_token_secret_in_tx(
                    &mut restore,
                    token,
                    &initial_hash,
                    &initial_prefix,
                    clock.current(),
                )
                .await
                .unwrap();
                restore.commit().await.unwrap();
            }
            "team" => {
                sqlx::query("DELETE FROM agent_token_teams WHERE token_id=$1 AND team_id=$2")
                    .bind(token)
                    .bind(team)
                    .execute(pool)
                    .await
                    .unwrap();
            }
            _ => {}
        }
    }
    let (status, response) = post(&path, &body).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "expired {delivery:?} accepted on retry"
    );
    assert_eq!(response["error"]["code"], "lease_lost");
    assert_eq!(before, snapshot().await);
}
