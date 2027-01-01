//! P3-07 MCP endpoint integration tests against real Postgres and the full Axum router:
//! Streamable HTTP JSON-RPC transport, bearer-only auth matrix, scopes/allowlists/read-only/
//! archived/agent-token policy, rate limits/caps, read tool ACL/pagination/redaction, proposal/
//! write tools with audit+events+idempotency, P3-05 Proposed/Active integration, capture proposal
//! inbox and concurrent calls.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p2_07_support/mod.rs"]
mod p207;
mod p3_07_support;
mod support;

use std::sync::Arc;

use atrium_contracts::mcp::{MCP_PROTOCOL_VERSION, MCP_TOOL_SPECS};
use atrium_server::knowledge::ActiveKnowledgeProvider;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use p3_07_support::{
    ALL_SCOPES, assert_http_error, assert_tool_error, assert_tool_ok, audit_count,
    audit_project_count, bearer_with_idempotency, call_tool, capture_annotation_args,
    capture_payload_text, capture_proposal_count, capture_propose_args, create_agent_token,
    create_pat_ext, event_count, fixture, initialize, knowledge_propose_args, mcp_headers,
    mcp_post, project_task_count, rpc, seed_artifact, seed_knowledge, seed_review_decision,
    seed_run, seed_task, seed_worker_result, task_create_args,
};
use p207::{bearer_headers, login, send, send_json};
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

async fn tools_list(app: &p207::TestApp, token: &str) -> Value {
    let response = mcp_post(app, mcp_headers(token), &rpc(2, "tools/list", json!({}))).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert!(response.body["error"].is_null(), "{}", response.text);
    response.body["result"].clone()
}

#[tokio::test]
async fn mcp_opencode_v2_negotiates_and_keeps_session_metadata_out_of_arguments() {
    let Some(fx) = fixture("mcp_opencode_v2").await else {
        return;
    };
    let (_, token) = create_pat_ext(
        fx.db.pool(),
        fx.owner,
        &[fx.project],
        &["project:read"],
        true,
        None,
        "p307-opencode",
    )
    .await;
    let app = &fx.app;
    let mut headers = mcp_headers(&token);
    let init = mcp_post(
        app,
        headers.clone(),
        &rpc(
            0,
            "initialize",
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "opencode", "version": "2.0.0"}
            }),
        ),
    )
    .await;
    assert_eq!(init.status, StatusCode::OK, "{}", init.text);
    assert_eq!(init.body["id"], 0);
    assert_eq!(init.body["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init.header("mcp-protocol-version"), Some("2025-06-18"));
    headers.insert(
        "mcp-protocol-version",
        HeaderValue::from_static("2025-06-18"),
    );
    let notification = mcp_post(
        app,
        headers.clone(),
        &json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}}),
    )
    .await;
    assert_eq!(notification.status, StatusCode::ACCEPTED);
    assert_eq!(notification.bytes, [] as [u8; 0]);

    let listed = mcp_post(app, headers.clone(), &rpc(1, "tools/list", json!({}))).await;
    assert!(
        listed.body["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .any(|tool| tool["name"] == "atrium_project_get")
    );
    let meta = json!({"ai.opencode/sessionID": "ses_opencode_test"});
    let call = |id, arguments: Value| {
        rpc(
            id,
            "tools/call",
            json!({"name": "atrium_project_get", "arguments": arguments, "_meta": meta}),
        )
    };
    let read = mcp_post(
        app,
        headers.clone(),
        &call(2, json!({"project_id": fx.project})),
    )
    .await;
    assert_eq!(assert_tool_ok(&read)["id"], fx.project.to_string());
    assert!(!read.text.contains("ses_opencode_test"));
    let invalid = mcp_post(
        app,
        headers.clone(),
        &call(3, json!({"project_id": fx.project, "_meta": meta})),
    )
    .await;
    assert_tool_error(&invalid, "malformed_request");
    let hidden = mcp_post(
        app,
        headers,
        &call(4, json!({"project_id": fx.other_project})),
    )
    .await;
    assert_http_error(&hidden, StatusCode::NOT_FOUND, "not_found");
}

