//! AT-S13: real HTTP router, scoped workers and Postgres.
#![allow(clippy::too_many_lines, clippy::similar_names)]
mod p2_07_support;
mod p5_02_support;
mod support;
use atrium_contracts::scopes::Scope;
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use axum::http::{HeaderValue, Method, StatusCode};
use p2_07_support::{
    TestApp, add_membership, bearer_headers, login, seed_account, seed_project, seed_worker,
    send_json,
};
use p5_02_support::{claim_task, create_task, queue_task};
use serde_json::json;
use support::db::migrated_test_db_or_skip;
use uuid::Uuid;
async fn create_bound_worker_token(
    pool: &sqlx::PgPool,
    created_by: Uuid,
    project_ids: &[Uuid],
    worker_id: Option<Uuid>,
    scopes: &[&str],
) -> String {
    let generated = generate_token(TokenKind::Agent).expect("agent token");
    let token_id = Uuid::now_v7();
    TokenRepository::new(pool.clone())
        .create_agent_token(&NewAgentToken {
            id: token_id,
            name: "S13 worker token".to_owned(),
            token_hash: generated.token_hash.clone(),
            token_prefix: generated.token_prefix.clone(),
            scopes: scopes
                .iter()
                .map(|scope| Scope::parse(scope).expect("scope"))
                .collect(),
            expires_at: None,
            project_ids: project_ids.to_vec(),
            team_ids: Vec::new(),
            created_by,
            created_at: time::OffsetDateTime::now_utc(),
        })
        .await
        .expect("create agent token");
    if let Some(worker_id) = worker_id {
        sqlx::query("UPDATE agent_tokens SET worker_id = $1 WHERE id = $2")
            .bind(worker_id)
            .bind(token_id)
            .execute(pool)
            .await
            .expect("bind worker token");
    }
    generated.token
}

#[tokio::test]
async fn delayed_quota_reading_requires_the_current_grant_and_lease() {
    let Some(db) = migrated_test_db_or_skip("delayed-quota").await else {
        return;
    };
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(
        time::OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, 10000, clock.clone());
    let pool = &app.pool;
    let owner = seed_account(pool, "quota@example.test", "owner").await;
    let project = seed_project(pool, "quota", owner).await;
    let task = create_task(
        pool,
        project,
        owner,
        atrium_core::TaskKind::Implementation,
        "Quota report",
    )
    .await;
    queue_task(pool, task, owner).await;
    let worker = seed_worker(pool, "quota-worker").await;
    let claim = claim_task(pool, project, worker).await;
    let run = claim.run.as_ref().unwrap().id;
    let token =
        create_bound_worker_token(pool, owner, &[project], Some(worker), &["worker:event"]).await;
    let url = format!("/api/v1/worker/commands/{}/quota", claim.command.id);
    let request = json!({"lease_id":claim.lease_id,"lease_token":claim.lease_token,
        "run_id":run,"edge":"before","boundary":{"at_ms":clock.current().unix_timestamp()*1000,
        "status":"unsupported_provider","readings":[]}});
    for remove in [true, false] {
        let mut editing = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE subscription_quota IN SHARE MODE")
            .execute(editing.as_mut())
            .await
            .unwrap();
        let reply = send_json(
            &app,
            Method::POST,
            &url,
            bearer_headers(&token),
            Some(&request),
        );
        tokio::pin!(reply);
        tokio::select! {
            done=&mut reply => panic!("missing telemetry insert: {}",done.status),
            ()=support::db::wait_for_lock_wait(pool,"INSERT INTO subscription_quota",Some(false),"quota lease") => {}
        }
        if remove {
            sqlx::query(
                "UPDATE agent_tokens SET scopes=ARRAY['worker:register'] WHERE worker_id=$1",
            )
            .bind(worker)
            .execute(editing.as_mut())
            .await
            .unwrap();
        } else {
            clock.advance(time::Duration::minutes(3));
        }
        editing.commit().await.unwrap();
        let response = reply.await;
        assert_eq!(
            response.status,
            StatusCode::CONFLICT,
            "stale worker recorded telemetry"
        );
        assert_eq!(response.body["error"]["code"], "lease_lost");
        assert_eq!(response.body["error"]["retryable"], false);
        assert!(response.body["error"]["details"]["retry_after_ms"].is_null());
        let rows: i64 =
            sqlx::query_scalar("SELECT count(*) FROM subscription_quota WHERE run_id=$1")
                .bind(run)
                .fetch_one(pool)
                .await
                .unwrap();
        assert_eq!(rows, 0);
        sqlx::query("UPDATE agent_tokens SET scopes=ARRAY['worker:*'] WHERE worker_id=$1")
            .bind(worker)
            .execute(pool)
            .await
            .unwrap();
    }
    db.cleanup().await.unwrap();
}

