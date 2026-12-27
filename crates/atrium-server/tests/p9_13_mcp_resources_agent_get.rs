//! P9-13 MCP resources and single-agent tool coverage against real Postgres and the full router:
//! `resources/list`, `resources/read`, token scoping/membership/archived visibility, read-only PAT
//! access, guarantee catalog truthfulness and `atrium_agent_get` (+ legacy alias).
#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::mcp::MCP_TOOL_SPECS;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_pat, seed_account, seed_project, send_json,
};
use serde_json::{Value, json};
use support::db::migrated_test_db_or_skip;
use time::OffsetDateTime;
use uuid::Uuid;

fn fixed_time() -> OffsetDateTime {
    atrium_contracts::time::Timestamp::parse("2026-07-15T10:00:00.000Z")
        .map(|ts| {
            OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
                .expect("convert timestamp")
        })
        .expect("timestamp")
}

fn mcp_headers(token: &str) -> HeaderMap {
    let mut headers = bearer_headers(token);
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    headers.insert(
        header::ACCEPT,
        HeaderValue::from_static("application/json, text/event-stream"),
    );
    headers
}

fn rpc(id: i64, method: &str, params: Value) -> Value {
    let mut body = json!({ "jsonrpc": "2.0", "id": id, "method": method });
    if !params.is_null() {
        body["params"] = params;
    }
    body
}

async fn post(app: &TestApp, token: &str, body: &Value) -> p7_03_support::TestResponse {
    send_json(app, Method::POST, "/mcp", mcp_headers(token), Some(body)).await
}

async fn tool_call_raw(
    app: &TestApp,
    token: &str,
    id: i64,
    name: &str,
    arguments: Value,
) -> p7_03_support::TestResponse {
    post(
        app,
        token,
        &rpc(
            id,
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        ),
    )
    .await
}

async fn tool_call(app: &TestApp, token: &str, id: i64, name: &str, arguments: Value) -> Value {
    let response = tool_call_raw(app, token, id, name, arguments).await;
    assert_eq!(
        response.status,
        StatusCode::OK,
        "tools/call {name}: {}",
        response.text
    );
    response.body
}

fn tool_data(body: &Value) -> &Value {
    assert_eq!(body["result"]["isError"], false, "{body}");
    &body["result"]["structuredContent"]["data"]
}

async fn insert_agent(pool: &sqlx::PgPool, project: Uuid, name: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO agent_instances (id, project_id, role_key, name, status, created_at, updated_at) \
         VALUES ($1, $2, 'programmer', $3, 'active', \
         '2026-07-15T09:00:00Z'::timestamptz, '2026-07-15T09:00:00Z'::timestamptz)",
    )
    .bind(id)
    .bind(project)
    .bind(name)
    .execute(pool)
    .await
    .expect("insert agent");
    id
}

