//! Deterministic schema export, committed-artifact freshness and `OpenAPI` consistency tests.

#![allow(clippy::too_many_lines)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use atrium_contracts::errors::ErrorCode;
use atrium_contracts::events::{EVENT_CATALOG, KnownEventType};
use atrium_contracts::schema::{
    SCHEMA_ID_BASE, export_all, export_capture_schema, export_errors_schema, export_events_schema,
    export_openapi, export_renderer_schema, export_worker_schema,
};
use serde_json::Value;

fn parse(content: &str) -> Value {
    serde_json::from_str(content).expect("exported schema must be valid JSON")
}

fn resolve_ref<'a>(root: &'a Value, reference: &str) -> Option<&'a Value> {
    if !reference.starts_with("#/") {
        return None;
    }
    let mut current = root;
    for token in reference.trim_start_matches("#/").split('/') {
        let token = token.replace("~1", "/").replace("~0", "~");
        current = current.get(token.as_str())?;
    }
    Some(current)
}

fn assert_internal_refs_resolve(name: &str, root: &Value) {
    let mut refs = Vec::new();
    collect_refs(root, &mut refs);
    for reference in refs {
        assert!(
            resolve_ref(root, reference).is_some(),
            "{name}: unresolved internal reference {reference}"
        );
    }
}

fn collect_refs<'a>(value: &'a Value, refs: &mut Vec<&'a str>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if key == "$ref" {
                    if let Some(reference) = child.as_str() {
                        refs.push(reference);
                    }
                } else {
                    collect_refs(child, refs);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_refs(item, refs);
            }
        }
        _ => {}
    }
}

fn assert_required_arrays_sorted(value: &Value, path: &str) {
    match value {
        Value::Object(map) => {
            if let Some(required) = map.get("required").and_then(Value::as_array) {
                let names: Vec<&str> = required.iter().filter_map(Value::as_str).collect();
                let mut sorted = names.clone();
                sorted.sort_unstable();
                assert_eq!(names, sorted, "required array is not sorted at {path}");
            }
            for (key, child) in map {
                assert_required_arrays_sorted(child, &format!("{path}/{key}"));
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                assert_required_arrays_sorted(item, &format!("{path}/{index}"));
            }
        }
        _ => {}
    }
}

#[test]
fn export_is_deterministic_and_matches_committed_docs_api() {
    let first = export_all();
    let second = export_all();
    assert_eq!(first, second);
    assert_eq!(first.len(), 6);
    let names: Vec<&str> = first.iter().map(|(name, _)| *name).collect();
    let mut sorted_names = names.clone();
    sorted_names.sort_unstable();
    assert_eq!(names, sorted_names);
    assert_eq!(
        names,
        vec![
            "capture.v1.schema.json",
            "errors.schema.json",
            "events.schema.json",
            "openapi.json",
            "renderer-protocol.v1.schema.json",
            "worker-protocol.v1.schema.json",
        ]
    );

    let docs_api_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("docs")
        .join("api");
    for (name, content) in &first {
        assert!(content.ends_with('\n'), "{name} must end with newline");
        assert!(!content.contains('\r'), "{name} must use LF newlines");
        let path = docs_api_dir.join(name);
        let committed = std::fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!(
                "missing committed schema {}: {error}; run `cargo run -p atrium-contracts --example export_contracts`",
                path.display()
            )
        });
        assert_eq!(
            &committed, content,
            "{name} is stale; run `cargo run -p atrium-contracts --example export_contracts`"
        );
    }
}

#[test]
fn export_entry_points_match_export_all() {
    assert_eq!(
        export_errors_schema(),
        export_all()
            .into_iter()
            .find(|(n, _)| *n == "errors.schema.json")
            .unwrap()
            .1
    );
    assert_eq!(
        export_events_schema(),
        export_all()
            .into_iter()
            .find(|(n, _)| *n == "events.schema.json")
            .unwrap()
            .1
    );
    assert_eq!(
        export_worker_schema(),
        export_all()
            .into_iter()
            .find(|(n, _)| *n == "worker-protocol.v1.schema.json")
            .unwrap()
            .1
    );
    assert_eq!(
        export_renderer_schema(),
        export_all()
            .into_iter()
            .find(|(n, _)| *n == "renderer-protocol.v1.schema.json")
            .unwrap()
            .1
    );
    assert_eq!(
        export_capture_schema(),
        export_all()
            .into_iter()
            .find(|(n, _)| *n == "capture.v1.schema.json")
            .unwrap()
            .1
    );
    assert_eq!(
        export_openapi(),
        export_all()
            .into_iter()
            .find(|(n, _)| *n == "openapi.json")
            .unwrap()
            .1
    );
}