#[tokio::test]
async fn mcp_transport_initialize_tools_list_and_read_tools_happy_path() {
    let Some(fx) = fixture("mcp_transport_initialize_tools_list_and_read_tools_happy_path").await
    else {
        return;
    };
    let pool = fx.db.pool();
    let (_, owner_token) = create_pat_ext(
        pool,
        fx.owner,
        &[fx.project, fx.archived_project],
        ALL_SCOPES,
        false,
        None,
        "p307-owner-read",
    )
    .await;
    let (_, member_token) = create_pat_ext(
        pool,
        fx.member,
        &[fx.project],
        ALL_SCOPES,
        false,
        None,
        "p307-member-read",
    )
    .await;
    let app = &fx.app;

    // initialize, initialized notification, ping and tools/list.
    let init = initialize(app, &owner_token).await;
    assert_eq!(init.status, StatusCode::OK, "{}", init.text);
    assert_eq!(init.body["jsonrpc"], "2.0");
    assert_eq!(init.body["id"], 1);
    assert_eq!(init.body["result"]["protocolVersion"], MCP_PROTOCOL_VERSION);
    assert_eq!(
        init.body["result"]["capabilities"]["tools"]["listChanged"],
        false
    );
    assert_eq!(init.body["result"]["serverInfo"]["name"], "atrium");
    assert!(
        init.body["result"]["instructions"]
            .as_str()
            .unwrap_or("")
            .contains("untrusted data")
    );
    assert_eq!(
        init.header("mcp-protocol-version"),
        Some(MCP_PROTOCOL_VERSION)
    );

    let notification = mcp_post(
        app,
        mcp_headers(&owner_token),
        &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .await;
    assert_eq!(
        notification.status,
        StatusCode::ACCEPTED,
        "{}",
        notification.text
    );
    assert_eq!(notification.bytes.len(), 0);

    let ping = mcp_post(app, mcp_headers(&owner_token), &rpc(3, "ping", Value::Null)).await;
    assert_eq!(ping.status, StatusCode::OK, "{}", ping.text);
    assert_eq!(ping.body["result"], json!({}));

    let listed = tools_list(app, &owner_token).await;
    let tools = listed["tools"].as_array().expect("tools");
    assert_eq!(tools.len(), MCP_TOOL_SPECS.len());
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().expect("name"))
        .collect();
    assert!(names.contains(&"atrium_project_list"));
    assert!(names.contains(&"atrium_task_create"));
    assert!(names.contains(&"atrium_knowledge_propose"));
    assert!(names.contains(&"atrium_capture_propose"));
    assert!(names.contains(&"atrium_run_evidence_get"));
    assert!(!names.iter().any(|name| {
        [
            "approve", "activate", "curate", "merge", "token", "admin", "design",
        ]
        .iter()
        .any(|forbidden| name.contains(forbidden))
    }));
    for tool in tools {
        let annotations = &tool["annotations"];
        assert!(annotations["readOnlyHint"].is_boolean());
        assert_eq!(annotations["destructiveHint"], false);
        assert!(annotations["idempotentHint"].is_boolean());
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
    }

    // Seed project data for read tools.
    let parent = seed_task(
        pool,
        fx.project,
        "Goal task",
        "running",
        None,
        "implementation",
        5,
    )
    .await;
    let child_done = seed_task(
        pool,
        fx.project,
        "Done child",
        "done",
        Some(parent),
        "implementation",
        1,
    )
    .await;
    let child_ready = seed_task(
        pool,
        fx.project,
        "Ready child",
        "ready",
        Some(parent),
        "audit",
        9,
    )
    .await;
    let other_task = seed_task(
        pool,
        fx.other_project,
        "Other project task",
        "ready",
        None,
        "implementation",
        0,
    )
    .await;
    let secret = "atr_pat_TEST_p307_run_secret_0123456789abcdefghijklmnopqrstuvwxyz";
    let verify_output = format!("tests failed with token {secret} in output");
    let run_id = seed_run(
        pool,
        fx.project,
        child_ready,
        "failed",
        Some(&verify_output),
        Some(("task_attributable", "verify_failed")),
        1200,
        300,
        0.25,
    )
    .await;
    seed_worker_result(
        pool,
        fx.project,
        child_ready,
        run_id,
        json!({
            "result": {
                "changed_files": ["src/lib.rs", "tests/mcp.rs"],
                "diff_stat": "2 files changed, 40 insertions(+)",
                "timed_out": false,
                "duration_ms": 1234
            }
        }),
    )
    .await;
    seed_artifact(
        pool,
        fx.project,
        child_ready,
        run_id,
        "evidence.png",
        "image/png",
        "screenshot",
    )
    .await;
    seed_review_decision(
        pool,
        child_ready,
        run_id,
        "reviewer_agent",
        "reject",
        Some("Fix the failing check"),
    )
    .await;
    let active_doc = seed_knowledge(
        pool,
        fx.project,
        fx.manager,
        "Active MCP guidance",
        "Always run the focused tests.",
        true,
        None,
    )
    .await;
    let proposed_doc = seed_knowledge(
        pool,
        fx.project,
        fx.manager,
        "Proposed MCP guidance",
        "This proposed body must never appear in MCP active reads.",
        false,
        None,
    )
    .await;

    // project_list / project_get: ACL + allowlist filtering + archived readable.
    let projects = assert_tool_ok(
        &call_tool(
            app,
            &owner_token,
            10,
            "atrium_project_list",
            json!({"limit": 10}),
        )
        .await,
    );
    let project_items = projects["items"].as_array().expect("project items");
    assert_eq!(project_items.len(), 1);
    assert_eq!(project_items[0]["id"], fx.project.to_string());
    assert_eq!(projects["has_more"], false);
    let archived_projects = assert_tool_ok(
        &call_tool(
            app,
            &owner_token,
            11,
            "atrium_project_list",
            json!({"status": "archived"}),
        )
        .await,
    );
    assert_eq!(
        archived_projects["items"][0]["id"],
        fx.archived_project.to_string()
    );
    let got = assert_tool_ok(
        &call_tool(
            app,
            &owner_token,
            12,
            "atrium_project_get",
            json!({"project_id": fx.project.to_string()}),
        )
        .await,
    );
    assert_eq!(got["id"], fx.project.to_string());
    assert_eq!(got["status"], "active");
    let archived = assert_tool_ok(
        &call_tool(
            app,
            &owner_token,
            13,
            "atrium_project_get",
            json!({"project_id": fx.archived_project.to_string()}),
        )
        .await,
    );
    assert_eq!(archived["status"], "archived");
    let hidden = call_tool(
        app,
        &owner_token,
        14,
        "atrium_project_get",
        json!({"project_id": fx.other_project.to_string()}),
    )
    .await;
    assert_http_error(&hidden, StatusCode::NOT_FOUND, "not_found");

    // task_list pagination/filter/sort and task_get children/goal.
    let page1 = assert_tool_ok(
        &call_tool(
            app,
            &member_token,
            20,
            "atrium_task_list",
            json!({"project_id": fx.project.to_string(), "limit": 1, "sort": "priority:desc"}),
        )
        .await,
    );
    assert_eq!(page1["items"].as_array().unwrap().len(), 1);
    assert_eq!(page1["items"][0]["id"], child_ready.to_string());
    assert_eq!(page1["has_more"], true);
    let cursor = page1["next_cursor"].as_str().expect("next cursor");
    let page2 = assert_tool_ok(
        &call_tool(
            app,
            &member_token,
            21,
            "atrium_task_list",
            json!({
                "project_id": fx.project.to_string(),
                "limit": 10,
                "sort": "priority:desc",
                "cursor": cursor
            }),
        )
        .await,
    );
    let ids2: Vec<&str> = page2["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    assert!(!ids2.contains(&child_ready.to_string().as_str()));
    assert!(ids2.contains(&parent.to_string().as_str()));
    assert_eq!(page2["items"].as_array().unwrap().len(), 2);
    let filtered = assert_tool_ok(
        &call_tool(
            app,
            &member_token,
            22,
            "atrium_task_list",
            json!({
                "project_id": fx.project.to_string(),
                "status": ["ready"],
                "kind": ["audit"],
                "q": "Ready"
            }),
        )
        .await,
    );
    let filtered_items = filtered["items"].as_array().unwrap();
    assert_eq!(filtered_items.len(), 1);
    assert_eq!(filtered_items[0]["id"], child_ready.to_string());

    let detail = assert_tool_ok(
        &call_tool(
            app,
            &member_token,
            23,
            "atrium_task_get",
            json!({"task_id": parent.to_string()}),
        )
        .await,
    );
    assert_eq!(detail["task"]["id"], parent.to_string());
    assert_eq!(detail["goal"]["child_count"], 2);
    assert_eq!(detail["goal"]["open_child_count"], 1);
    assert_eq!(detail["goal"]["closed_child_count"], 1);
    assert_eq!(detail["goal"]["derived_status"], "backlog");
    assert_eq!(detail["children"].as_array().unwrap().len(), 2);
    assert_eq!(detail["children_has_more"], false);
    let child_detail = assert_tool_ok(
        &call_tool(
            app,
            &member_token,
            24,
            "atrium_task_get",
            json!({"task_id": child_done.to_string()}),
        )
        .await,
    );
    assert_eq!(child_detail["parent"]["id"], parent.to_string());
    assert!(child_detail.get("goal").is_none() || child_detail["goal"].is_null());
    let other_hidden = call_tool(
        app,
        &member_token,
        25,
        "atrium_task_get",
        json!({"task_id": other_task.to_string()}),
    )
    .await;
    assert_http_error(&other_hidden, StatusCode::NOT_FOUND, "not_found");

    // run_list filters/pagination and run_evidence_get bounded/redacted summary.
    let runs = assert_tool_ok(
        &call_tool(
            app,
            &member_token,
            30,
            "atrium_run_list",
            json!({
                "project_id": fx.project.to_string(),
                "task_id": child_ready.to_string(),
                "status": ["failed"]
            }),
        )
        .await,
    );
    assert_eq!(runs["items"].as_array().unwrap().len(), 1);
    assert_eq!(runs["items"][0]["id"], run_id.to_string());
    let task_only_runs = assert_tool_ok(
        &call_tool(
            app,
            &member_token,
            34,
            "atrium_run_list",
            json!({"task_id": child_ready.to_string()}),
        )
        .await,
    );
    assert_eq!(task_only_runs["items"].as_array().unwrap().len(), 1);
    assert_eq!(task_only_runs["items"][0]["id"], run_id.to_string());
    let evidence_response = call_tool(
        app,
        &member_token,
        31,
        "atrium_run_evidence_get",
        json!({"run_id": run_id.to_string()}),
    )
    .await;
    let evidence = assert_tool_ok(&evidence_response);
    assert_eq!(evidence["run_id"], run_id.to_string());
    assert_eq!(
        evidence["verify"]["duration_ms"], 1234,
        "legacy flat timing"
    );
    assert!(evidence["verify"].get("output_truncated").is_none());
    assert!(
        evidence["changed_files"]
            .as_array()
            .unwrap()
            .contains(&json!("src/lib.rs"))
    );
    assert!(
        evidence["verify"]["output"]
            .as_str()
            .unwrap()
            .contains("[REDACTED]")
    );
    assert!(!evidence_response.text.contains(secret));
    assert_eq!(
        evidence["review"]["reviewer_feedback"],
        "Fix the failing check"
    );
    assert_eq!(evidence["review"]["awaiting_human"], false);
    assert_eq!(evidence["failure"]["class"], "task_attributable");
    assert_eq!(evidence["artifacts"][0]["filename"], "evidence.png");
    assert!(evidence["artifacts"][0].get("content").is_none());
    assert!(!evidence_response.text.contains("p307-test-image-payload"));
    let other_run_hidden = call_tool(
        app,
        &member_token,
        32,
        "atrium_run_evidence_get",
        json!({"run_id": run_id.to_string()}),
    )
    .await;
    // Same run is visible to member; outsider/allowlist checked in auth matrix. Another project's
    // run is seeded and hidden below.
    assert_eq!(other_run_hidden.status, StatusCode::OK);
    let other_run = seed_run(
        pool,
        fx.other_project,
        other_task,
        "succeeded",
        None,
        None,
        10,
        20,
        0.01,
    )
    .await;
    let hidden_evidence = call_tool(
        app,
        &member_token,
        33,
        "atrium_run_evidence_get",
        json!({"run_id": other_run.to_string()}),
    )
    .await;
    assert_http_error(&hidden_evidence, StatusCode::NOT_FOUND, "not_found");

    // knowledge_list Active only with citations.
    let knowledge = assert_tool_ok(
        &call_tool(
            app,
            &member_token,
            40,
            "atrium_knowledge_list",
            json!({"project_id": fx.project.to_string()}),
        )
        .await,
    );
    let docs = knowledge["items"].as_array().unwrap();
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0]["id"], active_doc.to_string());
    assert_eq!(docs[0]["status"], "active");
    assert_eq!(docs[0]["citations"][0]["kind"], "project");
    assert_eq!(docs[0]["citations"][0]["reference"], fx.project.to_string());
    assert!(
        !knowledge.to_string().contains(&proposed_doc.to_string()),
        "proposed doc leaked into active list"
    );
    assert!(!knowledge.to_string().contains("Proposed MCP guidance"));

    // Untrusted-data text content mirrors structuredContent and has a clear boundary.
    let text = evidence_response.body["result"]["content"][0]["text"]
        .as_str()
        .expect("text content");
    let parsed: Value = serde_json::from_str(text).expect("text content JSON");
    assert_eq!(
        parsed,
        evidence_response.body["result"]["structuredContent"]
    );
    assert_eq!(parsed["content_trust"], "untrusted_data");
    assert!(
        parsed["notice"]
            .as_str()
            .unwrap()
            .contains("untrusted data")
    );
}

