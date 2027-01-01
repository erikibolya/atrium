use super::*;
use serde_json::Value;

const START: &str = "2026-03-28T10:05:00.000Z";
const BEFORE: &str = "2026-03-28T09:50:00.000Z";

async fn setup(app: &TestApp) -> (p7_03_support::Session, Uuid, Uuid, Uuid) {
    let email = "report-owner@example.test";
    let owner = seed_account(&app.pool, email, "owner").await;
    let project = seed_project(&app.pool, "report-window", "Report", owner).await;
    let actor = login(app, email).await;
    create_once_schedule(app, &actor, project, "Report window", START, 30, 0).await;
    autonomy::tick(&app.pool, dt(START)).await.unwrap();
    let session = sqlx::query_scalar("SELECT id FROM autonomy_sessions WHERE project_id=$1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    app.set_now(dt("2026-03-28T10:15:00.000Z"));
    (actor, owner, project, session)
}

async fn finish(
    app: &TestApp,
    actor: &p7_03_support::Session,
    project: Uuid,
    session: Uuid,
) -> Value {
    let end = dt("2026-03-28T10:35:00.000Z");
    app.set_now(end);
    autonomy::tick(&app.pool, end).await.unwrap();
    let response = send(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/autonomy/sessions/{session}/report?version=1"),
        actor.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let stored: Value =
        sqlx::query_scalar("SELECT report FROM autonomy_reports WHERE session_id=$1 AND version=1")
            .bind(session)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(response.body["report"], stored);
    assert_eq!(stored["schema"], "autonomy-report/v1");
    stored
}

async fn fill_page(app: &TestApp, project: Uuid, session: Uuid) {
    sqlx::query(
        "WITH page AS (
           INSERT INTO tasks (id, project_id, title, kind, status, autonomy_session_id, created_at)
           SELECT gen_random_uuid(), $1, 'Page '||n, 'implementation', 'review', $2,
                  '2026-03-28 10:05Z'::timestamptz + n * interval '1 second'
           FROM generate_series(1,200) n RETURNING id, created_at
         )
         INSERT INTO runs (id, task_id, attempt_number, status, created_at)
         SELECT gen_random_uuid(), id, 1, 'waiting_for_approval', created_at FROM page",
    )
    .bind(project)
    .bind(session)
    .execute(&app.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn decision_beyond_page_persists_and_replays() {
    let db = support::db::TestDatabase::create_migrated().await.unwrap();
    let app = TestApp::new(&db, dt(BEFORE));
    let (actor, _, project, session) = setup(&app).await;
    fill_page(&app, project, session).await;
    let (task, run) = insert_feature(
        &app.pool,
        project,
        session,
        "Beyond page",
        "2026-03-28T10:10:00Z",
    )
    .await;
    let path = format!("/api/v1/projects/{project}/autonomy/sessions/{session}/features");
    let mut decision_id = Value::Null;
    for replayed in [false, true] {
        let response = send_json(
            &app,
            Method::POST,
            &format!("{path}/{task}/decision"),
            actor.mutation_headers(),
            Some(&json!({"decision":"reject","run_id":run,"note":"Missing acceptance criteria."})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["replayed"], replayed);
        let card = &response.body["feature"];
        assert_eq!(card["task_id"], task.to_string());
        assert_eq!(card["run_id"], run.to_string());
        assert_eq!(card["status"], "blocked");
        assert_eq!(card["can_decide"], false);
        if replayed {
            assert_eq!(response.body["review_decision_id"], decision_id);
        } else {
            decision_id = response.body["review_decision_id"].clone();
        }
    }
    let persisted: Vec<Uuid> = sqlx::query_scalar(
        "SELECT d.id FROM review_decisions d JOIN runs r ON r.id=d.run_id JOIN tasks t ON t.id=r.task_id
         WHERE r.id=$1 AND d.source='human' AND r.status='failed' AND t.status='blocked'"
    ).bind(run).fetch_all(&app.pool).await.unwrap();
    assert_eq!(json!(persisted), json!([decision_id]));
    let page = send(&app, Method::GET, &path, actor.read_headers(), None).await;
    let items = page.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 200);
    assert_eq!(items[199]["title"], "Page 200");
    assert_eq!(page.body["has_more"], true);
    let cursor = page.body["next_cursor"].as_str().unwrap();
    let detail = send(
        &app,
        Method::GET,
        path.strip_suffix("/features").unwrap(),
        actor.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.body["features"], page.body["items"]);
    assert_eq!(detail.body["features_next_cursor"], cursor);
    let tail = send(
        &app,
        Method::GET,
        &format!("{path}?cursor={cursor}"),
        actor.read_headers(),
        None,
    )
    .await;
    assert_eq!(tail.status, StatusCode::OK);
    assert_eq!(tail.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(tail.body["items"][0]["task_id"], task.to_string());
    assert_eq!(tail.body["items"][0]["status"], "blocked");
    assert_eq!(
        tail.body["items"][0]["decision"]["review_decision_id"],
        persisted[0].to_string()
    );
    assert_eq!(tail.body["has_more"], false);
    assert!(tail.body.get("next_cursor").is_none());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn feature_cursor_is_session_scoped_and_stable_across_timestamp_ties() {
    let db = support::db::TestDatabase::create_migrated().await.unwrap();
    let app = TestApp::new(&db, dt(BEFORE));
    let (actor, _, project, session) = setup(&app).await;
    let mut ids = Vec::new();
    for label in ["One", "Two", "Three"] {
        let (task, _) = insert_feature(
            &app.pool,
            project,
            session,
            label,
            "2026-03-28T10:06:00.123456Z",
        )
        .await;
        ids.push(task);
    }
    ids.sort_unstable();
    let root = format!("/api/v1/projects/{project}/autonomy/sessions");
    let path = format!("{root}/{session}/features");
    let get = async |url: String| send(&app, Method::GET, &url, actor.read_headers(), None).await;
    let detail = get(format!("{root}/{session}")).await;
    assert_eq!(detail.body["features"].as_array().unwrap().len(), 3);
    assert!(detail.body.get("features_next_cursor").is_none());
    let first = get(format!("{path}?limit=1")).await;
    assert_eq!(first.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(first.body["items"][0]["task_id"], ids[0].to_string());
    assert_eq!(first.body["has_more"], true);
    let cursor = first.body["next_cursor"].as_str().unwrap();
    let next = format!("{path}?limit=2&cursor={cursor}");
    let tail = get(next.clone()).await;
    assert_eq!(tail.body, get(next).await.body);
    assert_eq!(tail.body["items"].as_array().unwrap().len(), 2);
    assert_eq!(tail.body["items"][0]["task_id"], ids[1].to_string());
    assert_eq!(tail.body["items"][1]["task_id"], ids[2].to_string());
    assert_eq!(tail.body["has_more"], false);
    assert!(tail.body.get("next_cursor").is_none());
    for limit in [0, 201] {
        get(format!("{path}?limit={limit}"))
            .await
            .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    get(format!("{path}?cursor=bad"))
        .await
        .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    finish(&app, &actor, project, session).await;
    let later = "2026-03-28T10:45:00.000Z";
    create_once_schedule(&app, &actor, project, "Later", later, 30, 0).await;
    autonomy::tick(&app.pool, dt(later)).await.unwrap();
    let other: Uuid =
        sqlx::query_scalar("SELECT id FROM autonomy_sessions WHERE project_id=$1 AND id<>$2")
            .bind(project)
            .bind(session)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    get(format!("{root}/{other}/features?cursor={cursor}"))
        .await
        .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn feature_decision_session_and_pat_permissions() {
    use p7_03_support::{bearer_headers, create_pat};

    let db = support::db::TestDatabase::create_migrated().await.unwrap();
    let app = TestApp::new(&db, dt(BEFORE));
    let (_, owner, project, session) = setup(&app).await;
    for role in ["member", "manager"] {
        let email = format!("decision-{role}@example.test");
        let account = seed_account(&app.pool, &email, "member").await;
        add_membership(&app.pool, project, account, role, owner).await;
        let actor = login(&app, &email).await;
        let (task, run) = insert_feature(&app.pool, project, session, role, START).await;
        let path = format!(
            "/api/v1/projects/{project}/autonomy/sessions/{session}/features/{task}/decision"
        );
        let body = json!({"decision":"reject","run_id":run,"note":"Missing test"});
        let via_session = send_json(
            &app,
            Method::POST,
            &path,
            actor.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(via_session.status, StatusCode::OK);
        assert_eq!(via_session.body["feature"]["status"], "blocked");
        let full = &["project:read", "project:write", "task:review"][..];
        for (name, scopes, status) in [
            (
                "review",
                &["project:read", "task:review"][..],
                StatusCode::FORBIDDEN,
            ),
            (
                "write",
                &["project:read", "project:write"][..],
                StatusCode::FORBIDDEN,
            ),
            ("team", full, StatusCode::NOT_FOUND),
            ("readonly", full, StatusCode::FORBIDDEN),
            ("both", full, StatusCode::OK),
        ] {
            let (task, run) = insert_feature(&app.pool, project, session, name, START).await;
            let path = format!(
                "/api/v1/projects/{project}/autonomy/sessions/{session}/features/{task}/decision"
            );
            let (token, token_id) = create_pat(
                &app.pool,
                account,
                &[project],
                scopes,
                name == "readonly",
                name,
            )
            .await;
            if name == "team" {
                let result = sqlx::query(
                    "INSERT INTO personal_access_token_teams(token_id,team_id,created_at)
                     SELECT $1,id,now() FROM teams WHERE project_id=$2 AND is_default",
                )
                .bind(token_id)
                .bind(project)
                .execute(&app.pool)
                .await
                .unwrap();
                assert_eq!(result.rows_affected(), 1);
            }
            let response = send_json(
                &app,
                Method::POST,
                &path,
                bearer_headers(&token),
                Some(&json!({"decision":"reject","run_id":run,"note":"Missing test"})),
            )
            .await;
            assert_eq!(response.status, status, "{role} / {name}");
            if status == StatusCode::FORBIDDEN {
                assert_eq!(response.body["error"]["code"], "insufficient_scope");
            }
            let reviewers: Vec<Uuid> = sqlx::query_scalar(
                "SELECT actor_account_id FROM review_decisions WHERE run_id=$1 AND source='human'",
            )
            .bind(run)
            .fetch_all(&app.pool)
            .await
            .unwrap();
            if status == StatusCode::OK {
                assert_eq!(reviewers, [account]);
                assert_eq!(response.body["feature"]["status"], "blocked");
            } else {
                assert_eq!(reviewers.len(), 0);
            }
        }
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn report_review_checks_latest_version_before_replay_and_preserves_legacy() {
    let db = support::db::TestDatabase::create_migrated().await.unwrap();
    let app = TestApp::new(&db, dt(BEFORE));
    let (actor, owner, project, session) = setup(&app).await;
    finish(&app, &actor, project, session).await;
    let path = format!("/api/v1/projects/{project}/autonomy/sessions/{session}/report");
    let post = async |action: &str, body: Value| {
        send_json(
            &app,
            Method::POST,
            &format!("{path}/{action}"),
            actor.mutation_headers(),
            Some(&body),
        )
        .await
    };
    assert_eq!(post("regenerate", json!({})).await.body["version"], 2);
    let stale = json!({"expected_version":1,"note":"Read v1"});
    post("reviewed", stale.clone())
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    let untouched: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM autonomy_reports WHERE session_id=$1
         AND reviewed_at IS NULL AND reviewed_by IS NULL AND review_note IS NULL",
    )
    .bind(session)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(untouched, 2);
    let reviewed = post("reviewed", json!({"expected_version":2,"note":"Read v2"})).await;
    assert_eq!(reviewed.status, StatusCode::OK);
    assert_eq!(reviewed.body["version"], 2);
    assert_eq!(reviewed.body["reviewed_by"], owner.to_string());
    assert_eq!(reviewed.body["review_note"], "Read v2");
    post("reviewed", stale)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    let replay = post("reviewed", json!({"expected_version":2,"note":"Ignored"})).await;
    assert_eq!(replay.body, reviewed.body);
    assert_eq!(post("regenerate", json!({})).await.body["version"], 3);
    let legacy = post("reviewed", json!({"note":"Legacy"})).await;
    assert_eq!(legacy.status, StatusCode::OK);
    assert_eq!(legacy.body["version"], 3);
    let stored: Vec<(i32, String)> = sqlx::query_as(
        "SELECT r.version, r.review_note FROM autonomy_reports r JOIN autonomy_decisions d
         ON d.session_id=r.session_id AND d.payload->>'report_id'=r.id::text
         WHERE r.session_id=$1 AND r.reviewed_by=$2 AND r.reviewed_at IS NOT NULL
         AND d.kind='report.reviewed' ORDER BY r.version",
    )
    .bind(session)
    .bind(owner)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        stored,
        [(2, "Read v2".to_owned()), (3, "Legacy".to_owned())]
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn report_review_waits_for_regeneration_before_choosing_the_latest_version() {
    let db = support::db::TestDatabase::create_migrated().await.unwrap();
    let app = TestApp::new(&db, dt(BEFORE));
    let (actor, owner, project, session) = setup(&app).await;
    finish(&app, &actor, project, session).await;
    let now = dt("2026-03-28T10:36:00.000Z");
    let mut generating = app.pool.begin().await.unwrap();
    let new =
        autonomy::service::regenerate_report_in_tx(&mut generating, project, session, owner, now)
            .await
            .unwrap();
    assert_eq!(new.version, 2);

    // Exercise the service boundary too: the two HTTP handlers can also
    // serialize on the project row, masking a missing session lock here.
    let review = async {
        let mut tx = app.pool.begin().await.unwrap();
        let reviewed = autonomy::service::mark_report_reviewed_in_tx(
            &mut tx,
            project,
            session,
            owner,
            Some("Latest"),
            now,
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        reviewed
    };
    tokio::pin!(review);
    tokio::select! {
        row = &mut review => panic!("reviewed version {} before regeneration committed", row.version),
        () = support::db::wait_for_row_waiter(&mut generating, "concurrent report review") => {}
    }
    generating.commit().await.unwrap();
    assert_eq!(review.await.id, new.id);
    for version in [1, 2] {
        let response = send(
            &app,
            Method::GET,
            &format!(
                "/api/v1/projects/{project}/autonomy/sessions/{session}/report?version={version}"
            ),
            actor.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(response.body["version"], version);
        assert_eq!(
            response.body["review_note"],
            if version == 2 {
                json!("Latest")
            } else {
                Value::Null
            }
        );
        assert_eq!(response.body["reviewed_at"].is_string(), version == 2);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn report_counts_statuses_beyond_detail_limits() {
    let db = support::db::TestDatabase::create_migrated().await.unwrap();
    let app = TestApp::new(&db, dt(BEFORE));
    let (actor, _, project, session) = setup(&app).await;
    fill_page(&app, project, session).await;
    let late = "2026-03-28T10:10:00Z";
    let task = insert_task(
        &app.pool,
        project,
        "Beyond page",
        "blocked",
        None,
        Some(session),
        late,
    )
    .await;
    insert_run(
        &app.pool,
        task,
        1,
        "failed",
        Some("infrastructure"),
        Some("timeout"),
        None,
        late,
    )
    .await;
    let report = finish(&app, &actor, project, session).await;
    let summary = &report["summary"];
    assert_eq!(summary["tasks_in_window"], 201);
    assert_eq!(
        summary["tasks_by_status"],
        json!({"review":200,"blocked":1})
    );
    assert_eq!(summary["runs_in_window"], 201);
    assert_eq!(
        summary["runs_by_status"],
        json!({"waiting_for_approval":200,"failed":1})
    );
    assert_eq!(summary["features_count"], 201);
    for key in ["tasks", "runs", "features"] {
        assert_eq!(report[key].as_array().unwrap().len(), 200);
        assert_eq!(summary[format!("{key}_truncated")], true);
    }
    assert_eq!(report["features"][199]["title"], "Page 200");
    assert_eq!(report["runs"][199]["task_id"], report["tasks"][199]["id"]);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn report_decisions_follow_latest_attempt_and_fifty_entry_history() {
    let db = support::db::TestDatabase::create_migrated().await.unwrap();
    let app = TestApp::new(&db, dt(BEFORE));
    let (actor, owner, project, session) = setup(&app).await;
    let mut ids = Vec::new();
    for newer in [0, 49, 50] {
        let (task, run) = insert_feature(&app.pool, project, session, "History", START).await;
        sqlx::query(
            "INSERT INTO review_decisions
             (id,run_id,task_id,source,actor_account_id,verdict,feedback,findings,policy_snapshot,created_at)
             SELECT gen_random_uuid(),$1,$2,CASE WHEN n=0 THEN 'human' ELSE 'reviewer_agent' END,
                    CASE WHEN n=0 THEN $3::uuid END,CASE WHEN n=0 THEN 'reject' ELSE 'approve' END,
                    'Feedback','[]','{}','2026-03-28 10:07Z'::timestamptz + n * interval '1 second'
             FROM generate_series(0,$4::int) n"
        ).bind(run).bind(task).bind(owner).bind(newer).execute(&app.pool).await.unwrap();
        ids.push(if newer == 0 {
            insert_run(
                &app.pool,
                task,
                2,
                "failed",
                Some("infrastructure"),
                Some("timeout"),
                None,
                START,
            )
            .await
        } else {
            run
        });
    }
    let report = finish(&app, &actor, project, session).await;
    for (run, expected) in ids
        .into_iter()
        .zip([Value::Null, json!("reject"), Value::Null])
    {
        let card = report["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["run_id"] == run.to_string())
            .unwrap();
        assert_eq!(card["human_decision"], expected);
    }
    assert_eq!(report["reviews"].as_array().unwrap().len(), 100);
    assert_eq!(report["summary"]["reviews_truncated"], true);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn report_projects_historical_verification_without_output() {
    let db = support::db::TestDatabase::create_migrated().await.unwrap();
    let app = TestApp::new(&db, dt(BEFORE));
    let (actor, _, project, session) = setup(&app).await;
    let (task, latest) = insert_feature(&app.pool, project, session, "Receipts", START).await;
    sqlx::query("UPDATE runs SET attempt_number=2 WHERE id=$1")
        .bind(latest)
        .execute(&app.pool)
        .await
        .unwrap();
    let old = insert_run(
        &app.pool,
        task,
        1,
        "failed",
        Some("infrastructure"),
        Some("timeout"),
        Some("diagnostic-only"),
        START,
    )
    .await;
    for (run, receipt) in [
        (
            old,
            json!({"result":{"verify":{"exit_code":7,"timed_out":true,"duration_ms":42,"output":"private-output"}}}),
        ),
        (latest, json!({"timed_out":false,"duration_ms":17})),
    ] {
        sqlx::query(
            "INSERT INTO worker_commands (id,project_id,task_id,run_id,kind,status,idempotency_key,result)
             VALUES (gen_random_uuid(),$1,$2,$3,'run_task','failed',$4,$5)"
        ).bind(project).bind(task).bind(run).bind(format!("report:{run}")).bind(receipt).execute(&app.pool).await.unwrap();
    }
    let report = finish(&app, &actor, project, session).await;
    assert_eq!(report["summary"]["runs_truncated"], false);
    assert_eq!(report["summary"]["reviews_truncated"], false);
    for (i, id, exit, timeout, duration) in [(0_usize, old, 7, true, 42), (1, latest, 0, false, 17)]
    {
        let row = &report["runs"][i];
        assert_eq!(row["id"], id.to_string());
        assert_eq!(row["verify_exit_code"], exit);
        assert_eq!(row["verify_timed_out"], timeout);
        assert_eq!(row["verify_duration_ms"], duration);
        assert!(row.get("verify_output").is_none());
    }
    assert!(!report.to_string().contains("private-output"));
    assert!(!report.to_string().contains("diagnostic-only"));
    db.cleanup().await.unwrap();
}
