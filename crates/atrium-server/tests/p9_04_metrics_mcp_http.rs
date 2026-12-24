//! P9 parity slice tests: extended project metrics (role capacity/utilization, queue/run
//! breakdown, deterministic hiring projection) and MCP read tools/aliases.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal
)]
#![allow(clippy::needless_pass_by_value)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_pat, login, seed_account, seed_project, send,
    send_json,
};
use support::db::migrated_test_db_or_skip;

fn dt(value: &str) -> OffsetDateTime {
    let ts = atrium_contracts::time::Timestamp::parse(value).expect("parse timestamp");
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
        .expect("convert timestamp")
}

async fn wait_ready_task(app: &TestApp, project: Uuid, title: &str, role_key: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, description, kind, status, priority, role_key, \
         created_at, updated_at) \
         VALUES ($1, $2, $3, '', 'implementation', 'ready', 0, $4, \
         '2026-07-15T09:00:00Z'::timestamptz, '2026-07-15T09:00:00Z'::timestamptz)",
    )
    .bind(id)
    .bind(project)
    .bind(title)
    .bind(role_key)
    .execute(&app.pool)
    .await
    .expect("insert ready task");
    id
}

#[tokio::test]
async fn metrics_extended_role_breakdown_capacity_utilization_and_hiring_projection() {
    let Some(db) = migrated_test_db_or_skip("metrics_role_extended").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-07-15T10:00:00.000Z"));
    let owner = seed_account(&app.pool, "p904-metrics-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p904-metrics", "Metrics Project", owner).await;
    let manager = seed_account(&app.pool, "p904-metrics-manager@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    let session = login(&app, "p904-metrics-manager@example.test").await;

    let ready_task = wait_ready_task(&app, project, "Ready programmer task", "programmer").await;
    let running_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, description, kind, status, priority, role_key, \
         created_at, updated_at) \
         VALUES ($1, $2, 'Running programmer task', '', 'implementation', 'running', 0, \
         'programmer', '2026-07-15T09:10:00Z'::timestamptz, '2026-07-15T09:10:00Z'::timestamptz)",
    )
    .bind(running_id)
    .bind(project)
    .execute(&app.pool)
    .await
    .expect("insert running task");
    let run_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, started_at, created_at, updated_at) \
         VALUES ($1, $2, 1, 'running', '2026-07-15T09:10:00Z'::timestamptz, \
         '2026-07-15T09:10:00Z'::timestamptz, '2026-07-15T09:10:00Z'::timestamptz)",
    )
    .bind(run_id)
    .bind(running_id)
    .execute(&app.pool)
    .await
    .expect("insert running run");
    // Replace the default non-orchestrator roster with one active programmer agent; the
    // singleton system-managed Orchestrator stays and cannot be deleted.
    sqlx::query("DELETE FROM agent_instances WHERE project_id = $1 AND NOT system_managed")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("clear default roster agents");
    sqlx::query(
        "INSERT INTO agent_instances (id, project_id, role_key, name, status, created_at, updated_at) \
         VALUES ($1, $2, 'programmer', 'Builder', 'active', \
         '2026-07-15T09:00:00Z'::timestamptz, '2026-07-15T09:00:00Z'::timestamptz)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .execute(&app.pool)
    .await
    .expect("insert programmer agent");
    wait_ready_task(&app, project, "Ready reviewer task", "reviewer").await;

    let filtered = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/metrics?role_key=programmer"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(filtered.status, StatusCode::OK, "{}", filtered.text);
    assert_eq!(filtered.body["role_filter"], "programmer");
    assert!(
        filtered.body.get("runs").is_some(),
        "default metrics preserved"
    );
    assert!(filtered.body.get("tasks").is_some());
    assert!(filtered.body.get("window").is_some());
    let role_metrics = filtered.body["role_metrics"].as_array().unwrap();
    assert_eq!(role_metrics.len(), 1);
    let row = &role_metrics[0];
    assert_eq!(row["role_key"], "programmer");
    assert_eq!(row["capacity"]["active_agents"], 1);
    assert_eq!(row["capacity"]["active_runs"], 1);
    assert_eq!(row["capacity"]["utilization_ratio"], 1.0);
    assert_eq!(row["capacity"]["utilization_percent"], 100.0);
    assert_eq!(row["queue"]["ready"], 1);
    assert_eq!(row["queue"]["running"], 1);
    assert_eq!(row["queue"]["queue_depth"], 1);
    assert_eq!(row["runs"]["total"], 1);
    assert_eq!(row["runs"]["active_in_window"], 1);
    assert_eq!(row["hiring_projection"]["recommendation"], "hire");
    assert_eq!(row["hiring_projection"]["suggested_extra_agents"], 1);
    assert_eq!(row["hiring_projection"]["confidence"], "medium");
    assert_eq!(row["hiring_projection"]["evidence"]["queue_depth"], 1);
    assert_eq!(row["hiring_projection"]["evidence"]["active_agents"], 1);
    assert_eq!(row["hiring_projection"]["evidence"]["active_runs"], 1);

    let reviewer = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/metrics?role_key=reviewer"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(reviewer.status, StatusCode::OK, "{}", reviewer.text);
    let reviewer_rows = reviewer.body["role_metrics"].as_array().unwrap();
    assert_eq!(reviewer_rows.len(), 1);
    assert_eq!(reviewer_rows[0]["role_key"], "reviewer");
    assert_eq!(reviewer_rows[0]["capacity"]["active_agents"], 0);
    assert!(reviewer_rows[0]["capacity"]["utilization_ratio"].is_null());
    assert_eq!(
        reviewer_rows[0]["hiring_projection"]["recommendation"],
        "hire"
    );
    assert_eq!(
        reviewer_rows[0]["hiring_projection"]["suggested_extra_agents"],
        1
    );
    assert_eq!(reviewer_rows[0]["hiring_projection"]["confidence"], "low");
    assert_eq!(
        reviewer_rows[0]["hiring_projection"]["evidence"]["queue_depth"],
        1
    );

    let all_roles = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/metrics"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(all_roles.status, StatusCode::OK, "{}", all_roles.text);
    assert_eq!(all_roles.body["role_metrics"].as_array().unwrap().len(), 3);
    let orchestrator_row = all_roles.body["role_metrics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["role_key"] == "orchestrator")
        .expect("orchestrator metrics row");
    assert_eq!(
        orchestrator_row["hiring_projection"]["recommendation"],
        "no_hire"
    );
    assert!(all_roles.body.get("role_filter").is_none());

    let with_window = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{project}/metrics?from=2026-07-15T00:00:00.000Z&to=2026-07-15T10:00:00.000Z&bucket=hour"
        ),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(with_window.status, StatusCode::OK, "{}", with_window.text);
    assert_eq!(with_window.body["window"]["bucket"], "hour");

    let blank_role = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/metrics?role_key=%20"),
        session.read_headers(),
        None,
    )
    .await;
    blank_role.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        blank_role.body["error"]["details"]["issues"][0]["path"],
        "/role_key"
    );
    let _ = ready_task;
}