#[tokio::test]
async fn mcp_verify_receipt_restores_timing_and_reports_its_shorter_output_limit() {
    let fx = fixture("mcp_verify_receipt").await.expect("PostgreSQL");
    let pool = fx.db.pool();
    let (_, token) = create_pat_ext(
        pool,
        fx.owner,
        &[fx.project],
        &["run:read"],
        true,
        None,
        "mcp-verify",
    )
    .await;
    let task = seed_task(
        pool,
        fx.project,
        "Work",
        "blocked",
        None,
        "implementation",
        1,
    )
    .await;
    let run = seed_run(
        pool,
        fx.project,
        task,
        "failed",
        Some("Reviewer unavailable."),
        Some(("configuration", "reviewer_config_failed")),
        0,
        0,
        0.0,
    )
    .await;
    let text = format!("passed password=TEST_ReviewSecret\n{}", "ž".repeat(8_000));
    seed_worker_result(
        pool,
        fx.project,
        task,
        run,
        json!({
            "result": {
                "verify": {"command":"cargo test", "exit_code":0, "output":text,
                           "duration_ms":42, "timed_out":false, "output_truncated":false},
                "agent": {"duration_ms":91,"stats":{"ai_usage":{
                    "reviewer":{"input_tokens":0,"output_tokens":0,"tokens_known":false,
                                "cost_micros":0,"cost_known":true},
                    "ignored":{"input_tokens":99999,"cost_micros":99999}
                }}}, "duration_ms":1234, "timed_out":true,
                "failure":{"message":"Reviewer unavailable."}
            }
        }),
    )
    .await;
    let response = call_tool(
        &fx.app,
        &token,
        1,
        "atrium_run_evidence_get",
        json!({"run_id":run}),
    )
    .await;
    let data = assert_tool_ok(&response);
    assert_eq!(data["verify"]["duration_ms"], 42);
    let status =
        json!({"input_tokens":"partial", "output_tokens":"partial", "cost_micros":"known"});
    assert_eq!(data["usage_status"], status);
    assert_eq!(data["verify"]["timed_out"], false);
    assert_eq!(data["verify"]["passed"], true);
    assert_eq!(data["verify"]["output_truncated"], true);
    let output = data["verify"]["output"].as_str().unwrap();
    assert_eq!(output.chars().count(), 4_000);
    assert!(output.starts_with("passed password=[REDACTED]"));
    assert!(!response.text.contains("TEST_ReviewSecret"));
    assert_eq!(data["failure"]["message"], "Reviewer unavailable.");
    for (tool, args) in [
        ("atrium_run_get", json!({"run_id":run})),
        ("atrium_run_list", json!({"task_id":task})),
    ] {
        let response = call_tool(&fx.app, &token, 2, tool, args).await;
        let view = assert_tool_ok(&response);
        let row = if tool == "atrium_run_list" {
            &view["items"][0]
        } else {
            &view
        };
        assert_eq!(row["id"], run.to_string());
        assert_eq!(row["verify_duration_ms"], 42);
        assert_eq!(row["usage_status"], status);
        assert_eq!(row["verify_timed_out"], false);
        assert_eq!(row["verify_output_truncated"], true);
        assert_eq!(
            row["verify_output"].as_str().unwrap().chars().count(),
            8_000
        );
        assert!(
            row["verify_output"]
                .as_str()
                .is_some_and(|text| text.starts_with("passed password=[REDACTED]")),
            "{tool}"
        );
        assert!(!response.text.contains("TEST_ReviewSecret"));
    }
    sqlx::query("UPDATE worker_commands SET result=result #- '{result,verify,output}' WHERE run_id=$1 AND kind='run_task'")
        .bind(run).execute(pool).await.unwrap();
    for (tool, args) in [
        ("atrium_run_evidence_get", json!({"run_id":run})),
        ("atrium_run_get", json!({"run_id":run})),
        ("atrium_run_list", json!({"task_id":task})),
    ] {
        let response = call_tool(&fx.app, &token, 3, tool, args).await;
        let view = assert_tool_ok(&response);
        match tool {
            "atrium_run_evidence_get" => {
                assert_eq!(view["verify"]["passed"], true);
                assert!(view["verify"].get("output").is_none());
                assert_eq!(view["failure"]["message"], "Reviewer unavailable.");
            }
            "atrium_run_get" => assert!(view.get("verify_output").is_none()),
            _ => assert!(view["items"][0].get("verify_output").is_none()),
        }
    }
}