#[allow(clippy::needless_pass_by_value)]
#[tokio::test]
async fn subscription_http() {
    let Some(db) = migrated_test_db_or_skip("subscription_http").await else {
        return;
    };
    let app = TestApp::new(&db, 10000);
    let pool = &app.pool;
    let version: String = sqlx::query_scalar("show server_version")
        .fetch_one(pool)
        .await
        .unwrap();
    assert!(version.starts_with("17."));
    println!("PostgreSQL {version}: exercising quota HTTP");
    let owner = seed_account(pool, "quota@example.test", "owner").await;
    let member = seed_account(pool, "member@example.test", "member").await;
    let project = seed_project(pool, "quota", owner).await;
    let other = seed_project(pool, "other", owner).await;
    add_membership(pool, project, member, "viewer", owner).await;
    let writer = login(&app, "quota@example.test").await;
    let reader = login(&app, "member@example.test").await;
    let path = format!("/api/v1/projects/{project}/quota");
    let foreign = format!("/api/v1/projects/{other}/quota");
    assert_eq!(
        send_json(&app, Method::GET, &path, reader.read_headers(), None)
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        send_json(&app, Method::GET, &foreign, reader.read_headers(), None)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    let now =
        i64::try_from(time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000).unwrap();
    let team = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO teams (id, project_id, name, slug) VALUES ($1,$2,'Isolated','isolated')",
    )
    .bind(team)
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    let mut runs = Vec::new();
    let mut leases = Vec::new();
    for n in 0..5 {
        let task = create_task(
            pool,
            project,
            owner,
            atrium_core::TaskKind::Implementation,
            "Quota fixture",
        )
        .await;
        if n == 0 {
            sqlx::query("update tasks set role_key='orchestrator' where id=$1")
                .bind(task)
                .execute(pool)
                .await
                .unwrap();
        }
        queue_task(pool, task, owner).await;
        let worker = seed_worker(pool, &format!("quota-{n}")).await;
        let claim = claim_task(pool, project, worker).await;
        let run = claim.run.as_ref().unwrap().id;
        runs.push(run);
        let model = if n >= 3 {
            "opencode-go/fixture"
        } else {
            "openai/gpt"
        };
        sqlx::query("update runs set dispatched_model=$2,dispatched_reviewer_model=$2 where id=$1")
            .bind(run)
            .bind(model)
            .execute(pool)
            .await
            .unwrap();
        let token =
            create_bound_worker_token(pool, owner, &[project], Some(worker), &["worker:events"])
                .await;
        let mut headers = bearer_headers(&token);
        headers.insert("x-atrium-protocol", HeaderValue::from_static("1"));
        let route = format!("/api/v1/worker/commands/{}/quota", claim.command.id);
        let start = now - 5000 + n.min(3) * 1000;
        let mut report =
            json!({"lease_id":claim.lease_id,"lease_token":claim.lease_token,"run_id":run});
        for (edge, t, used) in [("before", start, 1000), ("after", start + 500, 1200)] {
            let used = if n < 3 { used + n * 200 } else { used };
            let reading = json!({"used_bp":used,"step_bp":100,"window":"rolling","observed_ms":t,"reset_ms":now+1_000_000});
            report["edge"] = json!(edge);
            report["boundary"] = json!({"at_ms":t,"status":"unsupported_provider","readings":[]});
            if n >= 3 {
                report["boundary"] = json!({"at_ms":t,"status":"available","readings":[reading]});
            }
            let post = || send_json(&app, Method::POST, &route, headers.clone(), Some(&report));
            let (r, s) = tokio::join!(post(), post());
            for res in [r, s] {
                assert_eq!(res.status, StatusCode::OK, "{}", res.text);
                assert!(!res.text.contains(&claim.lease_token));
            }
            if n == 0 && edge == "before" {
                // Replaying an existing reading still requires the live grant.
                let mut lock = pool.begin().await.unwrap();
                sqlx::query("SELECT id FROM agent_tokens WHERE worker_id=$1 FOR KEY SHARE")
                    .bind(worker)
                    .fetch_one(lock.as_mut())
                    .await
                    .unwrap();
                let busy = post().await;
                assert_eq!(busy.status, StatusCode::CONFLICT);
                assert_eq!(busy.body["error"]["code"], "conflict");
                assert_eq!(busy.body["error"]["retryable"], true);
                assert_eq!(busy.body["error"]["details"]["retry_after_ms"], 40);
                let mut changed = report.clone();
                changed["boundary"]["at_ms"] = json!(t - 1);
                let conflict =
                    send_json(&app, Method::POST, &route, headers.clone(), Some(&changed)).await;
                assert_eq!(conflict.status, StatusCode::CONFLICT);
                assert_eq!(conflict.body["error"]["retryable"], false);
                assert!(conflict.body["error"]["details"]["retry_after_ms"].is_null());
                lock.rollback().await.unwrap();
                assert_eq!(post().await.status, StatusCode::OK);
            }
            if n < 3 {
                let mut manual = json!({"run_id":run,"edge":edge,"reading":reading});
                for (uri, h, expected) in [
                    (&path, reader.mutation_headers(), StatusCode::FORBIDDEN),
                    (&path, writer.read_headers(), StatusCode::FORBIDDEN),
                    (&foreign, writer.mutation_headers(), StatusCode::NOT_FOUND),
                    (&path, writer.mutation_headers(), StatusCode::OK),
                    (&path, writer.mutation_headers(), StatusCode::OK),
                ] {
                    let res = send_json(&app, Method::POST, uri, h, Some(&manual)).await;
                    assert_eq!(res.status, expected, "{}", res.text);
                }
                manual["reading"]["window"] = json!("weekly");
                if edge == "after" {
                    manual["reading"]["reset_ms"] = json!(now + 2_000_000);
                }
                if n != 1 || edge == "before" {
                    assert_eq!(
                        send_json(
                            &app,
                            Method::POST,
                            &path,
                            writer.mutation_headers(),
                            Some(&manual)
                        )
                        .await
                        .status,
                        StatusCode::OK
                    );
                }
                manual["reading"]["used_bp"] = json!(10001);
                assert!(
                    !send_json(
                        &app,
                        Method::POST,
                        &path,
                        writer.mutation_headers(),
                        Some(&manual)
                    )
                    .await
                    .status
                    .is_success()
                );
            }
        }
        if n == 0 {
            let scoped = p2_07_support::create_pat(
                pool,
                owner,
                &[project],
                &["project:read"],
                true,
                "Quota read",
            )
            .await;
            assert_eq!(
                send_json(&app, Method::GET, &path, bearer_headers(&scoped), None)
                    .await
                    .status,
                StatusCode::OK
            );
            let changed = json!({"run_id":run,"edge":"before","reading":{"window":"rolling","used_bp":1700,"step_bp":100,"observed_ms":start,"reset_ms":now+1_000_000}});
            assert_eq!(
                send_json(
                    &app,
                    Method::POST,
                    &path,
                    bearer_headers(&scoped),
                    Some(&changed)
                )
                .await
                .status,
                StatusCode::FORBIDDEN
            );
            assert_eq!(
                send_json(
                    &app,
                    Method::POST,
                    &path,
                    writer.mutation_headers(),
                    Some(&changed)
                )
                .await
                .status,
                StatusCode::CONFLICT
            );
            for (scope, allowed, status) in [
                ("worker:lease", project, StatusCode::FORBIDDEN),
                ("worker:events", other, StatusCode::NOT_FOUND),
            ] {
                // Only one token can be bound per worker. Exercise changes to that grant.
                sqlx::query("UPDATE agent_tokens SET scopes=ARRAY[$1]::text[] WHERE worker_id=$2")
                    .bind(scope)
                    .bind(worker)
                    .execute(pool)
                    .await
                    .unwrap();
                sqlx::query("UPDATE agent_token_projects SET project_id=$1 WHERE token_id=(SELECT id FROM agent_tokens WHERE worker_id=$2)")
                    .bind(allowed).bind(worker).execute(pool).await.unwrap();
                let res =
                    send_json(&app, Method::POST, &route, headers.clone(), Some(&report)).await;
                assert_eq!(res.status, status, "{}", res.text);
            }
            sqlx::query("UPDATE agent_token_projects SET project_id=$1 WHERE token_id=(SELECT id FROM agent_tokens WHERE worker_id=$2)")
                .bind(project).bind(worker).execute(pool).await.unwrap();
            let mut bad = report.clone();
            bad["lease_token"] = json!("bad-lease");
            assert_eq!(
                send_json(&app, Method::POST, &route, headers.clone(), Some(&bad))
                    .await
                    .status,
                StatusCode::CONFLICT
            );
        }
        if n >= 3 {
            let mut bad = report.clone();
            bad["boundary"]["readings"][0]["used_bp"] = json!(10001);
            let res = send_json(&app, Method::POST, &route, headers.clone(), Some(&bad)).await;
            assert!(!res.status.is_success());
        }
        let mut bad = report.clone();
        bad["raw"] = json!("private_marker");
        let res = send_json(&app, Method::POST, &route, headers.clone(), Some(&bad)).await;
        assert!(!res.status.is_success() && !res.text.contains("private_marker"));
        bad = report.clone();
        bad["run_id"] = json!(Uuid::now_v7());
        assert_eq!(
            send_json(&app, Method::POST, &route, headers.clone(), Some(&bad))
                .await
                .status,
            StatusCode::CONFLICT
        );
        if let Some(h) = leases.first().cloned() {
            assert_eq!(
                send_json(&app, Method::POST, &route, h, Some(&report))
                    .await
                    .status,
                StatusCode::CONFLICT
            );
        }
        leases.push(headers);
        let stored: String = sqlx::query_scalar(
            "select row_to_json(q)::text from subscription_quota q where run_id=$1 limit 1",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .unwrap();
        assert!(!stored.contains(&claim.lease_token) && !stored.contains("private_marker"));
        // Release the single programmer before claiming the next example. Quota
        // boundaries and the accounting history must survive cancellation.
        p5_02_support::cancel_task_service(pool, task, owner, "Quota observations captured").await;
        let terminal: (String, String) = sqlx::query_as(
            "SELECT r.status, c.status FROM runs r JOIN worker_commands c ON c.run_id=r.id WHERE r.id=$1"
        ).bind(run).fetch_one(pool).await.unwrap();
        assert_eq!(terminal, ("cancelled".to_owned(), "cancelled".to_owned()));
    }
    let result = send_json(&app, Method::GET, &path, reader.read_headers(), None).await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    let rows = result.body["windows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(result.body["phases"].as_array().unwrap().len(), 5);
    let phases = result.body["phases"].as_array().unwrap();
    let planning = phases
        .iter()
        .find(|p| p["role"] == "orchestration")
        .unwrap();
    assert_eq!(planning["model"], "openai/gpt");
    assert_eq!(planning["before"]["status"], "unsupported_provider");
    assert_eq!(planning["before"]["readings"].as_array().unwrap().len(), 2);
    assert_eq!(
        phases
            .iter()
            .filter(|p| p["after"]["status"] == "available" && p["model"] == "opencode-go/fixture")
            .count(),
        2
    );
    for r in rows {
        assert_eq!(r["used_bp"], if r["pool"] == "go" { 1200 } else { 1600 });
        if r["pool"] == "shared" && r["window"] == "rolling" {
            assert_eq!(r["samples"], 3);
            assert_eq!(r["typical_bp"], 200);
            assert_eq!(r["orchestration_bp"], 200);
            assert_eq!(r["review_bp"], 400);
        } else {
            assert_eq!(r["samples"], 0);
            assert!(r["review_bp"].is_null());
        }
    }
    check_team_access(&app, owner, project, team, &runs, now).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn partial_go_boundaries_survive_replay_without_synthetic_windows() {
    let db = support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL");
    let app = TestApp::new(&db, 10000);
    let pool = &app.pool;
    let owner = seed_account(pool, "quota@example.test", "owner").await;
    let project = seed_project(pool, "partial-go", owner).await;
    let reader = login(&app, "quota@example.test").await;
    let path = format!("/api/v1/projects/{project}/quota");
    let read = || send_json(&app, Method::GET, &path, reader.read_headers(), None);
    let now = time::OffsetDateTime::now_utc().unix_timestamp() * 1000;
    let worker = seed_worker(pool, "partial-go").await;
    let token =
        create_bound_worker_token(pool, owner, &[project], Some(worker), &["worker:event"]).await;
    for n in 1..=4 {
        let task = create_task(
            pool,
            project,
            owner,
            atrium_core::TaskKind::Implementation,
            "Go review",
        )
        .await;
        queue_task(pool, task, owner).await;
        let claim = claim_task(pool, project, worker).await;
        let run = claim.run.as_ref().unwrap().id;
        sqlx::query("UPDATE runs SET dispatched_reviewer_model='opencode-go/fixture' WHERE id=$1")
            .bind(run)
            .execute(pool)
            .await
            .unwrap();
        let route = format!("/api/v1/worker/commands/{}/quota", claim.command.id);
        let start = now - 5000 + n * 1000;
        let mut reports = Vec::new();
        for (edge, t, delta) in [("before", start, 0), ("after", start + 500, n * 100)] {
            let mut readings = Vec::new();
            if n != 4 || edge == "before" {
                readings.push(json!({"window":"rolling","used_bp":n*500+delta,
                    "step_bp":1,"observed_ms":t,"reset_ms":now+60_000}));
            }
            readings.push(json!({"window":"weekly","used_bp":n*1000+delta*2,
                "step_bp":1,"observed_ms":t,"reset_ms":now+120_000}));
            reports.push(json!({"lease_id":claim.lease_id,"lease_token":claim.lease_token,
                "run_id":run,"edge":edge,"boundary":{"at_ms":t,"status":"available","readings":readings}}));
        }
        let mut original = None;
        for _ in 0..2 {
            for report in &reports {
                let res = send_json(
                    &app,
                    Method::POST,
                    &route,
                    bearer_headers(&token),
                    Some(report),
                )
                .await;
                assert_eq!(res.status, StatusCode::OK, "{}", res.text);
            }
            let stored: Vec<serde_json::Value> = sqlx::query_scalar(
                "SELECT boundary FROM subscription_quota WHERE run_id=$1 ORDER BY after_phase",
            )
            .bind(run)
            .fetch_all(pool)
            .await
            .unwrap();
            assert_eq!(
                stored,
                [
                    reports[0]["boundary"].clone(),
                    reports[1]["boundary"].clone()
                ]
            );
            let view = read().await;
            assert_eq!(view.status, StatusCode::OK);
            let phase = view.body["phases"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["run_id"] == json!(run))
                .unwrap();
            assert_eq!(phase["before"], stored[0]);
            assert_eq!(phase["after"], stored[1]);
            if let Some(first) = original.replace(view.body) {
                assert_eq!(Some(first), original);
            }
        }
        p5_02_support::cancel_task_service(pool, task, owner, "Go observations captured").await;
    }
    let view = read().await;
    assert_eq!(view.status, StatusCode::OK);
    let windows = view.body["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 2, "monthly was never observed");
    // Missing final rolling reading leaves the last real snapshot and three complete tasks.
    for (key, used, total, median, samples) in [
        ("rolling", 2000, 600, 200, 3),
        ("weekly", 4800, 2000, 500, 4),
    ] {
        let w = windows.iter().find(|w| w["window"] == key).unwrap();
        assert_eq!(w["pool"], "go");
        assert_eq!(w["automatic"], true);
        assert_eq!(w["used_bp"], used);
        assert_eq!(w["review_bp"], total);
        assert_eq!(w["orchestration_bp"], serde_json::Value::Null);
        assert_eq!(w["typical_bp"], median);
        assert_eq!(w["samples"], samples);
        assert_eq!(w["excluded"], 4 - samples);
    }
    db.cleanup().await.unwrap();
}

async fn check_team_access(
    app: &TestApp,
    owner: Uuid,
    project: Uuid,
    team: Uuid,
    runs: &[Uuid],
    now: i64,
) {
    // The first two runs belong to the allowed team. The next two were moved
    // into it but carry independent historical agent or reviewer teams.
    sqlx::query(
        "UPDATE tasks SET team_id=$2 WHERE id IN (SELECT task_id FROM runs WHERE id=ANY($1))",
    )
    .bind(&runs[..4])
    .bind(team)
    .execute(&app.pool)
    .await
    .unwrap();
    let original: Uuid =
        sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    for (i, run) in runs.iter().take(4).enumerate() {
        sqlx::query("UPDATE runs SET agent_team_id=$2,reviewer_team_id=$3 WHERE id=$1")
            .bind(run)
            .bind(if i == 2 { original } else { team })
            .bind(if i == 3 { original } else { team })
            .execute(&app.pool)
            .await
            .unwrap();
    }
    let pat = generate_token(TokenKind::Pat).unwrap();
    TokenRepository::new(app.pool.clone())
        .create_pat(&atrium_server::tokens::NewPat {
            id: Uuid::now_v7(),
            account_id: owner,
            name: "Team quota".into(),
            token_hash: pat.token_hash,
            token_prefix: pat.token_prefix,
            scopes: ["project:read", "project:write"]
                .into_iter()
                .map(|s| Scope::parse(s).unwrap())
                .collect(),
            project_ids: vec![project],
            team_ids: vec![team],
            read_only: false,
            expires_at: None,
            created_at: time::OffsetDateTime::now_utc(),
        })
        .await
        .unwrap();
    let path = format!("/api/v1/projects/{project}/quota");
    let read = || send_json(app, Method::GET, &path, bearer_headers(&pat.token), None);
    for run in &runs[2..] {
        let forbidden = json!({"run_id":run,"edge":"before","reading":{"window":"monthly","used_bp":500,"step_bp":100,"observed_ms":now-5000,"reset_ms":now+1_000_000}});
        let response = send_json(
            app,
            Method::POST,
            &path,
            bearer_headers(&pat.token),
            Some(&forbidden),
        )
        .await;
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", response.text);
    }
    let result = read().await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    assert_eq!(result.body["phases"].as_array().unwrap().len(), 2);
    for id in &runs[2..] {
        assert!(!result.text.contains(&id.to_string()));
    }
    assert!(!result.text.contains("opencode-go/fixture"));
    let windows = result.body["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 2);
    let rolling = windows
        .iter()
        .find(|row| row["window"] == "rolling")
        .unwrap();
    assert_eq!(rolling["used_bp"], 1400);
    assert_eq!(rolling["samples"], 2);
    assert!(rolling["typical_bp"].is_null());
    assert_eq!(rolling["review_bp"], 200);
    assert_eq!(rolling["orchestration_bp"], 200);
    {
        let run = runs[0];
        let input = json!({"run_id":run,"edge":"before","reading":{"window":"monthly","used_bp":500,"step_bp":100,"observed_ms":now-5000,"reset_ms":now+1_000_000}});
        let response = send_json(
            app,
            Method::POST,
            &path,
            bearer_headers(&pat.token),
            Some(&input),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    let saved: Vec<Uuid> = sqlx::query_scalar(
        "SELECT run_id FROM subscription_quota_manual WHERE window_key='monthly'",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(saved, vec![runs[0]]);
    assert_eq!(read().await.body["windows"].as_array().unwrap().len(), 3);
}