fn mcp_call(name: &str, arguments: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": name, "arguments": arguments}
    })
}

#[tokio::test]
async fn metrics_and_roster_observe_team_grants_and_cannot_fall_back_to_project_totals() {
    let Some(db) = migrated_test_db_or_skip("metrics_team_grant").await else {
        return;
    };
    let now = dt("2026-07-15T10:00:00.000Z");
    let app = TestApp::new(&db, now);
    let pool = &app.pool;
    let owner = seed_account(pool, "metrics-team@example.test", "owner").await;
    let project = seed_project(pool, "metrics-grant", "Metrics grants", owner).await;
    let (aria, source): (Uuid, Uuid) = sqlx::query_as(
        "SELECT id, team_id FROM agent_instances WHERE project_id=$1 AND system_managed",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    let target = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO teams (id, project_id, name, slug) VALUES ($1,$2,'Isolated','isolated')",
    )
    .bind(target)
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    let local_agent = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO agent_instances (id,project_id,team_id,role_key,name,status)
         VALUES ($1,$2,$3,'qa','Isolated QA','active')",
    )
    .bind(local_agent)
    .bind(project)
    .bind(target)
    .execute(pool)
    .await
    .unwrap();
    let task = wait_ready_task(&app, project, "Original task", "programmer").await;
    sqlx::query("UPDATE tasks SET team_id=$2 WHERE id=$1")
        .bind(task)
        .bind(source)
        .execute(pool)
        .await
        .unwrap();
    let run = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id,task_id,attempt_number,status,failure_class,failure_reason,created_at)
         VALUES ($1,$2,1,'failed','task_attributable','verify_failed',$3)"
    ).bind(run).bind(task).bind(now - time::Duration::minutes(2)).execute(pool).await.unwrap();
    sqlx::query(
        "INSERT INTO review_decisions (id,run_id,task_id,source,verdict,created_at)
         VALUES ($1,$2,$3,'system','reject',$4)",
    )
    .bind(Uuid::now_v7())
    .bind(run)
    .bind(task)
    .bind(now - time::Duration::minutes(1))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO worker_commands(id,project_id,task_id,kind,idempotency_key)
         VALUES ($1,$2,$3,'run_task','metrics-retry')",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(task)
    .execute(pool)
    .await
    .unwrap();
    let (pat, id) = create_pat(
        pool,
        owner,
        &[project],
        &["project:read", "run:read"],
        true,
        "Only isolated",
    )
    .await;
    sqlx::query(
        "INSERT INTO personal_access_token_teams(token_id,team_id,created_at) VALUES($1,$2,$3)",
    )
    .bind(id)
    .bind(target)
    .bind(now)
    .execute(pool)
    .await
    .unwrap();
    let uri = format!("/api/v1/projects/{project}/metrics");
    let session = login(&app, "metrics-team@example.test").await;
    for (team, headers, count) in [
        (source, session.read_headers(), 1),
        (target, bearer_headers(&pat), 0),
    ] {
        let response = send(
            &app,
            Method::GET,
            &format!("{uri}?team_id={team}"),
            headers,
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let data = &response.body;
        assert_eq!(data["tasks"]["total_tasks"], count);
        assert_eq!(data["runs"]["total_runs"], count);
        assert_eq!(data["runs"]["by_status"]["failed"], count);
        assert_eq!(data["reviews"]["total_decisions"], count);
        assert_eq!(data["failures"]["classified_failures"], count);
        assert_eq!(data["loop_summary"]["queued_commands"], count);
        if team == target {
            let roles = data["role_metrics"].as_array().unwrap();
            assert_eq!(roles.len(), 1, "{roles:?}");
            assert_eq!(roles[0]["role_key"], "qa");
            assert_eq!(roles[0]["capacity"]["active_agents"], 1);
        }
    }
    for path in [uri.clone(), format!("{uri}?team_id={source}")] {
        let response = send(&app, Method::GET, &path, bearer_headers(&pat), None).await;
        response.assert_error(StatusCode::NOT_FOUND, "not_found");
    }
    let roster = call_mcp(
        &app,
        &pat,
        "atrium_list_agents",
        json!({"project_id":project}),
    )
    .await;
    assert_eq!(roster["isError"], false, "{roster}");
    let items = roster["structuredContent"]["data"]["items"]
        .as_array()
        .unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], local_agent.to_string());
    let detail = call_mcp(
        &app,
        &pat,
        "atrium_agent_get",
        json!({"project_id":project, "agent_id":local_agent}),
    )
    .await;
    assert_eq!(detail["structuredContent"]["data"], items[0]);
    for (name, args) in [
        (
            "atrium_agent_get",
            json!({"project_id":project,"agent_id":aria}),
        ),
        ("atrium_get_metrics", json!({"project_id":project})),
    ] {
        let denied = send_json(
            &app,
            Method::POST,
            "/mcp",
            bearer_headers(&pat),
            Some(&mcp_call(name, args)),
        )
        .await;
        assert!(
            denied.status == StatusCode::NOT_FOUND || denied.body["result"]["isError"] == true,
            "{name}"
        );
        assert!(!denied.text.contains("Aria") && !denied.text.contains("programmer"));
    }
}

