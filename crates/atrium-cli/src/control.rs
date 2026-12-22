use super::{ApiClient, CliError, api_call_json, ensure_success};
use atrium_contracts::budgets::{
    BudgetLimitsView, TaskBudgetLimitInput, UpdateBudgetLimitsRequest,
};
use atrium_contracts::ids::ProjectId;
use atrium_contracts::mcp::{MCP_PROTOCOL_VERSION, TOOL_LOOP_GET};
use serde_json::{Value, json};

pub(super) fn run(client: &ApiClient, command: &str, args: &[String]) -> Result<Value, CliError> {
    let [action, project, options @ ..] = args else {
        return Err(CliError::usage("expected ACTION PROJECT_ID"));
    };
    let id = ProjectId::parse(project).map_err(|_| CliError::usage("invalid project UUID"))?;
    let base = format!("/api/v1/projects/{project}");
    match (command, action.as_str(), options) {
        ("mcp", "check", []) => check_mcp(client, project),
        ("loop", "show", []) => api_call_json(client, "GET", &format!("{base}/loop"), None, &[]),
        ("loop", "pause" | "resume", _) => api_call_json(
            client,
            "POST",
            &format!("{base}/loop/{action}"),
            Some(&json!({"expected_revision": revision(options)?})),
            &[],
        ),
        ("budget", "show", []) => {
            api_call_json(client, "GET", &format!("{base}/budgets"), None, &[])
        }
        ("budget", "set-daily-tokens", [count, guard @ ..]) => {
            let expected = revision(guard)?;
            let tokens = count
                .parse::<u64>()
                .ok()
                .filter(|v| *v > 0)
                .ok_or_else(|| CliError::usage("expected a positive token count"))?;
            let path = format!("{base}/budgets");
            let current: BudgetLimitsView =
                serde_json::from_value(api_call_json(client, "GET", &path, None, &[])?)
                    .map_err(|_| CliError::api("invalid budget response"))?;
            if current.project_id != id || current.revision != expected {
                return Err(CliError::api(
                    "budget changed; read the current limits before retrying",
                ));
            }
            // PUT replaces every scope. Keep all other dimensions, including per-task caps.
            let body = UpdateBudgetLimitsRequest {
                project_limit_micros: current.project.limit_micros,
                project_limit_tokens: current.project.limit_tokens,
                daily_limit_micros: current.daily.limit_micros,
                daily_limit_tokens: Some(tokens),
                task_limits: current
                    .tasks
                    .into_iter()
                    .map(|limit| TaskBudgetLimitInput {
                        task_id: limit.task_id,
                        limit_micros: limit.limit_micros,
                        limit_tokens: limit.limit_tokens,
                    })
                    .collect(),
                expected_revision: Some(expected),
            };
            api_call_json(client, "PUT", &path, Some(&json!(body)), &[])
        }
        _ => Err(CliError::usage("invalid control command; see --help")),
    }
}

fn revision(args: &[String]) -> Result<u64, CliError> {
    match args {
        [flag, value] if flag == "--expected-revision" => value
            .parse()
            .map_err(|_| CliError::usage("invalid revision")),
        _ => Err(CliError::usage("expected --expected-revision R")),
    }
}

fn check_mcp(client: &ApiClient, project: &str) -> Result<Value, CliError> {
    let init = api_call_json(
        client,
        "POST",
        "/mcp",
        Some(&json!({
            "jsonrpc":"2.0", "id":1, "method":"initialize", "params":{
                "protocolVersion":MCP_PROTOCOL_VERSION, "capabilities":{},
                "clientInfo":{"name":"atrium-cli","version":env!("CARGO_PKG_VERSION")}
            }
        })),
        &[],
    )?;
    if init["result"]["protocolVersion"] != MCP_PROTOCOL_VERSION {
        return Err(CliError::api("unexpected MCP protocol version"));
    }
    let headers = [("MCP-Protocol-Version", MCP_PROTOCOL_VERSION)];
    let notification = client.json_request(
        "POST",
        "/mcp",
        Some(&json!({
            "jsonrpc":"2.0", "method":"notifications/initialized"
        })),
        &headers,
        None,
    )?;
    ensure_success(&notification)?;
    let call = api_call_json(
        client,
        "POST",
        "/mcp",
        Some(&json!({
            "jsonrpc":"2.0", "id":2, "method":"tools/call",
            "params":{"name":TOOL_LOOP_GET,"arguments":{"project_id":project}}
        })),
        &headers,
    )?;
    let data = &call["result"]["structuredContent"]["data"];
    if call["id"] != 2 || call["result"]["isError"] != false || data["project_id"] != project {
        return Err(CliError::api("MCP project check failed"));
    }
    Ok(json!({"protocol":MCP_PROTOCOL_VERSION,"project_id":project,"state":data["state"]}))
}