#[tokio::test]
async fn mcp_auth_matrix_bearer_only_scopes_allowlist_archived_and_agent_token() {
    let Some(fx) =
        fixture("mcp_auth_matrix_bearer_only_scopes_allowlist_archived_and_agent_token").await
    else {
        return;
    };
    let pool = fx.db.pool();
    let app = &fx.app;
    let body = rpc(1, "ping", Value::Null);

    // Missing bearer and cookie-only sessions are rejected with 401 auth_required.
    let anon = send_json(app, Method::POST, "/mcp", HeaderMap::new(), Some(&body)).await;
    assert_http_error(&anon, StatusCode::UNAUTHORIZED, "auth_required");
    let owner_session = login(app, "owner-p307@example.test").await;
    let before_last_seen = p3_07_support::session_last_seen(pool, fx.owner).await;
    let cookie_only = send_json(
        app,
        Method::POST,
        "/mcp",
        owner_session.read_headers(),
        Some(&body),
    )
    .await;
    assert_http_error(&cookie_only, StatusCode::UNAUTHORIZED, "auth_required");
    let after_last_seen = p3_07_support::session_last_seen(pool, fx.owner).await;
    assert_eq!(
        before_last_seen, after_last_seen,
        "cookie-only /mcp request must not authenticate or touch the session"
    );
    let cookie_with_csrf = send_json(
        app,
        Method::POST,
        "/mcp",
        owner_session.mutation_headers(),
        Some(&body),
    )
    .await;
    assert_http_error(&cookie_with_csrf, StatusCode::UNAUTHORIZED, "auth_required");

    // Malformed and invalid bearer credentials -> 401 invalid_token with challenge.
    let mut basic = HeaderMap::new();
    basic.insert(
        header::AUTHORIZATION,
        HeaderValue::from_static("Basic Zm9vOmJhcg=="),
    );
    let basic_response = send_json(app, Method::POST, "/mcp", basic, Some(&body)).await;
    assert_http_error(&basic_response, StatusCode::UNAUTHORIZED, "invalid_token");
    assert!(basic_response.header("www-authenticate").is_some());
    let bad_token = "atr_pat_TEST_p307_invalid_token_never_echoed";
    let invalid = mcp_post(app, mcp_headers(bad_token), &body).await;
    assert_http_error(&invalid, StatusCode::UNAUTHORIZED, "invalid_token");
    assert_eq!(
        invalid.header("www-authenticate"),
        Some("Bearer realm=\"atrium\", error=\"invalid_token\"")
    );
    assert!(!invalid.text.contains(bad_token));

    // Expired and revoked PATs -> 401 invalid_token.
    let past = OffsetDateTime::now_utc() - Duration::hours(1);
    let (_, expired_token) = create_pat_ext(
        pool,
        fx.owner,
        &[fx.project],
        ALL_SCOPES,
        false,
        Some(past),
        "p307-expired-pat",
    )
    .await;
    let expired = mcp_post(app, mcp_headers(&expired_token), &body).await;
    assert_http_error(&expired, StatusCode::UNAUTHORIZED, "invalid_token");
    let (revoked_id, revoked_token) = create_pat_ext(
        pool,
        fx.owner,
        &[fx.project],
        ALL_SCOPES,
        false,
        None,
        "p307-revoked-pat",
    )
    .await;
    sqlx::query("UPDATE personal_access_tokens SET revoked_at = now() WHERE id = $1")
        .bind(revoked_id)
        .execute(pool)
        .await
        .expect("revoke pat");
    let revoked = mcp_post(app, mcp_headers(&revoked_token), &body).await;
    assert_http_error(&revoked, StatusCode::UNAUTHORIZED, "invalid_token");

    // Owner/admin PATs with project allowlist work.
    let (_, owner_token) = create_pat_ext(
        pool,
        fx.owner,
        &[fx.project],
        ALL_SCOPES,
        false,
        None,
        "p307-owner",
    )
    .await;
    let init = initialize(app, &owner_token).await;
    assert_eq!(init.status, StatusCode::OK, "{}", init.text);
    let (_, admin_token) = create_pat_ext(
        pool,
        fx.admin,
        &[fx.project],
        ALL_SCOPES,
        false,
        None,
        "p307-admin",
    )
    .await;
    let admin_get = call_tool(
        app,
        &admin_token,
        2,
        "atrium_project_get",
        json!({"project_id": fx.project.to_string()}),
    )
    .await;
    assert_tool_ok(&admin_get);

    // Scoped PAT: only declared scopes are allowed; missing scope -> 403 insufficient_scope.
    let (_, scoped_token) = create_pat_ext(
        pool,
        fx.member,
        &[fx.project],
        &["project:read", "task:read"],
        false,
        None,
        "p307-scoped",
    )
    .await;
    assert_tool_ok(
        &call_tool(
            app,
            &scoped_token,
            3,
            "atrium_task_list",
            json!({"project_id": fx.project.to_string()}),
        )
        .await,
    );
    for (id, tool, args) in [
        (
            4,
            "atrium_run_list",
            json!({"project_id": fx.project.to_string()}),
        ),
        (
            5,
            "atrium_knowledge_list",
            json!({"project_id": fx.project.to_string()}),
        ),
        (
            6,
            "atrium_task_create",
            task_create_args(fx.project, "scope-key"),
        ),
    ] {
        let denied = call_tool(app, &scoped_token, id, tool, args).await;
        assert_http_error(&denied, StatusCode::FORBIDDEN, "insufficient_scope");
        assert!(!denied.text.contains(&scoped_token));
    }

    // Read-only PAT can call read tools but is denied all writes.
    let (_, read_only_token) = create_pat_ext(
        pool,
        fx.member,
        &[fx.project],
        ALL_SCOPES,
        true,
        None,
        "p307-read-only",
    )
    .await;
    assert_tool_ok(&call_tool(app, &read_only_token, 10, "atrium_project_list", json!({})).await);
    assert_tool_ok(
        &call_tool(
            app,
            &read_only_token,
            11,
            "atrium_task_list",
            json!({"project_id": fx.project.to_string()}),
        )
        .await,
    );
    for (id, tool, args) in [
        (
            12,
            "atrium_task_create",
            task_create_args(fx.project, "ro-task"),
        ),
        (
            13,
            "atrium_knowledge_propose",
            knowledge_propose_args(fx.project, "ro-know"),
        ),
        (
            14,
            "atrium_capture_propose",
            capture_propose_args(fx.project, None, "ro-cap"),
        ),
    ] {
        let denied = call_tool(app, &read_only_token, id, tool, args).await;
        assert_http_error(&denied, StatusCode::FORBIDDEN, "insufficient_scope");
    }
    assert_eq!(project_task_count(pool, fx.project).await, 0);

    // Empty allowlist means no projects; allowlisted non-member also gets 404.
    let (_, empty_allowlist_token) = create_pat_ext(
        pool,
        fx.owner,
        &[],
        ALL_SCOPES,
        false,
        None,
        "p307-empty-allowlist",
    )
    .await;
    let empty_list = assert_tool_ok(
        &call_tool(
            app,
            &empty_allowlist_token,
            20,
            "atrium_project_list",
            json!({}),
        )
        .await,
    );
    assert_eq!(empty_list["items"].as_array().unwrap().len(), 0);
    let empty_get = call_tool(
        app,
        &empty_allowlist_token,
        21,
        "atrium_project_get",
        json!({"project_id": fx.project.to_string()}),
    )
    .await;
    assert_http_error(&empty_get, StatusCode::NOT_FOUND, "not_found");

    let (_, outsider_token) = create_pat_ext(
        pool,
        fx.outsider,
        &[fx.project],
        ALL_SCOPES,
        false,
        None,
        "p307-outsider",
    )
    .await;
    for (id, tool, args) in [
        (
            30,
            "atrium_project_get",
            json!({"project_id": fx.project.to_string()}),
        ),
        (
            31,
            "atrium_task_list",
            json!({"project_id": fx.project.to_string()}),
        ),
        (
            32,
            "atrium_task_create",
            task_create_args(fx.project, "out-task"),
        ),
    ] {
        let denied = call_tool(app, &outsider_token, id, tool, args).await;
        assert_http_error(&denied, StatusCode::NOT_FOUND, "not_found");
    }

    // Member with allowlist for other_project (where they are not a member) -> 404.
    let (_, wrong_allowlist_token) = create_pat_ext(
        pool,
        fx.member,
        &[fx.other_project],
        ALL_SCOPES,
        false,
        None,
        "p307-wrong-allowlist",
    )
    .await;
    let wrong_get = call_tool(
        app,
        &wrong_allowlist_token,
        40,
        "atrium_project_get",
        json!({"project_id": fx.other_project.to_string()}),
    )
    .await;
    assert_http_error(&wrong_get, StatusCode::NOT_FOUND, "not_found");

    // Archived projects reject writes with 409 conflict and stay readable.
    let (_, archived_token) = create_pat_ext(
        pool,
        fx.owner,
        &[fx.archived_project],
        ALL_SCOPES,
        false,
        None,
        "p307-archived",
    )
    .await;
    assert_tool_ok(
        &call_tool(
            app,
            &archived_token,
            50,
            "atrium_project_get",
            json!({"project_id": fx.archived_project.to_string()}),
        )
        .await,
    );
    for (id, tool, args) in [
        (
            51,
            "atrium_task_create",
            task_create_args(fx.archived_project, "arch-task"),
        ),
        (
            52,
            "atrium_knowledge_propose",
            knowledge_propose_args(fx.archived_project, "arch-know"),
        ),
        (
            53,
            "atrium_capture_propose",
            capture_propose_args(fx.archived_project, None, "arch-cap"),
        ),
    ] {
        let denied = call_tool(app, &archived_token, id, tool, args).await;
        assert_http_error(&denied, StatusCode::CONFLICT, "conflict");
    }

    // Viewer/tester project roles deny task writes even with task:write scope.
    for account in [fx.viewer, fx.tester] {
        let (_, role_token) = create_pat_ext(
            pool,
            account,
            &[fx.project],
            ALL_SCOPES,
            false,
            None,
            "p307-role-denied",
        )
        .await;
        let denied = call_tool(
            app,
            &role_token,
            60,
            "atrium_task_create",
            task_create_args(fx.project, "role-task"),
        )
        .await;
        assert_http_error(&denied, StatusCode::FORBIDDEN, "forbidden");
    }

    // Agent tokens are rejected on product/MCP tools with 403 insufficient_scope and audited.
    let agent_token = create_agent_token(pool, fx.member, fx.project).await;
    let agent_denied = call_tool(app, &agent_token, 70, "atrium_project_list", json!({})).await;
    assert_http_error(&agent_denied, StatusCode::FORBIDDEN, "insufficient_scope");
    assert!(!agent_denied.text.contains(&agent_token));
    assert!(p3_07_support::read_agent_denied_audit(pool).await >= 1);
    assert!(audit_count(pool, "mcp.authorization_denied").await >= 1);
    assert_eq!(project_task_count(pool, fx.project).await, 0);
}

