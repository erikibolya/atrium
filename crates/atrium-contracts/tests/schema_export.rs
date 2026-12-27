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
fn environment_observation_documents_the_read_only_path_and_event() {
    let api = parse(&export_openapi());
    let schemas = &api["components"]["schemas"];
    for (model, property) in [
        ("EnvironmentView", "push_observation"),
        ("TaskDeploymentSummaryView", "push_observations"),
        ("PushObserverConfig", "observe_push"),
        ("PushEvidenceSource", "publish_job"),
        ("PushEvidenceSource", "secret_ref"),
    ] {
        assert!(
            schemas[model]["properties"][property].is_object(),
            "{model}.{property}"
        );
    }
    let paths = &api["paths"];
    assert!(paths["/api/v1/tasks/{task_id}/deployments"]["get"].is_object());
    assert!(paths["/api/v1/projects/{project_id}/environment-secret-bindings"]["post"].is_object());
    let catalog = parse(&export_events_schema());
    assert!(
        catalog["x-atrium-event-catalog"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["type"] == "environment.push_observed"
                && entry["payload_schema"] == "PushObservationEventPayload")
    );
}

#[test]
fn signed_worker_update_documents_claim_attempt_and_state_receipts() {
    let api = parse(&export_openapi());
    let worker = parse(&export_worker_schema());
    for schemas in [&api["components"]["schemas"], &worker["$defs"]] {
        let report = &schemas["WorkerUpdateStateReport"];
        assert_eq!(report["properties"]["attempt"]["minimum"], 1);
        assert_eq!(report["properties"]["attempt"]["default"], 1);
        for field in [
            "installed_version",
            "restart_scheduled",
            "drained",
            "error_code",
            "error_message",
        ] {
            assert!(report["properties"][field].is_object());
        }
        assert!(schemas["WorkerUpdateJobDispatch"]["properties"]["signed_manifest"].is_object());
        assert!(schemas["UpdateJobView"]["properties"]["attempt"].is_object());
        let count = atrium_contracts::updates::FIRST_PARTY_RENDERERS.len();
        for kind in ["WorkerCapabilities", "UpdateManifest"] {
            let adapters = &schemas[kind]["properties"]["renderers"];
            assert_eq!(adapters["maxItems"], count, "{kind}");
            assert_eq!(adapters["uniqueItems"], true, "{kind}");
            if kind == "UpdateManifest" {
                assert_eq!(adapters["minItems"], count);
            }
        }
        for kind in ["RendererRegistration", "UpdateRendererArtifact"] {
            let protocols = &schemas[kind]["properties"]["protocol_versions"];
            assert_eq!(protocols["items"]["minimum"], 1, "{kind}");
            assert_eq!(protocols["minItems"], 1, "{kind}");
            assert_eq!(
                protocols["maxItems"],
                atrium_contracts::renderer::MAX_RENDERER_PROTOCOLS,
                "{kind}"
            );
            assert_eq!(protocols["uniqueItems"], true, "{kind}");
        }
    }
    let claim = &api["paths"]["/api/v1/worker/update-jobs/claim"]["post"];
    let state = &api["paths"]["/api/v1/worker/update-jobs/{job_id}/state"]["post"];
    assert!(claim["responses"]["204"].is_object());
    for op in [claim, state] {
        assert_eq!(op["security"], serde_json::json!([{"bearerAgentToken":[]}]));
    }
    let updates = &api["paths"]["/api/v1/ops/updates"];
    assert!(
        updates["post"]["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|header| header["name"] == "Idempotency-Key")
    );
    for op in [
        &updates["get"],
        &updates["post"],
        &api["paths"]["/api/v1/ops/updates/{job_id}"]["get"],
    ] {
        assert_eq!(
            op["security"],
            serde_json::json!([{"sessionCookie":[]},{"bearerPat":[]}])
        );
    }
}

#[test]
fn protected_checkout_documents_claim_capability_evidence_and_scoped_operations() {
    let api = parse(&export_openapi());
    let worker = parse(&export_worker_schema());
    for schemas in [&api["components"]["schemas"], &worker["$defs"]] {
        assert_eq!(
            schemas["WorkerCheckoutSyncClaimRequest"]["properties"]["protected_integration_v1"]["default"],
            false
        );
        assert!(
            schemas["WorkerCheckoutSyncResultRequest"]["properties"]["ancestry_verified"]
                .is_object()
        );
        assert!(
            schemas["WorkerCheckoutSyncJobDispatch"]["properties"]["reviewed_head_commit"]
                .is_object()
        );
    }
    let claim = &api["paths"]["/api/v1/worker/checkout-sync/claim"]["post"];
    assert!(claim["responses"]["204"].is_object());
    assert!(claim["security"][0]["bearerAgentToken"].is_array());
    let result = &api["paths"]["/api/v1/worker/checkout-sync/{job_id}/result"]["post"];
    assert!(result["security"][0]["bearerAgentToken"].is_array());
    let poll = &api["paths"]["/api/v1/ops/updates/checkout-sync/reconcile"]["post"];
    assert_eq!(poll["security"], serde_json::json!([{"sessionCookie":[]}]));
    assert!(api["components"]["schemas"]["ProjectCheckoutSyncConfig"].is_object());
    assert!(api["paths"]["/api/v1/ops/updates/checkout-sync"]["get"].is_object());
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
            "design.generate",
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
        "DesignGenerateCommandPayload",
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
fn prepared_commit_requires_task_revision_evidence_and_an_exact_worker_head() {
    let api = parse(&export_openapi());
    let post = &api["paths"]["/api/v1/tasks/{task_id}/verify-existing"]["post"];
    assert_eq!(
        post["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/VerifyExistingRequest"
    );
    assert_eq!(
        post["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/VerifyExistingResponse"
    );
    let schemas = &api["components"]["schemas"];
    let input = &schemas["VerifyExistingRequest"];
    assert_eq!(input["additionalProperties"], false);
    for field in ["expected_revision", "commit_sha", "evidence_ref"] {
        assert!(
            input["required"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry == field)
        );
    }
    assert!(schemas["LoopActionRequest"]["properties"]["verify_existing"].is_object());
    let worker = parse(&export_worker_schema());
    assert!(worker["$defs"]["RunTaskPayload"]["properties"]["verify_existing_sha"].is_object());
}

#[test]
fn private_capture_routes_include_lease_and_reviewed_draft_contracts() {
    let api = parse(&export_openapi());
    let paths = &api["paths"];
    let conversation = "/api/v1/projects/{project_id}/captures/{capture_id}/conversation";
    let content = |method: &str| {
        paths[conversation][method]["responses"]["200"]["content"]["application/json"]["schema"]["$ref"]
            .as_str()
            .unwrap()
    };
    assert_eq!(content("get"), "#/components/schemas/CaptureConversation");
    assert_eq!(content("post"), content("get"));
    let cancel = &paths[format!("{conversation}/{{turn_id}}/cancel")]["post"];
    assert!(cancel["operationId"].is_string());
    assert!(cancel.get("requestBody").is_none());
    assert!(paths["/api/v1/captures/{capture_id}/task"]["post"].is_object());
    let schemas = &api["components"]["schemas"];
    assert!(schemas["CreateTaskFromCaptureRequest"]["properties"]["approved_draft"].is_object());
    assert!(
        schemas["CaptureTurn"]["properties"]
            .get("knowledge")
            .is_none()
    );
    let worker = parse(&export_worker_schema());
    for (path, name) in [
        ("claim", "CaptureChatClaim"),
        ("result", "CaptureChatCompletion"),
    ] {
        let post = &paths[format!("/api/v1/worker/capture-chat/{path}")]["post"];
        assert_eq!(
            post["requestBody"]["content"]["application/json"]["schema"]["$ref"],
            format!("#/components/schemas/{name}")
        );
        assert!(worker["$defs"][name].is_object());
    }
    let job = &worker["$defs"]["CaptureChatJob"];
    for field in [
        "image",
        "context",
        "lease_ttl_ms",
        "lease_id",
        "lease_token",
    ] {
        assert!(
            job["required"]
                .as_array()
                .unwrap()
                .iter()
                .any(|key| key == field)
        );
    }
}

#[test]
fn run_mutations_document_the_revision_check_and_optional_stop_reason() {
    let api = parse(&export_openapi());
    for action in ["cancel", "review"] {
        let operation = &api["paths"][format!("/api/v1/runs/{{run_id}}/{action}")]["post"];
        assert!(
            operation["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["in"] == "header"
                    && entry["name"] == "If-Match"
                    && entry["required"] == false)
        );
        assert_eq!(operation["requestBody"]["required"], action == "review");
    }
}

#[test]
fn design_studio_openapi_covers_real_studies_jobs_and_human_decisions() {
    let api = parse(&export_openapi());
    let paths = &api["paths"];
    let project = "/api/v1/projects/{project_id}";
    let studies = format!("{project}/design/studies");
    let study = format!("{studies}/{{study_id}}");
    assert!(
        paths.get(format!("{project}/design-studies")).is_none(),
        "unregistered legacy route"
    );
    let response = |path: &str, method: &str| {
        paths[path][method]["responses"]["200"]["content"]["application/json"]["schema"]["$ref"]
            .as_str()
            .unwrap_or_else(|| panic!("missing {method} {path}"))
    };
    let check = |path: &str, method: &str, request: &str, reply: &str| {
        assert_eq!(
            response(path, method),
            format!("#/components/schemas/{reply}"),
            "{method} {path}"
        );
        let body = &paths[path][method]["requestBody"];
        if request.is_empty() {
            assert!(body.is_null(), "{method} {path}");
        } else {
            assert_eq!(
                body["content"]["application/json"]["schema"]["$ref"],
                format!("#/components/schemas/{request}"),
                "{method} {path}"
            );
        }
    };
    check(
        &studies,
        "post",
        "CreateDesignStudyRequest",
        "DesignStudyDetailView",
    );
    check(&study, "get", "", "DesignStudyDetailView");
    check(
        &study,
        "patch",
        "UpdateDesignBriefRequest",
        "DesignStudyDetailView",
    );
    check(
        &format!("{project}/briefs/{{brief_id}}/design-studies"),
        "post",
        "CreateBriefDesignStudyRequest",
        "CreateBriefDesignStudyResponse",
    );
    for path in [
        &studies,
        &format!("{project}/briefs/{{brief_id}}/design-studies"),
    ] {
        let op = &paths[path]["post"];
        let headers: Vec<_> = op["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|param| param["in"] == "header")
            .collect();
        assert_eq!(headers.len(), 1, "{path}");
        assert_eq!(headers[0]["name"], "Idempotency-Key");
        assert_eq!(headers[0]["required"], false);
        assert_eq!(headers[0]["schema"]["maxLength"], 300);
        assert_eq!(
            op["responses"]["200"]["headers"]["X-Atrium-Idempotent-Replay"]["schema"]["const"],
            true
        );
    }
    check(
        &format!("{project}/design/activity"),
        "get",
        "",
        "DesignStudioActivityView",
    );
    for (suffix, method, request, reply) in [
        ("brief-link", "get", "", "DesignStudyBriefLinkView"),
        ("live-preview", "get", "", "LivePreviewStatusView"),
        (
            "live-preview",
            "post",
            "StartLivePreviewRequest",
            "LivePreviewStatusView",
        ),
        ("live-preview", "delete", "", "LivePreviewStatusView"),
        (
            "decisions",
            "post",
            "CreateDesignDecisionRequest",
            "DesignDecisionResponse",
        ),
        (
            "variants/{variant_id}/decisions",
            "post",
            "VariantDecisionRequest",
            "DesignDecisionResponse",
        ),
        (
            "comments",
            "post",
            "CreateDesignCommentRequest",
            "DesignCommentView",
        ),
        ("decision-handoff", "get", "", "CreateDesignHandoffResponse"),
        (
            "decision-handoff",
            "post",
            "CreateDesignHandoffRequest",
            "CreateDesignHandoffResponse",
        ),
        (
            "renders",
            "post",
            "RequestDesignRenderRequest",
            "RequestDesignRenderResponse",
        ),
        ("renders/{job_id}", "get", "", "DesignRenderJobView"),
        (
            "renders/{job_id}/retry",
            "post",
            "DesignJobActionRequest",
            "RequestDesignRenderResponse",
        ),
        (
            "generations",
            "post",
            "RequestDesignGenerationRequest",
            "DesignGenerationResponse",
        ),
        ("generations/{job_id}", "get", "", "DesignGenerationJobView"),
        (
            "generations/{job_id}/retry",
            "post",
            "DesignJobActionRequest",
            "DesignGenerationResponse",
        ),
        (
            "generations/{job_id}/cancel",
            "post",
            "DesignJobActionRequest",
            "DesignGenerationResponse",
        ),
    ] {
        let path = format!("{study}/{suffix}");
        check(&path, method, request, reply);
        if method == "post" {
            let operation = &paths[&path][method];
            assert_eq!(
                operation["requestBody"]["required"],
                !matches!(
                    suffix,
                    "generations"
                        | "renders/{job_id}/retry"
                        | "generations/{job_id}/retry"
                        | "generations/{job_id}/cancel"
                )
            );
            let header = |name: &str| {
                operation["parameters"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|v| v["name"] == name && v["in"] == "header" && v["required"] == false)
            };
            assert_eq!(
                header("If-Match"),
                !matches!(suffix, "comments" | "live-preview")
            );
            assert_eq!(
                header("Idempotency-Key"),
                matches!(suffix, "generations" | "renders" | "decision-handoff")
            );
        }
    }
    for (path, item) in [
        (studies.clone(), "DesignStudyDetailView"),
        (format!("{study}/rounds"), "DesignRoundView"),
        (format!("{study}/variants"), "DesignVariantDetailView"),
        (format!("{study}/decisions"), "DesignDecisionDetailView"),
        (format!("{study}/renders"), "DesignRenderJobView"),
        (format!("{study}/generations"), "DesignGenerationJobView"),
        (format!("{study}/comments"), "DesignCommentView"),
    ] {
        let page = resolve_ref(&api, response(&path, "get")).unwrap();
        assert_eq!(
            page["properties"]["items"]["items"]["$ref"],
            format!("#/components/schemas/{item}")
        );
        let query: BTreeSet<_> = paths[&path]["get"]["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["in"] == "query")
            .map(|v| v["name"].as_str().unwrap())
            .collect();
        let expected = if path == studies {
            vec!["cursor", "limit", "q", "status"]
        } else if path.ends_with("/rounds") {
            vec![]
        } else {
            vec!["cursor", "limit"]
        };
        assert_eq!(query, expected.into_iter().collect(), "{path}");
    }
    let params = paths[&studies]["get"]["parameters"].as_array().unwrap();
    let status = &params.iter().find(|p| p["name"] == "status").unwrap()["schema"];
    assert_eq!(status["$ref"], "#/components/schemas/DesignStudyStatus");
    assert_eq!(
        api["components"]["schemas"]["DesignJobActionRequest"]["additionalProperties"],
        false
    );
    let schema = &api["components"]["schemas"]["DesignStudyDetailView"]["properties"];
    for field in [
        "state",
        "generation_job_id",
        "generation_state",
        "generation_failure_message",
        "generation_retryable",
    ] {
        assert!(schema[field].is_object(), "{field}");
    }
}

#[test]
fn design_preview_documents_bytes_descriptors_and_rebuilds() {
    let api = parse(&export_openapi());
    let paths = &api["paths"];
    for path in [
        "/api/v1/design/variants/{variant_id}/preview",
        "/api/v1/artifacts/{artifact_id}/preview",
    ] {
        let response = &paths[path]["get"]["responses"]["200"];
        for mime in [
            "text/html",
            "text/css",
            "image/svg+xml",
            "image/png",
            "image/jpeg",
            "image/webp",
        ] {
            assert!(response["content"][mime].is_object(), "{path}: {mime}");
        }
        assert!(response["headers"]["X-Atrium-Preview-State"].is_object());
        assert_eq!(
            paths[format!("{path}/descriptor")]["get"]["responses"]["200"]["content"]["application/json"]
                ["schema"]["$ref"],
            "#/components/schemas/PreviewDescriptor"
        );
    }
    let base = "/api/v1/projects/{project_id}/design";
    let rebuild = &paths[format!("{base}/variants/{{variant_id}}/rebuild")]["post"];
    assert_eq!(
        rebuild["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/PreviewRebuildRequest"
    );
    assert_eq!(rebuild["requestBody"]["required"], false);
    let scan = &paths[format!("{base}/previews/recovery-scan")]["post"];
    assert!(scan.get("requestBody").is_none());
    for (op, reply) in [
        (rebuild, "PreviewRebuildResponse"),
        (scan, "PreviewRecoveryReport"),
    ] {
        assert_eq!(
            op["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
            format!("#/components/schemas/{reply}")
        );
    }
}

#[test]
fn hub_write_preconditions_and_wait_reasons_are_discoverable() {
    let api = parse(&export_openapi());
    let project = "/api/v1/projects/{project_id}";
    let task = "/api/v1/tasks/{task_id}";
    for (base, method, suffix) in [
        (project, "patch", ""),
        (project, "delete", ""),
        (project, "post", "/archive"),
        (project, "post", "/restore"),
        (project, "post", "/permanent-delete"),
        (task, "patch", ""),
        (task, "delete", ""),
        (task, "post", "/permanent-delete"),
    ] {
        let op = &api["paths"][format!("{base}{suffix}")][method];
        assert!(
            op["parameters"].as_array().is_some_and(|p| p
                .iter()
                .any(|e| e["in"] == "header" && e["name"] == "If-Match" && e["required"] == false)),
            "missing If-Match: {method} {base}{suffix}"
        );
        assert!(
            op["responses"]["200"]["content"]["application/json"]["schema"]["$ref"].is_string()
        );
    }
    let schemas = &api["components"]["schemas"];
    for field in ["design_waiting_count", "capture_waiting_count"] {
        assert!(
            schemas["ReadyWaitView"]["properties"][field].is_object(),
            "{field}"
        );
    }
    assert!(
        schemas["PermanentDeleteProjectRequest"]["properties"]["expected_replacement_revision"]
            .is_object()
    );
    for suffix in ["archive", "restore"] {
        let op = &api["paths"][format!("{project}/{suffix}")]["post"];
        assert_eq!(op["requestBody"]["required"], false);
        assert_eq!(
            op["responses"]["200"]["headers"]["ETag"]["schema"]["type"],
            "string"
        );
    }
}

#[test]
fn environment_changes_document_the_displayed_revision_and_deletion_receipt() {
    let api = parse(&export_openapi());
    let delivery = &api["components"]["schemas"]["EnvironmentView"]["properties"];
    for field in ["pending_alpha", "unresolved_dispatch"] {
        assert_eq!(delivery[field]["type"], "boolean", "missing {field}");
        assert_eq!(delivery[field]["default"], false);
    }
    let path = &api["paths"]["/api/v1/projects/{project_id}/environments/{environment_id}"];
    for method in ["patch", "delete"] {
        assert!(
            path[method]["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["in"] == "header" && p["name"] == "If-Match" && p["required"] == false),
            "{method}: missing If-Match"
        );
    }
    let delete = &path["delete"];
    let revision = delete["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["in"] == "query" && p["name"] == "expected_revision")
        .unwrap();
    assert_eq!(revision["schema"]["minimum"], 1);
    assert_eq!(revision["schema"]["maximum"], i64::MAX);
    assert!(delete["responses"]["204"].is_object());
    assert!(delete["responses"]["204"].get("content").is_none());
}

#[test]
fn environment_actions_document_candidate_revisions_and_human_approval() {
    let api = parse(&export_openapi());
    let paths = &api["paths"];
    let project = "/api/v1/projects/{project_id}";
    let target = format!("{project}/environments/{{environment_id}}");
    let candidates = format!("{project}/environment-candidates");
    let promote = format!("{target}/candidates/{{candidate_id}}/promote");
    let deployments = format!("{target}/deployments");
    let cancel = format!("{deployments}/{{deployment_id}}/cancel");
    let refresh = format!("{deployments}/{{deployment_id}}/refresh");
    let rollback = format!("{target}/rollback");
    let production = format!("{target}/production-deployments");
    let schemas = &api["components"]["schemas"];
    let fields = &schemas["CreateCandidateRequest"]["properties"];
    for field in [
        "task_ids",
        "expected_task_revisions",
        "environment_id",
        "expected_revision",
    ] {
        assert!(fields[field].is_object(), "missing {field}");
    }
    for (route, request, optional, replay) in [
        (&candidates, "CreateCandidateRequest", false, true),
        (&promote, "PromoteCandidateRequest", true, true),
        (&deployments, "TriggerDeploymentRequest", false, true),
        (&cancel, "CancelDeploymentRequest", true, false),
        (&rollback, "RollbackDeploymentRequest", false, true),
        (&production, "ProductionDeployRequest", false, true),
    ] {
        let op = &paths[route]["post"];
        assert_eq!(op["requestBody"]["required"], !optional, "{route}");
        assert_eq!(
            op["requestBody"]["content"]["application/json"]["schema"]["$ref"],
            format!("#/components/schemas/{request}")
        );
        assert_eq!(
            op["responses"]["200"]["headers"]["X-Atrium-Idempotent-Replay"].is_object(),
            replay
        );
        assert_eq!(
            op["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["name"] == "Idempotency-Key"),
            replay && route != &candidates
        );
        let kind = if route == &candidates {
            "EnvironmentCandidateView"
        } else {
            "EnvironmentDeploymentView"
        };
        assert_eq!(
            op["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
            format!("#/components/schemas/{kind}")
        );
    }
    for (route, kind) in [
        (candidates, "EnvironmentCandidateListResponse"),
        (
            format!("{target}/production-target"),
            "ProductionTargetView",
        ),
    ] {
        assert_eq!(
            paths[route]["get"]["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
            format!("#/components/schemas/{kind}")
        );
    }
    assert!(paths[&refresh]["post"].is_object());
    assert!(paths[&refresh]["post"].get("requestBody").is_none());
    assert_eq!(
        paths[&production]["post"]["security"],
        serde_json::json!([{"sessionCookie":[]}])
    );
    assert_eq!(
        paths[&promote]["post"]["security"],
        serde_json::json!([{"sessionCookie":[]},{"bearerPat":[]}])
    );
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
        "/api/v1/projects/{project_id}/board",
        "/api/v1/tasks/{task_id}/children",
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
    let recovery = &schemas["FailureSummaryView"]["properties"]["merge_reconciliation_required"];
    assert_eq!(recovery["type"], "boolean");
    assert_eq!(recovery["default"], false);
    let run = &schemas["RunView"]["properties"];
    assert!(run["merge_evidence_held_at"].is_object());
    assert!(run["agent_released_at"].is_object());
    for private in ["capture_review_sha256", "design_review_sha256"] {
        assert!(run.get(private).is_none());
    }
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