async fn call_mcp(app: &TestApp, token: &str, name: &str, arguments: Value) -> Value {
    let response = send_json(
        app,
        Method::POST,
        "/mcp",
        bearer_headers(token),
        Some(&mcp_call(name, arguments)),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["jsonrpc"], "2.0");
    let result = response.body["result"].clone();
    assert_eq!(
        result["structuredContent"]["content_trust"],
        "untrusted_data"
    );
    result
}

#[tokio::test]
async fn mcp_new_read_tools_and_legacy_aliases_work_with_pat_scopes() {
    let Some(db) = migrated_test_db_or_skip("mcp_new_read_tools").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-07-15T10:00:00.000Z"));
    let owner = seed_account(&app.pool, "p904-mcp-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p904-mcp", "MCP Project", owner).await;
    let manager = seed_account(&app.pool, "p904-mcp-manager@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    let manager_session = login(&app, "p904-mcp-manager@example.test").await;

    let task_id = wait_ready_task(&app, project, "MCP visible task", "programmer").await;
    let run_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, started_at, created_at, updated_at) \
         VALUES ($1, $2, 1, 'running', '2026-07-15T09:55:00Z'::timestamptz, \
         '2026-07-15T09:55:00Z'::timestamptz, '2026-07-15T09:55:00Z'::timestamptz)",
    )
    .bind(run_id)
    .bind(task_id)
    .execute(&app.pool)
    .await
    .expect("insert run");
    sqlx::query("DELETE FROM agent_instances WHERE project_id = $1 AND NOT system_managed")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("clear default roster agents");
    sqlx::query(
        "INSERT INTO agent_instances (id, project_id, role_key, name, status, created_at, updated_at) \
         VALUES ($1, $2, 'programmer', 'Builder MCP', 'active', \
         '2026-07-15T09:00:00Z'::timestamptz, '2026-07-15T09:00:00Z'::timestamptz)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .execute(&app.pool)
    .await
    .expect("insert agent");
    let proposed = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge"),
        manager_session.mutation_headers(),
        Some(&json!({
            "title": "MCP knowledge doc",
            "summary": "Searchable guidance",
            "body": "Always verify before reporting done.",
            "scope": "project",
            "citations": []
        })),
    )
    .await;
    let doc_id = proposed.body["id"].as_str().unwrap().to_owned();
    let approved = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{doc_id}/approve"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);

    let (token, _) = create_pat(
        &app.pool,
        manager,
        &[project],
        &[
            "project:read",
            "task:read",
            "run:read",
            "knowledge:read",
            "knowledge:propose",
        ],
        true,
        "p9-mcp-read",
    )
    .await;

    let list_response = send_json(
        &app,
        Method::POST,
        "/mcp",
        bearer_headers(&token),
        Some(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}})),
    )
    .await;
    assert_eq!(
        list_response.status,
        StatusCode::OK,
        "{}",
        list_response.text
    );
    let tools = list_response.body["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 31);
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert!(names.contains(&"atrium_board_get"));
    assert!(names.contains(&"atrium_queue_get"));
    assert!(names.contains(&"atrium_run_events_list"));
    assert!(names.contains(&"atrium_knowledge_search"));

    let board = call_mcp(
        &app,
        &token,
        "atrium_board_get",
        json!({"project_id": project}),
    )
    .await;
    assert_eq!(board["isError"], false, "{board}");
    assert!(board["structuredContent"]["data"]["items"].is_array());
    let board_alias = call_mcp(
        &app,
        &token,
        "atrium_get_board",
        json!({"project_id": project}),
    )
    .await;
    assert_eq!(board_alias["isError"], false, "{board_alias}");

    let queue = call_mcp(
        &app,
        &token,
        "atrium_queue_get",
        json!({"project_id": project}),
    )
    .await;
    assert_eq!(queue["isError"], false, "{queue}");
    assert_eq!(queue["structuredContent"]["data"]["counts"]["ready"], 1);

    let run = call_mcp(&app, &token, "atrium_get_run", json!({"run_id": run_id})).await;
    assert_eq!(run["isError"], false, "{run}");
    assert_eq!(run["structuredContent"]["data"]["status"], "running");

    let events = call_mcp(
        &app,
        &token,
        "atrium_run_events_list",
        json!({"run_id": run_id, "limit": 5}),
    )
    .await;
    assert_eq!(events["isError"], false, "{events}");
    assert!(events["structuredContent"]["data"]["items"].is_array());

    let agents = call_mcp(
        &app,
        &token,
        "atrium_list_agents",
        json!({"project_id": project}),
    )
    .await;
    assert_eq!(agents["isError"], false, "{agents}");
    let agent_items = agents["structuredContent"]["data"]["items"]
        .as_array()
        .expect("agents");
    assert!(agent_items.iter().any(|item| item["name"] == "Builder MCP"
        && item["system_managed"] == false
        && item["immutable"] == false));
    assert!(agent_items.iter().any(|item| item["name"] == "Aria"
        && item["system_managed"] == true
        && item["immutable"] == true));
    for agent in agent_items {
        let detail = call_mcp(
            &app,
            &token,
            "atrium_agent_get",
            json!({"project_id": project, "agent_id":agent["id"]}),
        )
        .await;
        assert_eq!(detail["isError"], false, "{detail}");
        assert_eq!(&detail["structuredContent"]["data"], agent);
    }

    let loop_view = call_mcp(
        &app,
        &token,
        "atrium_get_loop",
        json!({"project_id": project}),
    )
    .await;
    assert_eq!(loop_view["isError"], false, "{loop_view}");
    assert_eq!(loop_view["structuredContent"]["data"]["state"], "active");

    let metrics = call_mcp(
        &app,
        &token,
        "atrium_get_metrics",
        json!({"project_id": project, "role_key": "programmer"}),
    )
    .await;
    assert_eq!(metrics["isError"], false, "{metrics}");
    assert_eq!(
        metrics["structuredContent"]["data"]["role_metrics"][0]["role_key"],
        "programmer"
    );

    let knowledge_list = call_mcp(
        &app,
        &token,
        "knowledge.list",
        json!({"project_id": project}),
    )
    .await;
    assert_eq!(knowledge_list["isError"], false, "{knowledge_list}");
    assert_eq!(
        knowledge_list["structuredContent"]["data"]["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let knowledge_search = call_mcp(
        &app,
        &token,
        "knowledge.search",
        json!({"project_id": project, "query": "verify"}),
    )
    .await;
    assert_eq!(knowledge_search["isError"], false, "{knowledge_search}");
    assert_eq!(
        knowledge_search["structuredContent"]["data"]["items"][0]["title"],
        "MCP knowledge doc"
    );

    let knowledge_get = call_mcp(
        &app,
        &token,
        "knowledge.get",
        json!({"project_id": project, "document_id": doc_id}),
    )
    .await;
    assert_eq!(knowledge_get["isError"], false, "{knowledge_get}");
    assert_eq!(
        knowledge_get["structuredContent"]["data"]["body"],
        "Always verify before reporting done."
    );

    let transitions = call_mcp(
        &app,
        &token,
        "atrium_list_task_transitions",
        json!({"project_id": project}),
    )
    .await;
    assert_eq!(transitions["isError"], false, "{transitions}");
    assert!(transitions["structuredContent"]["data"]["items"].is_array());

    let status = call_mcp(
        &app,
        &token,
        "atrium_get_task_status",
        json!({"task_id": task_id}),
    )
    .await;
    assert_eq!(status["isError"], false, "{status}");
    assert_eq!(status["structuredContent"]["data"]["status"], "ready");

    let write_call = send_json(
        &app,
        Method::POST,
        "/mcp",
        bearer_headers(&token),
        Some(&mcp_call(
            "atrium_task_create",
            json!({"project_id": project, "title": "Should fail"}),
        )),
    )
    .await;
    assert!(
        write_call.status == StatusCode::FORBIDDEN || write_call.status == StatusCode::OK,
        "unexpected status {}: {}",
        write_call.status,
        write_call.text
    );
    if write_call.status == StatusCode::OK {
        assert_eq!(write_call.body["result"]["isError"], true);
    }

    let (no_scope_token, _) = create_pat(
        &app.pool,
        manager,
        &[project],
        &["project:read"],
        true,
        "p9-mcp-project-only",
    )
    .await;
    let denied = send_json(
        &app,
        Method::POST,
        "/mcp",
        bearer_headers(&no_scope_token),
        Some(&mcp_call("atrium_run_get", json!({"run_id": run_id}))),
    )
    .await;
    assert!(
        denied.status == StatusCode::FORBIDDEN || denied.body["result"]["isError"] == json!(true),
        "expected scope denial: {}",
        denied.text
    );
}