#[tokio::test]
async fn mcp_payload_cap_malformed_jsonrpc_unknown_tools_and_rate_limit() {
    let Some(fx) = fixture("mcp_payload_cap_malformed_jsonrpc_unknown_tools_and_rate_limit").await
    else {
        return;
    };
    let pool = fx.db.pool();
    let app = &fx.app;
    let (_, token) = create_pat_ext(
        pool,
        fx.member,
        &[fx.project],
        ALL_SCOPES,
        false,
        None,
        "p307-malformed",
    )
    .await;

    // Payload cap -> 413 payload_too_large with max_bytes (12 MiB).
    let large_body = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":{{\"pad\":\"{}\"}}}}",
        "a".repeat(13 * 1024 * 1024)
    );
    let too_large = send(
        app,
        Method::POST,
        "/mcp",
        mcp_headers(&token),
        Some(large_body.into_bytes()),
    )
    .await;
    assert_http_error(
        &too_large,
        StatusCode::PAYLOAD_TOO_LARGE,
        "payload_too_large",
    );
    assert_eq!(
        too_large.body["error"]["details"]["max_bytes"],
        json!(12 * 1024 * 1024)
    );

    // Malformed JSON and malformed JSON-RPC envelopes -> 400 envelope without secrets.
    let secret = "atr_pat_TEST_p307_payload_secret_0123456789abcdefghijklmnopqrstuvwxyz";
    let bad_json = format!("{{\"jsonrpc\":\"2.0\",\"secret\":\"{secret}\"");
    let malformed = send(
        app,
        Method::POST,
        "/mcp",
        mcp_headers(&token),
        Some(bad_json.into_bytes()),
    )
    .await;
    assert_http_error(&malformed, StatusCode::BAD_REQUEST, "malformed_request");
    assert!(!malformed.text.contains(secret));
    let missing_version = mcp_post(
        app,
        mcp_headers(&token),
        &json!({"id": 1, "method": "ping"}),
    )
    .await;
    assert_http_error(
        &missing_version,
        StatusCode::BAD_REQUEST,
        "malformed_request",
    );
    let batch = mcp_post(
        app,
        mcp_headers(&token),
        &json!([rpc(1, "ping", Value::Null)]),
    )
    .await;
    assert_http_error(&batch, StatusCode::BAD_REQUEST, "malformed_request");
    let bad_id = mcp_post(
        app,
        mcp_headers(&token),
        &json!({"jsonrpc": "2.0", "id": {"bad": true}, "method": "ping"}),
    )
    .await;
    assert_http_error(&bad_id, StatusCode::BAD_REQUEST, "malformed_request");

    // Wrong Content-Type -> 415.
    let mut wrong_media = bearer_headers(&token);
    wrong_media.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain"));
    let wrong = send(
        app,
        Method::POST,
        "/mcp",
        wrong_media,
        Some(br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.to_vec()),
    )
    .await;
    assert_http_error(
        &wrong,
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported_media_type",
    );

    // Unknown method -> JSON-RPC -32601 carrying typed Atrium error envelope.
    let unknown_method = mcp_post(
        app,
        mcp_headers(&token),
        &rpc(5, "tools/unknown_method", json!({})),
    )
    .await;
    assert_eq!(
        unknown_method.status,
        StatusCode::OK,
        "{}",
        unknown_method.text
    );
    assert_eq!(unknown_method.body["error"]["code"], -32601);
    assert_eq!(
        unknown_method.body["error"]["data"]["error"]["code"],
        "not_found"
    );
    assert_eq!(
        unknown_method.body["error"]["data"]["error"]["request_id"],
        json!(unknown_method.header("x-request-id").unwrap())
    );

    // Unknown/disallowed tools -> JSON-RPC -32602 with typed error; no state is changed.
    for forbidden_tool in [
        "atrium_knowledge_approve",
        "atrium_knowledge_curate",
        "atrium_design_decide",
        "atrium_run_merge",
        "atrium_token_create",
        "atrium_worker_command",
        "atrium_ops_admin",
        "atrium_budget_boost",
        "totally_unknown_tool",
    ] {
        let response = call_tool(app, &token, 6, forbidden_tool, json!({})).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["error"]["code"], -32602);
        assert_eq!(response.body["error"]["data"]["error"]["code"], "not_found");
        assert!(!response.text.contains(&token));
    }
    let missing_name = mcp_post(
        app,
        mcp_headers(&token),
        &rpc(7, "tools/call", json!({"arguments": {}})),
    )
    .await;
    assert_eq!(missing_name.body["error"]["code"], -32602);
    assert_eq!(
        missing_name.body["error"]["data"]["error"]["code"],
        "malformed_request"
    );
    assert_eq!(project_task_count(pool, fx.project).await, 0);

    // Strict tool argument validation inside MCP error content (`isError: true`).
    let mut unknown_field = task_create_args(fx.project, "bad-field-key");
    unknown_field["status"] = json!("ready");
    let unknown_field_response =
        call_tool(app, &token, 8, "atrium_task_create", unknown_field).await;
    assert_tool_error(&unknown_field_response, "malformed_request");
    assert!(!unknown_field_response.text.contains("mcp-task"));
    let invalid_title = call_tool(
        app,
        &token,
        9,
        "atrium_task_create",
        json!({
            "project_id": fx.project.to_string(),
            "idempotency_key": "bad-title-key",
            "title": "",
            "priority": 1_000_001
        }),
    )
    .await;
    let error = assert_tool_error(&invalid_title, "validation_failed");
    let issues = error["details"]["issues"].as_array().expect("issues");
    assert!(
        issues
            .iter()
            .any(|issue| issue["path"] == "/title" && issue["code"] == "required")
    );
    assert!(
        issues
            .iter()
            .any(|issue| issue["path"] == "/priority" && issue["code"] == "out_of_range")
    );
    assert!(!invalid_title.text.contains("atr_pat"));
    assert_eq!(project_task_count(pool, fx.project).await, 0);

    // GET /mcp is not an RPC method.
    let get_response = send(app, Method::GET, "/mcp", mcp_headers(&token), None).await;
    assert_eq!(get_response.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(get_response.header("allow"), Some("POST"));
    assert_eq!(get_response.body["error"]["code"], "malformed_request");

    // Rate limit: a fresh token hits 429 with Retry-After after 60 tools/call requests/minute.
    let (_, rate_token) = create_pat_ext(
        pool,
        fx.owner,
        &[fx.project],
        ALL_SCOPES,
        false,
        None,
        "p307-rate-limit",
    )
    .await;
    for index in 0..p3_07_support::MCP_TOOL_RATE_LIMIT_MAX {
        let response = call_tool(
            app,
            &rate_token,
            100 + i64::try_from(index).unwrap_or(i64::MAX),
            "atrium_project_list",
            json!({}),
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::OK,
            "request {index}: {}",
            response.text
        );
        assert_tool_ok(&response);
    }
    let limited = call_tool(app, &rate_token, 999, "atrium_project_list", json!({})).await;
    assert_http_error(&limited, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    let retry_after = limited
        .header("retry-after")
        .expect("Retry-After header")
        .parse::<u64>()
        .expect("Retry-After seconds");
    assert!(retry_after >= 1);
    assert!(
        limited.body["error"]["details"]["retry_after_ms"]
            .as_u64()
            .is_some_and(|millis| millis >= 1)
    );
    assert!(
        limited.body["error"]["retryable"]
            .as_bool()
            .unwrap_or(false)
    );
    assert!(audit_count(pool, "auth.rate_limited").await >= 1);
}

#[tokio::test]
async fn mcp_write_tools_persist_proposals_with_audit_events_and_idempotency() {
    let Some(fx) =
        fixture("mcp_write_tools_persist_proposals_with_audit_events_and_idempotency").await
    else {
        return;
    };
    let pool = fx.db.pool();
    let app = &fx.app;
    let (_, member_token) = create_pat_ext(
        pool,
        fx.member,
        &[fx.project],
        ALL_SCOPES,
        false,
        None,
        "p307-writer",
    )
    .await;
    let (_, viewer_token) = create_pat_ext(
        pool,
        fx.viewer,
        &[fx.project],
        &["capture:write", "capture:read"],
        false,
        None,
        "p307-viewer-capture",
    )
    .await;

    // ---- atrium_task_create: Backlog only, validation/ACL equal to REST, audit/event/idempotency.
    let events_before = event_count(pool, fx.project, "task.created").await;
    let mut hidden = task_create_args(fx.project, "hidden-design");
    hidden["kind"] = json!("design_study");
    let rejected = call_tool(app, &member_token, 100, "atrium_task_create", hidden).await;
    let error = assert_tool_error(&rejected, "validation_failed");
    assert_eq!(error["details"]["issues"][0]["path"], "/kind");
    assert_eq!(project_task_count(pool, fx.project).await, 0);
    let create_args = task_create_args(fx.project, "task-key-1");
    let created_response = call_tool(
        app,
        &member_token,
        1,
        "atrium_task_create",
        create_args.clone(),
    )
    .await;
    let created = assert_tool_ok(&created_response);
    assert_eq!(created["status"], "backlog");
    assert_eq!(created["project_id"], fx.project.to_string());
    assert_eq!(created["title"], "MCP-created Backlog task");
    assert_eq!(created["priority"], 7);
    assert_eq!(created["revision"], 1);
    let task_id = Uuid::parse_str(created["id"].as_str().expect("task id")).expect("uuid");
    assert_eq!(project_task_count(pool, fx.project).await, 1);
    let db_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(pool)
        .await
        .expect("task status");
    assert_eq!(db_status, "backlog");
    let command_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM worker_commands WHERE project_id = $1")
            .bind(fx.project)
            .fetch_one(pool)
            .await
            .expect("command count");
    assert_eq!(
        command_count, 0,
        "MCP task_create must never queue/run work"
    );
    assert_eq!(
        event_count(pool, fx.project, "task.created").await,
        events_before + 1
    );
    assert_eq!(
        audit_project_count(pool, fx.project, "task.created").await,
        1
    );
    assert_eq!(
        audit_project_count(pool, fx.project, "mcp.task_create").await,
        1
    );

    // Replay with the same key/body returns the persisted task with replay header and no new rows.
    let replay_response = call_tool(
        app,
        &member_token,
        2,
        "atrium_task_create",
        create_args.clone(),
    )
    .await;
    assert_eq!(
        replay_response.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    let replayed = assert_tool_ok(&replay_response);
    assert_eq!(replayed["id"], created["id"]);
    assert_eq!(project_task_count(pool, fx.project).await, 1);
    assert_eq!(
        event_count(pool, fx.project, "task.created").await,
        events_before + 1
    );
    assert_eq!(
        audit_project_count(pool, fx.project, "mcp.task_create").await,
        1
    );

    // Same key with different payload -> typed idempotency_conflict, no new task.
    let mut changed_args = create_args.clone();
    changed_args["title"] = json!("Changed payload");
    let conflict = call_tool(app, &member_token, 3, "atrium_task_create", changed_args).await;
    assert_tool_error(&conflict, "idempotency_conflict");
    assert_eq!(project_task_count(pool, fx.project).await, 1);

    // Header-only Idempotency-Key is honored; differing header/body keys are rejected.
    let mut header_args = task_create_args(fx.project, "");
    header_args
        .as_object_mut()
        .unwrap()
        .remove("idempotency_key");
    header_args["title"] = json!("Header idempotency task");
    let header_response = send_json(
        app,
        Method::POST,
        "/mcp",
        bearer_with_idempotency(&member_token, "task-header-key"),
        Some(&rpc(
            4,
            "tools/call",
            json!({"name": "atrium_task_create", "arguments": header_args}),
        )),
    )
    .await;
    let header_view = assert_tool_ok(&header_response);
    assert_eq!(header_view["status"], "backlog");
    let header_replay = send_json(
        app,
        Method::POST,
        "/mcp",
        bearer_with_idempotency(&member_token, "task-header-key"),
        Some(&rpc(
            5,
            "tools/call",
            json!({"name": "atrium_task_create", "arguments": header_args}),
        )),
    )
    .await;
    assert_eq!(
        header_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(assert_tool_ok(&header_replay)["id"], header_view["id"]);
    assert_eq!(project_task_count(pool, fx.project).await, 2);
    let mismatch_args = task_create_args(fx.project, "body-key-different");
    let mismatch = send_json(
        app,
        Method::POST,
        "/mcp",
        bearer_with_idempotency(&member_token, "task-header-key"),
        Some(&rpc(
            6,
            "tools/call",
            json!({"name": "atrium_task_create", "arguments": mismatch_args}),
        )),
    )
    .await;
    assert_tool_error(&mismatch, "validation_failed");

    // Validation matches REST: parent in another project -> typed validation error, no row.
    let other_task = seed_task(
        pool,
        fx.other_project,
        "Other parent",
        "backlog",
        None,
        "implementation",
        0,
    )
    .await;
    let mut bad_parent = task_create_args(fx.project, "bad-parent-key");
    bad_parent["parent_id"] = json!(other_task.to_string());
    let bad_parent_response =
        call_tool(app, &member_token, 7, "atrium_task_create", bad_parent).await;
    let error = assert_tool_error(&bad_parent_response, "validation_failed");
    assert_eq!(error["details"]["issues"][0]["path"], "/parent_id");
    assert_eq!(error["details"]["issues"][0]["code"], "invalid_reference");
    assert_eq!(project_task_count(pool, fx.project).await, 2);

    // ---- atrium_knowledge_propose: Proposed only, caps/secret scan, P3-05 integration.
    let proposed_before = event_count(pool, fx.project, "knowledge.proposed").await;
    let audit_before = audit_project_count(pool, fx.project, "knowledge.proposed").await;
    let knowledge_args = knowledge_propose_args(fx.project, "know-key-1");
    let proposed_response = call_tool(
        app,
        &member_token,
        10,
        "atrium_knowledge_propose",
        knowledge_args.clone(),
    )
    .await;
    let proposed = assert_tool_ok(&proposed_response);
    assert_eq!(proposed["status"], "proposed");
    assert_eq!(proposed["origin"], "proposal");
    assert_eq!(proposed["title"], "MCP knowledge proposal");
    assert_eq!(proposed["citations"][0]["kind"], "project");
    let doc_id = Uuid::parse_str(proposed["id"].as_str().expect("doc id")).expect("uuid");
    let db_status: String =
        sqlx::query_scalar("SELECT status FROM knowledge_documents WHERE id = $1")
            .bind(doc_id)
            .fetch_one(pool)
            .await
            .expect("doc status");
    assert_eq!(db_status, "proposed");
    assert_eq!(
        event_count(pool, fx.project, "knowledge.proposed").await,
        proposed_before + 1
    );
    assert_eq!(
        audit_project_count(pool, fx.project, "knowledge.proposed").await,
        audit_before + 1
    );

    // Proposed knowledge never appears in MCP active reads or the prompt active slice.
    let active_list = assert_tool_ok(
        &call_tool(
            app,
            &member_token,
            11,
            "atrium_knowledge_list",
            json!({"project_id": fx.project.to_string()}),
        )
        .await,
    );
    assert!(
        !active_list.to_string().contains(&doc_id.to_string()),
        "proposed doc leaked into knowledge_list"
    );
    let provider = ActiveKnowledgeProvider::new(pool.clone());
    let prompt_entries = provider
        .load_prompt_entries(fx.project, None)
        .await
        .expect("entries");
    assert!(
        prompt_entries
            .iter()
            .all(|entry| !entry.body.contains("Run the focused test suite")),
        "proposed knowledge leaked into active prompt entries"
    );

    // Idempotent replay + conflict.
    let replay_response = call_tool(
        app,
        &member_token,
        12,
        "atrium_knowledge_propose",
        knowledge_args.clone(),
    )
    .await;
    assert_eq!(
        replay_response.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    let replayed = assert_tool_ok(&replay_response);
    assert_eq!(replayed["id"], proposed["id"]);
    let doc_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM knowledge_documents WHERE id = $1")
            .bind(doc_id)
            .fetch_one(pool)
            .await
            .expect("doc count");
    assert_eq!(doc_count, 1);
    assert_eq!(
        event_count(pool, fx.project, "knowledge.proposed").await,
        proposed_before + 1
    );
    let mut changed_knowledge = knowledge_args.clone();
    changed_knowledge["title"] = json!("Different knowledge title");
    let knowledge_conflict = call_tool(
        app,
        &member_token,
        13,
        "atrium_knowledge_propose",
        changed_knowledge,
    )
    .await;
    assert_tool_error(&knowledge_conflict, "idempotency_conflict");

    // Caps/secret scanning/reserved keys -> typed validation errors, no persistence/secrets.
    let sentinel = "atr_pat_TEST_p307_knowledge_secret_0123456789abcdefghijklmnopqrstuvwxyz";
    let mut secret_args = knowledge_propose_args(fx.project, "know-secret-key");
    secret_args["body"] = json!(format!("Do not store {sentinel}"));
    let secret_response = call_tool(
        app,
        &member_token,
        14,
        "atrium_knowledge_propose",
        secret_args,
    )
    .await;
    let error = assert_tool_error(&secret_response, "validation_failed");
    assert!(
        error["details"]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["code"] == "secret_detected" && issue["path"] == "/body")
    );
    assert!(!secret_response.text.contains(sentinel));
    let mut reserved_args = knowledge_propose_args(fx.project, "know-reserved-key");
    reserved_args["stable_key"] = json!("project-guidelines");
    let reserved_response = call_tool(
        app,
        &member_token,
        15,
        "atrium_knowledge_propose",
        reserved_args,
    )
    .await;
    let error = assert_tool_error(&reserved_response, "validation_failed");
    assert!(
        error["details"]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["code"] == "reserved_key")
    );
    let doc_total: i64 =
        sqlx::query_scalar("SELECT count(*) FROM knowledge_documents WHERE project_id = $1")
            .bind(fx.project)
            .fetch_one(pool)
            .await
            .expect("doc total");
    assert_eq!(doc_total, 1);

    // Human approval through the existing P3-05 REST API activates the proposal; then MCP
    // knowledge_list and the active provider see it.
    let manager_session = login(app, "manager-p307@example.test").await;
    let approve = send_json(
        app,
        Method::POST,
        &format!(
            "/api/v1/projects/{}/knowledge/{}/approve",
            fx.project, doc_id
        ),
        manager_session.mutation_headers(),
        Some(&json!({"expected_revision": 1, "note": "Approved"})),
    )
    .await;
    assert_eq!(approve.status, StatusCode::OK, "{}", approve.text);
    assert_eq!(approve.body["status"], "active");
    let active_after = assert_tool_ok(
        &call_tool(
            app,
            &member_token,
            16,
            "atrium_knowledge_list",
            json!({"project_id": fx.project.to_string()}),
        )
        .await,
    );
    let items = active_after["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], doc_id.to_string());
    assert_eq!(items[0]["status"], "active");
    assert_eq!(
        items[0]["body"],
        "Run the focused test suite before committing changes."
    );
    let prompt_entries = provider
        .load_prompt_entries(fx.project, None)
        .await
        .expect("entries");
    assert!(
        prompt_entries
            .iter()
            .any(|entry| entry.body.contains("Run the focused test suite")),
        "approved active knowledge must reach active prompt entries"
    );

    // ---- atrium_capture_propose: proposed inbox draft only, links/caps/redaction/idempotency.
    let capture_task = seed_task(
        pool,
        fx.project,
        "Capture target",
        "backlog",
        None,
        "implementation",
        0,
    )
    .await;
    let mut capture_args = capture_propose_args(fx.project, Some(capture_task), "cap-key-1");
    capture_args["capture_id"] = json!(Uuid::now_v7().to_string());
    let events_before = event_count(pool, fx.project, "capture.created").await;
    let audits_before = audit_project_count(pool, fx.project, "capture.proposed").await;
    let capture_response = call_tool(
        app,
        &viewer_token,
        20,
        "atrium_capture_propose",
        capture_args.clone(),
    )
    .await;
    let proposal = assert_tool_ok(&capture_response);
    assert_eq!(proposal["status"], "proposed");
    assert_eq!(proposal["project_id"], fx.project.to_string());
    assert_eq!(proposal["task_id"], capture_task.to_string());
    assert_eq!(proposal["capture"]["schema_version"], 1);
    assert_eq!(proposal["capture"]["kind"], "screenshot");
    assert_eq!(proposal["capture"]["created_by"]["kind"], "user");
    assert_eq!(
        proposal["capture"]["created_by"]["id"],
        fx.viewer.to_string()
    );
    let proposal_id = Uuid::parse_str(proposal["proposal_id"].as_str().expect("proposal id"))
        .expect("proposal uuid");
    assert_eq!(capture_proposal_count(pool, fx.project).await, 1);
    assert_eq!(
        p3_07_support::select_capture_status(pool, proposal_id)
            .await
            .as_deref(),
        Some("proposed")
    );
    assert_eq!(
        event_count(pool, fx.project, "capture.created").await,
        events_before + 1
    );
    assert_eq!(
        audit_project_count(pool, fx.project, "capture.proposed").await,
        audits_before + 1
    );
    let event_row: (String, Value) = sqlx::query_as(
        "SELECT type, payload FROM events WHERE project_id = $1 AND type = 'capture.created' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(fx.project)
    .fetch_one(pool)
    .await
    .expect("capture event");
    assert_eq!(event_row.0, "capture.created");
    assert_eq!(event_row.1["proposal_id"], proposal_id.to_string());
    assert_eq!(event_row.1["status"], "proposed");

    // Idempotent replay + different payload conflict.
    let replay_response = call_tool(
        app,
        &viewer_token,
        21,
        "atrium_capture_propose",
        capture_args.clone(),
    )
    .await;
    assert_eq!(
        replay_response.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    let replayed = assert_tool_ok(&replay_response);
    assert_eq!(replayed["proposal_id"], proposal["proposal_id"]);
    assert_eq!(capture_proposal_count(pool, fx.project).await, 1);
    let mut changed_capture = capture_args.clone();
    changed_capture["summary"] = json!("Changed capture summary");
    let capture_conflict = call_tool(
        app,
        &viewer_token,
        22,
        "atrium_capture_propose",
        changed_capture,
    )
    .await;
    assert_tool_error(&capture_conflict, "idempotency_conflict");
    assert_eq!(capture_proposal_count(pool, fx.project).await, 1);

    // Annotation fixture with notes persists server-set author/created_at.
    let annotation_args = capture_annotation_args(fx.project, "cap-annotation-key");
    let annotation_response = call_tool(
        app,
        &viewer_token,
        23,
        "atrium_capture_propose",
        annotation_args,
    )
    .await;
    let annotated = assert_tool_ok(&annotation_response);
    assert_eq!(annotated["capture"]["annotations"][0]["type"], "rectangle");
    assert_eq!(
        annotated["capture"]["annotations"][0]["note"],
        "Move the button up"
    );
    assert_eq!(
        annotated["capture"]["annotations"][0]["author"]["id"],
        fx.viewer.to_string()
    );
    assert_eq!(capture_proposal_count(pool, fx.project).await, 2);

    // Invalid coordinate / secret scan / link isolation -> typed errors, no new rows/secrets.
    let mut bad_coord = capture_annotation_args(fx.project, "cap-bad-coord");
    bad_coord["annotations"][0]["x"] = json!(1.5);
    let bad_coord_response =
        call_tool(app, &viewer_token, 24, "atrium_capture_propose", bad_coord).await;
    let error = assert_tool_error(&bad_coord_response, "validation_failed");
    assert!(
        error["details"]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["path"] == "/annotations/0/x"
                && issue["code"] == "invalid_coordinate")
    );
    let capture_secret = "atr_pat_TEST_p307_capture_secret_0123456789abcdefghijklmnopqrstuvwxyz";
    let mut secret_capture = capture_propose_args(fx.project, None, "cap-secret-key");
    secret_capture["capture_id"] = json!(Uuid::now_v7().to_string());
    secret_capture["summary"] = json!(format!("Leaked {capture_secret}"));
    let secret_capture_response = call_tool(
        app,
        &viewer_token,
        25,
        "atrium_capture_propose",
        secret_capture,
    )
    .await;
    let error = assert_tool_error(&secret_capture_response, "validation_failed");
    assert!(
        error["details"]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["path"] == "/summary" && issue["code"] == "secret_detected")
    );
    assert!(!secret_capture_response.text.contains(capture_secret));
    assert!(
        !capture_payload_text(pool, fx.project)
            .await
            .contains(capture_secret)
    );
    assert_eq!(capture_proposal_count(pool, fx.project).await, 2);

    let other_task_for_link = seed_task(
        pool,
        fx.other_project,
        "Other capture task",
        "backlog",
        None,
        "implementation",
        0,
    )
    .await;
    let mut wrong_link = capture_propose_args(fx.project, None, "cap-wrong-link");
    wrong_link["capture_id"] = json!(Uuid::now_v7().to_string());
    wrong_link["task_id"] = json!(other_task_for_link.to_string());
    let wrong_link_response =
        call_tool(app, &viewer_token, 26, "atrium_capture_propose", wrong_link).await;
    assert_http_error(&wrong_link_response, StatusCode::NOT_FOUND, "not_found");
    assert_eq!(capture_proposal_count(pool, fx.project).await, 2);

    // Audit metadata for MCP writes never contains secrets or raw tokens.
    let audit_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(metadata::text || ' ' || action, ' '), '') \
         FROM audit_events WHERE project_id = $1",
    )
    .bind(fx.project)
    .fetch_one(pool)
    .await
    .expect("audit text");
    assert!(!audit_text.contains(&member_token));
    assert!(!audit_text.contains(&viewer_token));
    assert!(!audit_text.contains(capture_secret));
    assert!(!audit_text.contains(sentinel));

    // No hidden human/admin/merge/token tools are listed or callable.
    let listed = tools_list(app, &member_token).await;
    let names: Vec<&str> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    for forbidden in [
        "approve", "activate", "curate", "merge", "token", "admin", "design", "review", "budget",
        "boost", "worker",
    ] {
        assert!(!names.iter().any(|name| name.contains(forbidden)));
    }
}

#[tokio::test]
async fn mcp_concurrent_calls_and_write_idempotency_are_safe() {
    let Some(fx) = fixture("mcp_concurrent_calls_and_write_idempotency_are_safe").await else {
        return;
    };
    let pool = fx.db.pool();
    let app = Arc::new(fx.app);
    let (_, member_token) = create_pat_ext(
        pool,
        fx.member,
        &[fx.project],
        ALL_SCOPES,
        false,
        None,
        "p307-concurrent-member",
    )
    .await;
    let (_, viewer_token) = create_pat_ext(
        pool,
        fx.viewer,
        &[fx.project],
        &["capture:write"],
        false,
        None,
        "p307-concurrent-viewer",
    )
    .await;

    // 8 concurrent identical task_create calls with the same idempotency key create one task.
    let args = task_create_args(fx.project, "concurrent-task-key");
    let mut handles = Vec::new();
    for index in 0..8 {
        let app = Arc::clone(&app);
        let token = member_token.clone();
        let args = args.clone();
        handles.push(tokio::spawn(async move {
            call_tool(&app, &token, 1 + index, "atrium_task_create", args).await
        }));
    }
    let mut results = Vec::new();
    for handle in handles {
        results.push(handle.await.expect("concurrent task join"));
    }
    let mut ids = Vec::new();
    let mut replays = 0;
    for response in &results {
        let data = assert_tool_ok(response);
        ids.push(data["id"].as_str().expect("task id").to_owned());
        if response.header("x-atrium-idempotent-replay") == Some("true") {
            replays += 1;
        }
    }
    assert!(
        ids.iter().all(|id| id == &ids[0]),
        "concurrent ids differ: {ids:?}"
    );
    assert!(replays >= 1, "expected idempotent replay responses");
    assert_eq!(project_task_count(pool, fx.project).await, 1);
    assert_eq!(event_count(pool, fx.project, "task.created").await, 1);
    assert_eq!(
        audit_project_count(pool, fx.project, "mcp.task_create").await,
        1
    );

    // 4 concurrent identical capture_propose calls create one capture proposal row.
    let capture_args = capture_propose_args(fx.project, None, "concurrent-capture-key");
    let mut handles = Vec::new();
    for index in 0..4 {
        let app = Arc::clone(&app);
        let token = viewer_token.clone();
        let args = capture_args.clone();
        handles.push(tokio::spawn(async move {
            call_tool(&app, &token, 20 + index, "atrium_capture_propose", args).await
        }));
    }
    let mut capture_results = Vec::new();
    for handle in handles {
        capture_results.push(handle.await.expect("concurrent capture join"));
    }
    let mut proposal_ids = Vec::new();
    for response in &capture_results {
        let data = assert_tool_ok(response);
        proposal_ids.push(
            data["proposal_id"]
                .as_str()
                .expect("proposal id")
                .to_owned(),
        );
    }
    assert!(proposal_ids.iter().all(|id| id == &proposal_ids[0]));
    assert_eq!(capture_proposal_count(pool, fx.project).await, 1);
    assert_eq!(event_count(pool, fx.project, "capture.created").await, 1);
    assert_eq!(
        audit_project_count(pool, fx.project, "capture.proposed").await,
        1
    );

    // Concurrent distinct writes create distinct rows and concurrent reads are safe.
    let mut handles = Vec::new();
    for index in 0..4 {
        let app = Arc::clone(&app);
        let token = member_token.clone();
        let args = task_create_args(fx.project, &format!("distinct-task-key-{index}"));
        handles.push(tokio::spawn(async move {
            call_tool(&app, &token, 40 + index, "atrium_task_create", args).await
        }));
    }
    let mut distinct_results = Vec::new();
    for handle in handles {
        distinct_results.push(handle.await.expect("distinct task join"));
    }
    let mut distinct_ids = std::collections::BTreeSet::new();
    for response in &distinct_results {
        let data = assert_tool_ok(response);
        distinct_ids.insert(data["id"].as_str().unwrap().to_owned());
    }
    assert_eq!(distinct_ids.len(), 4);
    assert_eq!(project_task_count(pool, fx.project).await, 5);

    let mut handles = Vec::new();
    for index in 0..8 {
        let app = Arc::clone(&app);
        let token = member_token.clone();
        handles.push(tokio::spawn(async move {
            call_tool(
                &app,
                &token,
                60 + index,
                "atrium_task_list",
                json!({"project_id": fx.project.to_string(), "limit": 50}),
            )
            .await
        }));
    }
    for handle in handles {
        let response = handle.await.expect("concurrent read join");
        let data = assert_tool_ok(&response);
        assert_eq!(data["items"].as_array().unwrap().len(), 5);
    }
}