#[test]
fn errors_schema_shape_codes_and_dialect() {
    let schema = parse(&export_errors_schema());
    assert_eq!(schema["$id"], format!("{SCHEMA_ID_BASE}errors.schema.json"));
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert_eq!(
        schema["properties"]["error"]["$ref"],
        "#/$defs/ApiErrorBody"
    );
    let required: Vec<&str> = schema["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(required, vec!["error"]);
    let defs = schema["$defs"].as_object().unwrap();
    for expected in [
        "ApiErrorBody",
        "ApiErrorEnvelope",
        "ErrorCode",
        "ErrorDetails",
        "RequestId",
        "ValidationIssue",
        "ValidationLocation",
    ] {
        if expected != "ApiErrorEnvelope" {
            assert!(defs.contains_key(expected), "missing def {expected}");
        }
    }
    let body = &defs["ApiErrorBody"];
    assert!(
        body.get("additionalProperties")
            .is_none_or(|value| value == &Value::Bool(true)),
        "error responses must tolerate unknown fields"
    );
    let body_required: Vec<&str> = body["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(
        body_required,
        vec!["code", "message", "request_id", "retryable"]
    );
    let codes = schema["x-atrium-error-codes"].as_array().unwrap();
    assert_eq!(codes.len(), ErrorCode::KNOWN.len());
    for code in ErrorCode::KNOWN {
        let entry = codes
            .iter()
            .find(|entry| entry["code"] == code.as_str())
            .unwrap_or_else(|| panic!("missing code {}", code.as_str()));
        assert_eq!(entry["http_status"], code.known_http_status().unwrap());
        assert_eq!(entry["retryable"], code.default_retryable());
    }
    let issue_required: Vec<&str> = defs["ValidationIssue"]["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(issue_required, vec!["code", "location", "message", "path"]);
    let location_values: Vec<&str> = defs["ValidationLocation"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|variant| variant["const"].as_str().unwrap())
        .collect();
    assert_eq!(location_values, vec!["body", "query", "path", "header"]);
    assert_internal_refs_resolve("errors", &schema);
    assert_required_arrays_sorted(&schema, "");
}

#[test]
fn events_schema_envelope_catalog_and_payloads() {
    let schema = parse(&export_events_schema());
    assert_eq!(schema["$id"], format!("{SCHEMA_ID_BASE}events.schema.json"));
    assert_eq!(schema["title"], "EventEnvelope");
    assert!(
        schema
            .get("additionalProperties")
            .is_none_or(|value| value == &Value::Bool(true)),
        "event envelopes must tolerate unknown fields"
    );
    let required: Vec<&str> = schema["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(
        required,
        vec![
            "actor",
            "id",
            "occurred_at",
            "payload",
            "seq",
            "stream_id",
            "type",
            "version"
        ]
    );
    let properties = schema["properties"].as_object().unwrap();
    for expected in [
        "id",
        "seq",
        "stream_id",
        "type",
        "version",
        "project_id",
        "occurred_at",
        "actor",
        "resource",
        "payload",
    ] {
        assert!(
            properties.contains_key(expected),
            "missing property {expected}"
        );
    }
    let defs = schema["$defs"].as_object().unwrap();
    let catalog = schema["x-atrium-event-catalog"].as_array().unwrap();
    assert_eq!(catalog.len(), EVENT_CATALOG.len());
    assert_eq!(catalog.len(), KnownEventType::ALL.len());
    for entry in EVENT_CATALOG {
        let schema_entry = catalog
            .iter()
            .find(|candidate| candidate["type"] == entry.event_type.as_str())
            .unwrap_or_else(|| panic!("missing catalog type {}", entry.event_type.as_str()));
        assert_eq!(schema_entry["version"], entry.version);
        assert_eq!(schema_entry["payload_schema"], entry.payload_schema);
        assert!(
            defs.contains_key(entry.payload_schema),
            "missing payload definition {}",
            entry.payload_schema
        );
    }
    assert_internal_refs_resolve("events", &schema);
    assert_required_arrays_sorted(&schema, "");
}

#[test]
fn worker_renderer_and_capture_schemas() {
    let worker = parse(&export_worker_schema());
    assert_eq!(
        worker["$id"],
        format!("{SCHEMA_ID_BASE}worker-protocol.v1.schema.json")
    );
    assert_eq!(worker["x-atrium-protocol-version"], 1);
    assert_eq!(
        worker["x-atrium-command-kinds"],
        serde_json::json!([
            "run_task",
            "merge_run",
            "opencode",
            "command",
            "git",
            "design.render",
            "worker.update"
        ])
    );
    let worker_defs = worker["$defs"].as_object().unwrap();
    for expected in [
        "RegisterRequest",
        "RegisterResponse",
        "HeartbeatRequest",
        "HeartbeatResponse",
        "ClaimRequest",
        "ClaimResponse",
        "CommandEnvelope",
        "CommandPayload",
        "RunTaskPayload",
        "RunTaskTask",
        "RunTaskProject",
        "ReviewerTemplate",
        "KnowledgeCitation",
        "PromptCitationScope",
        "RunTaskFeedback",
        "RunTaskLimits",
        "MergeRunPayload",
        "ProjectRepoContext",
        "RunTaskResult",
        "CommitSummary",
        "VerifyEvidence",
        "AgentRunStats",
        "ReviewerOutcome",
        "RunTaskFailure",
        "MergeRunResult",
        "OpencodeCommandPayload",
        "CommandCommandPayload",
        "GitCommandPayload",
        "DesignRenderCommandPayload",
        "WorkerUpdateCommandPayload",
        "CommandResultRequest",
        "CommandResultPayload",
        "CommandResultResponse",
        "CommandError",
        "WorkerEventBatchRequest",
        "WorkerEventBatchResponse",
        "WorkerView",
        "ApiErrorEnvelope",
    ] {
        assert!(
            worker_defs.contains_key(expected),
            "missing worker def {expected}"
        );
    }
    assert_internal_refs_resolve("worker", &worker);
    assert_required_arrays_sorted(&worker, "");

    let renderer = parse(&export_renderer_schema());
    assert_eq!(
        renderer["$id"],
        format!("{SCHEMA_ID_BASE}renderer-protocol.v1.schema.json")
    );
    assert_eq!(renderer["x-atrium-protocol-version"], 1);
    assert_eq!(renderer["x-atrium-manifest-version"], 1);
    let renderer_defs = renderer["$defs"].as_object().unwrap();
    for expected in [
        "RenderRequest",
        "AdapterMessage",
        "RenderManifest",
        "RenderVariantManifest",
        "RenderArtifact",
        "RendererError",
        "RendererErrorCode",
        "RenderLimits",
    ] {
        assert!(
            renderer_defs.contains_key(expected),
            "missing renderer def {expected}"
        );
    }
    assert_internal_refs_resolve("renderer", &renderer);
    assert_required_arrays_sorted(&renderer, "");

    let capture = parse(&export_capture_schema());
    assert_eq!(
        capture["$id"],
        format!("{SCHEMA_ID_BASE}capture.v1.schema.json")
    );
    assert_eq!(capture["x-atrium-schema-version"], 1);
    assert_eq!(capture["properties"]["schema_version"]["format"], "uint32");
    assert_eq!(
        capture["properties"]["annotations"]["items"]["$ref"],
        "#/$defs/Annotation"
    );
    let capture_defs = capture["$defs"].as_object().unwrap();
    for expected in [
        "Annotation",
        "AnnotationShape",
        "AnnotationStyle",
        "AnnotationTime",
        "Point",
        "VisualRound",
        "TraceDocument",
        "CaptureMedia",
        "CaptureViewport",
        "RoundArtifact",
    ] {
        assert!(
            capture_defs.contains_key(expected),
            "missing capture def {expected}"
        );
    }
    let annotation = &capture_defs["Annotation"];
    let one_of = annotation["oneOf"].as_array().unwrap();
    let mut shape_types = BTreeSet::new();
    for branch in one_of {
        if let Some(kind) = branch["properties"]["type"]["const"].as_str() {
            shape_types.insert(kind.to_owned());
        }
    }
    for kind in ["arrow", "ellipse", "freehand", "pin", "rectangle"] {
        assert!(shape_types.contains(kind), "missing shape {kind}");
    }
    assert_internal_refs_resolve("capture", &capture);
    assert_required_arrays_sorted(&capture, "");
}

#[test]
fn openapi_document_is_complete_and_self_consistent() {
    let openapi = parse(&export_openapi());
    assert_eq!(openapi["openapi"], "3.1.0");
    assert_eq!(openapi["info"]["title"], "Atrium API");
    assert_eq!(openapi["info"]["version"], "1.0.0");
    assert_eq!(
        openapi["jsonSchemaDialect"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    let paths = openapi["paths"].as_object().unwrap();
    for expected_path in [
        "/api/v1/auth/login",
        "/api/v1/auth/logout",
        "/api/v1/auth/session",
        "/api/v1/auth/me",
        "/api/v1/auth/change-password",
        "/api/v1/auth/invite/accept",
        "/api/v1/auth/password/forgot",
        "/api/v1/auth/password/reset",
        "/api/v1/accounts",
        "/api/v1/accounts/{account_id}",
        "/api/v1/invites",
        "/api/v1/projects",
        "/api/v1/projects/{project_id}",
        "/api/v1/projects/{project_id}/archive",
        "/api/v1/projects/{project_id}/memberships",
        "/api/v1/projects/{project_id}/memberships/{account_id}",
        "/api/v1/projects/{project_id}/roles",
        "/api/v1/projects/{project_id}/agents",
        "/api/v1/tokens",
        "/api/v1/tokens/{token_id}/rotate",
        "/api/v1/agent-tokens",
        "/api/v1/agent-tokens/{token_id}",
        "/api/v1/audit-events",
        "/api/v1/projects/{project_id}/audit-reports",
        "/api/v1/tasks/{task_id}/audit-reports",
        "/api/v1/runs/{run_id}/audit-reports",
        "/api/v1/audit-reports/{report_id}",
        "/api/v1/audit-reports/{report_id}/remediation-tasks",
        "/api/v1/audit-reports/{report_id}/findings/{finding_key}/dismiss",
        "/api/v1/audit-reports/{report_id}/findings/{finding_key}/restore",
        "/api/v1/projects/{project_id}/tasks",
        "/api/v1/tasks/{task_id}",
        "/api/v1/tasks/{task_id}/queue",
        "/api/v1/tasks/{task_id}/cancel",
        "/api/v1/tasks/{task_id}/runs",
        "/api/v1/runs/{run_id}",
        "/api/v1/runs/{run_id}/events",
        "/api/v1/runs/{run_id}/review",
        "/api/v1/runs/{run_id}/artifacts",
        "/api/v1/artifacts/{artifact_id}",
        "/api/v1/projects/{project_id}/loop",
        "/api/v1/projects/{project_id}/loop/pause",
        "/api/v1/projects/{project_id}/loop/resume",
        "/api/v1/projects/{project_id}/loop/start",
        "/api/v1/projects/{project_id}/loop/drain",
        "/api/v1/projects/{project_id}/loop/stop",
        "/api/v1/events",
        "/health/live",
        "/health/ready",
        "/api/v1/worker/register",
        "/api/v1/worker/heartbeat",
        "/api/v1/worker/claim",
        "/api/v1/worker/commands/claim",
        "/api/v1/worker/leases/{lease_id}/extend",
        "/api/v1/worker/leases/{lease_id}/heartbeat",
        "/api/v1/worker/commands/{command_id}/events",
        "/api/v1/worker/commands/{command_id}/result",
        "/api/v1/workers",
    ] {
        assert!(
            paths.contains_key(expected_path),
            "missing path {expected_path}"
        );
    }

    let mut operation_ids = BTreeSet::new();
    for (path, item) in paths {
        for method in ["get", "post", "patch", "put", "delete"] {
            if let Some(operation) = item.get(method) {
                let id = operation["operationId"].as_str().unwrap();
                assert!(
                    operation_ids.insert(id.to_owned()),
                    "duplicate operationId {id}"
                );
                assert!(
                    operation["responses"].get("default").is_some(),
                    "{method} {path} lacks default error response"
                );
                assert!(operation.get("tags").is_some());
            }
        }
    }

    let components = &openapi["components"];
    for scheme in ["sessionCookie", "bearerPat", "bearerAgentToken"] {
        assert!(components["securitySchemes"].get(scheme).is_some());
    }
    let schemas = components["schemas"].as_object().unwrap();
    for expected in [
        "ApiErrorEnvelope",
        "LoginRequest",
        "AuthSessionView",
        "AccountView",
        "CreateProjectRequest",
        "ProjectView",
        "CreateTaskRequest",
        "TaskView",
        "RunView",
        "ReviewSubmitRequest",
        "ArtifactView",
        "ProjectLoopView",
        "AuditEventView",
        "AuditReportView",
        "AuditFindingView",
        "DismissFindingRequest",
        "RestoreFindingRequest",
        "RegisterRequest",
        "CommandEnvelope",
        "CommandResultRequest",
        "WorkerView",
        "HealthLiveResponse",
        "HealthReadyResponse",
    ] {
        assert!(
            schemas.contains_key(expected),
            "missing OpenAPI schema {expected}"
        );
    }
    assert_eq!(
        components["responses"]["ApiError"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/ApiErrorEnvelope"
    );
    let schemas_sorted: Vec<&String> = schemas.keys().collect();
    let mut sorted = schemas_sorted.clone();
    sorted.sort_unstable();
    assert_eq!(schemas_sorted, sorted);
    assert_internal_refs_resolve("openapi", &openapi);
    assert_required_arrays_sorted(&openapi, "");
}

#[test]
fn exported_artifacts_have_no_host_paths_or_fixture_secrets() {
    for (name, content) in export_all() {
        for forbidden in [
            "D:\\dev",
            "D:/dev",
            "C:\\Users",
            "C:/Users",
            "atr_pat_TEST",
            "atr_agt_TEST",
            "TEST_lease_token_fixture",
        ] {
            assert!(
                !content.contains(forbidden),
                "{name} must not contain host path or fixture secret {forbidden}"
            );
        }
        assert!(!content.contains("\\r\\n"), "{name} must not contain CRLF");
    }
}