#[tokio::test]
async fn mcp_resources_are_scoped_and_agent_get_matches_roster_list() {
    let Some(db) = migrated_test_db_or_skip("p913_mcp_resources_agent_get").await else {
        return;
    };
    let app = TestApp::new(&db, fixed_time());
    let pool = db.pool();
    let owner = seed_account(pool, "p913-owner@example.test", "owner").await;
    let member = seed_account(pool, "p913-member@example.test", "member").await;
    let project_a = seed_project(pool, "p913-a", "Alpha Project", owner).await;
    let project_b = seed_project(pool, "p913-b", "Beta Project", owner).await;
    let project_c = seed_project(pool, "p913-c", "Archived Project", owner).await;
    add_membership(pool, project_a, member, "member", owner).await;
    add_membership(pool, project_b, member, "member", owner).await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project_c)
        .execute(pool)
        .await
        .expect("archive project");
    // Replace auto-seeded default rosters with deterministic agents.
    for project in [project_a, project_b, project_c] {
        support::db::clear_bootstrap_roster(pool, project).await;
    }
    let agent_one = insert_agent(pool, project_a, "Builder One").await;
    let agent_two = insert_agent(pool, project_a, "Builder Two").await;
    let agent_b = insert_agent(pool, project_b, "Beta Builder").await;

    let (owner_token, _) = create_pat(
        pool,
        owner,
        &[project_a, project_c],
        &["project:read"],
        true,
        "p913-owner-readonly",
    )
    .await;
    let (member_token, _) = create_pat(
        pool,
        member,
        &[project_a, project_b],
        &["project:read", "task:read"],
        false,
        "p913-member",
    )
    .await;
    let (no_scope_token, _) = create_pat(
        pool,
        owner,
        &[project_a],
        &["task:read"],
        false,
        "p913-no-project-read",
    )
    .await;

    // initialize advertises resources and tools.
    let init = post(&app, &owner_token, &rpc(1, "initialize", json!({}))).await;
    assert_eq!(init.status, StatusCode::OK, "{}", init.text);
    assert_eq!(
        init.body["result"]["capabilities"]["tools"]["listChanged"],
        false
    );
    assert_eq!(
        init.body["result"]["capabilities"]["resources"]["listChanged"],
        false
    );
    assert_eq!(
        init.body["result"]["capabilities"]["resources"]["subscribe"],
        false
    );

    let listed = post(&app, &owner_token, &rpc(2, "tools/list", json!({}))).await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
    let tools = listed.body["result"]["tools"].as_array().expect("tools");
    assert_eq!(tools.len(), MCP_TOOL_SPECS.len());
    assert!(tools.iter().any(|tool| tool["name"] == "atrium_agent_get"));

    // resources/list: read-only token sees its allowlisted projects (active + archived), never
    // another token-project pair; hidden project is absent.
    let owner_list = post(&app, &owner_token, &rpc(3, "resources/list", json!({}))).await;
    assert_eq!(owner_list.status, StatusCode::OK, "{}", owner_list.text);
    let resources = owner_list.body["result"]["resources"]
        .as_array()
        .expect("resources");
    let uris: Vec<&str> = resources
        .iter()
        .filter_map(|resource| resource["uri"].as_str())
        .collect();
    assert!(uris.contains(&"atrium://read-only"));
    assert!(uris.contains(&"atrium://projects"));
    assert!(uris.contains(&format!("atrium://projects/{project_a}").as_str()));
    assert!(uris.contains(&format!("atrium://projects/{project_c}").as_str()));
    assert!(!uris.contains(&format!("atrium://projects/{project_b}").as_str()));
    assert!(
        resources
            .iter()
            .all(|resource| resource["mimeType"] == "application/json")
    );

    // member token allowlists A+B; membership includes both, so both are visible. A token whose
    // allowlist includes a project without membership must not see it.
    let outsider = seed_account(pool, "p913-outsider@example.test", "member").await;
    let (outsider_token, _) = create_pat(
        pool,
        outsider,
        &[project_a, project_b],
        &["project:read"],
        true,
        "p913-outsider",
    )
    .await;
    let outsider_list = post(&app, &outsider_token, &rpc(4, "resources/list", json!({}))).await;
    assert_eq!(
        outsider_list.status,
        StatusCode::OK,
        "{}",
        outsider_list.text
    );
    let outsider_uris: Vec<&str> = outsider_list.body["result"]["resources"]
        .as_array()
        .expect("resources")
        .iter()
        .filter_map(|resource| resource["uri"].as_str())
        .collect();
    assert!(outsider_uris.contains(&"atrium://read-only"));
    assert!(outsider_uris.contains(&"atrium://projects"));
    assert!(!outsider_uris.contains(&format!("atrium://projects/{project_a}").as_str()));
    assert_eq!(outsider_uris.len(), 2);

    // resources/read: guarantee catalog lists exact tools and write boundary.
    let guarantee = post(
        &app,
        &owner_token,
        &rpc(5, "resources/read", json!({ "uri": "atrium://read-only" })),
    )
    .await;
    assert_eq!(guarantee.status, StatusCode::OK, "{}", guarantee.text);
    let guarantee_text = guarantee.body["result"]["contents"][0]["text"]
        .as_str()
        .expect("guarantee text");
    let guarantee_json: Value = serde_json::from_str(guarantee_text).expect("guarantee json");
    assert_eq!(guarantee_json["readOnly"], false);
    assert_eq!(guarantee_json["readToolsReadOnly"], true);
    let listed_tools: Vec<&str> = guarantee_json["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(listed_tools.contains(&"atrium_project_list"));
    assert!(listed_tools.contains(&"atrium_agent_get"));
    assert_eq!(listed_tools.len(), MCP_TOOL_SPECS.len());
    let write_tools: Vec<&str> = guarantee_json["writeTools"]
        .as_array()
        .expect("write tools")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for write_tool in [
        "atrium_task_create",
        "atrium_knowledge_propose",
        "atrium_capture_propose",
        "atrium_audit_finding_dismiss",
        "atrium_audit_finding_restore",
        "atrium_audit_request_create",
    ] {
        assert!(write_tools.contains(&write_tool), "{write_tool}");
    }
    assert!(!write_tools.contains(&"atrium_project_list"));
    assert!(
        guarantee_json["note"]
            .as_str()
            .unwrap_or("")
            .contains("untrusted data")
    );

    // Both MCP projections must report the HTTP edit, including its revision.
    let (writer, _) = create_pat(
        pool,
        owner,
        &[project_a],
        &["project:write"],
        false,
        "editor",
    )
    .await;
    let edit = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&writer),
        Some(&json!({"description":"Updated via HTTP","expected_revision":1})),
    )
    .await;
    assert_eq!(edit.status, StatusCode::OK, "{}", edit.text);
    let project_tool = tool_call(
        &app,
        &owner_token,
        41,
        "atrium_project_get",
        json!({"project_id":project_a}),
    )
    .await;
    assert_eq!(tool_data(&project_tool)["revision"], 2);
    let list_tool = tool_call(&app, &owner_token, 42, "atrium_project_list", json!({})).await;
    assert_eq!(tool_data(&list_tool)["items"][0]["revision"], 2);
    // resources/read: projects array respects allowlist and includes archived rows.
    let projects_read = post(
        &app,
        &owner_token,
        &rpc(6, "resources/read", json!({ "uri": "atrium://projects" })),
    )
    .await;
    assert_eq!(
        projects_read.status,
        StatusCode::OK,
        "{}",
        projects_read.text
    );
    let projects_text = projects_read.body["result"]["contents"][0]["text"]
        .as_str()
        .expect("projects text");
    let projects_json: Value = serde_json::from_str(projects_text).expect("projects json");
    assert_eq!(projects_json[0]["revision"], 2);
    let project_ids: Vec<&str> = projects_json
        .as_array()
        .expect("project array")
        .iter()
        .filter_map(|project| project["id"].as_str())
        .collect();
    assert_eq!(
        project_ids,
        vec![project_a.to_string(), project_c.to_string()]
    );

    // resources/read: one visible/archived project; hidden project and bad URIs fail clearly.
    for (id, project, expected_name) in [
        (7, project_a, "Alpha Project"),
        (8, project_c, "Archived Project"),
    ] {
        let response = post(
            &app,
            &owner_token,
            &rpc(
                id,
                "resources/read",
                json!({ "uri": format!("atrium://projects/{project}") }),
            ),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let text = response.body["result"]["contents"][0]["text"]
            .as_str()
            .expect("project text");
        let project_json: Value = serde_json::from_str(text).expect("project json");
        assert_eq!(project_json["id"], project.to_string());
        assert_eq!(project_json["name"], expected_name);
        if project == project_a {
            assert_eq!(project_json["description"], "Updated via HTTP");
            assert_eq!(project_json["revision"], 2);
        }
    }
    let hidden = post(
        &app,
        &owner_token,
        &rpc(
            9,
            "resources/read",
            json!({ "uri": format!("atrium://projects/{project_b}") }),
        ),
    )
    .await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND, "{}", hidden.text);
    assert_eq!(hidden.body["error"]["code"], "not_found");

    let unknown = post(
        &app,
        &owner_token,
        &rpc(10, "resources/read", json!({ "uri": "atrium://unknown" })),
    )
    .await;
    assert_eq!(unknown.status, StatusCode::OK, "{}", unknown.text);
    assert_eq!(unknown.body["error"]["code"], -32002);
    assert_eq!(unknown.body["error"]["data"]["error"]["code"], "not_found");

    let invalid = post(
        &app,
        &owner_token,
        &rpc(
            11,
            "resources/read",
            json!({ "uri": "atrium://projects/not-a-uuid" }),
        ),
    )
    .await;
    assert_eq!(invalid.status, StatusCode::OK, "{}", invalid.text);
    assert_eq!(invalid.body["error"]["code"], -32602);
    assert_eq!(
        invalid.body["error"]["data"]["error"]["code"],
        "malformed_request"
    );

    let missing_uri = post(&app, &owner_token, &rpc(12, "resources/read", json!({}))).await;
    assert_eq!(missing_uri.status, StatusCode::OK, "{}", missing_uri.text);
    assert_eq!(missing_uri.body["error"]["code"], -32602);

    // Scope gate: a token without project:read cannot list/read resources or get an agent.
    for (id, method, params) in [
        (13, "resources/list", json!({})),
        (14, "resources/read", json!({ "uri": "atrium://read-only" })),
    ] {
        let denied = post(&app, &no_scope_token, &rpc(id, method, params)).await;
        assert_eq!(
            denied.status,
            StatusCode::FORBIDDEN,
            "{method}: {}",
            denied.text
        );
        assert_eq!(denied.body["error"]["code"], "insufficient_scope");
    }

    // Member token reads visible A projects resource through membership.
    let member_read = post(
        &app,
        &member_token,
        &rpc(
            15,
            "resources/read",
            json!({ "uri": format!("atrium://projects/{project_b}") }),
        ),
    )
    .await;
    assert_eq!(member_read.status, StatusCode::OK, "{}", member_read.text);
    assert!(
        member_read.body["result"]["contents"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("Beta Project")
    );

    // agent_get returns the same fields as agent_list and never returns another project's agent.
    let get_body = tool_call(
        &app,
        &owner_token,
        16,
        "atrium_agent_get",
        json!({ "project_id": project_a, "agent_id": agent_one }),
    )
    .await;
    let agent = tool_data(&get_body);
    assert_eq!(agent["id"], agent_one.to_string());
    assert_eq!(agent["project_id"], project_a.to_string());
    assert_eq!(agent["name"], "Builder One");
    assert_eq!(agent["role_key"], "programmer");
    assert_eq!(agent["status"], "active");
    let alias_body = tool_call(
        &app,
        &owner_token,
        17,
        "atrium_get_agent",
        json!({ "project_id": project_a, "agent_id": agent_two }),
    )
    .await;
    assert_eq!(tool_data(&alias_body)["name"], "Builder Two");

    let list_body = tool_call(
        &app,
        &owner_token,
        18,
        "atrium_agent_list",
        json!({ "project_id": project_a }),
    )
    .await;
    let listed_agents = tool_data(&list_body)["items"].as_array().expect("agents");
    assert_eq!(listed_agents.len(), 2);
    assert!(
        listed_agents
            .iter()
            .any(|item| item["name"] == "Builder One" && item["role_key"] == "programmer")
    );

    // Cross-project agent id is not found; hidden project is also not found.
    let wrong_project = tool_call_raw(
        &app,
        &owner_token,
        19,
        "atrium_agent_get",
        json!({ "project_id": project_a, "agent_id": agent_b }),
    )
    .await;
    assert_eq!(
        wrong_project.status,
        StatusCode::NOT_FOUND,
        "{}",
        wrong_project.text
    );
    assert_eq!(wrong_project.body["error"]["code"], "not_found");
    let hidden_agent = tool_call_raw(
        &app,
        &owner_token,
        20,
        "atrium_agent_get",
        json!({ "project_id": project_b, "agent_id": agent_b }),
    )
    .await;
    assert_eq!(
        hidden_agent.status,
        StatusCode::NOT_FOUND,
        "{}",
        hidden_agent.text
    );
    assert_eq!(hidden_agent.body["error"]["code"], "not_found");
    let scope_denied = tool_call_raw(
        &app,
        &no_scope_token,
        21,
        "atrium_agent_get",
        json!({ "project_id": project_a, "agent_id": agent_one }),
    )
    .await;
    assert_eq!(
        scope_denied.status,
        StatusCode::FORBIDDEN,
        "{}",
        scope_denied.text
    );
    assert_eq!(scope_denied.body["error"]["code"], "insufficient_scope");
}
