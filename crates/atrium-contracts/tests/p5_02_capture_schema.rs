//! P5-02 capture and round contracts used by desktop and MV3.
use atrium_contracts::export_openapi;
use serde_json::{Value, json};

const CAPTURES: &str = "/api/v1/projects/{project_id}/captures";
const INIT: &str = "/api/v1/projects/{project_id}/captures/uploads";
const ATTACH: &str = "/api/v1/captures/{capture_id}/attach";
const ROUNDS: &str = "/api/v1/tasks/{task_id}/rounds";

fn response(op: &Value) -> &Value {
    &op["responses"]["200"]["content"]["application/json"]["schema"]
}

fn reference(name: &str) -> Value {
    json!({"$ref":format!("#/components/schemas/{name}")})
}

#[test]
fn capture_pages_preserve_existing_client_model_names() {
    let doc: Value = serde_json::from_str(&export_openapi()).unwrap();
    let schemas = &doc["components"]["schemas"];
    for (page, item) in [
        ("CursorPage", "AccountView"),
        ("CursorPage13", "TaskView"),
        ("CursorPage23", "DesignGenerationJobView"),
    ] {
        assert_eq!(
            schemas[page]["properties"]["items"]["items"],
            reference(item),
            "{page}"
        );
    }
}

#[test]
fn capture_and_round_routes_expose_the_handler_dtos_and_filters() {
    let doc: Value = serde_json::from_str(&export_openapi()).unwrap();
    let paths = &doc["paths"];
    for (path, method, dto, scope) in [
        (CAPTURES, "post", "CaptureUploadResponse", "capture:write"),
        (INIT, "post", "UploadInitResponse", "capture:write"),
        (
            "/api/v1/captures/{capture_id}",
            "get",
            "CaptureView",
            "task:read",
        ),
        (
            "/api/v1/captures/{capture_id}/derivations",
            "get",
            "DerivationSummaryView",
            "capture:read",
        ),
        (ATTACH, "post", "RoundView", "task:write"),
        ("/api/v1/rounds/{round_id}", "get", "RoundView", "run:read"),
    ] {
        let op = &paths[path][method];
        assert_eq!(response(op), &reference(dto), "{method} {path}");
        assert!(op["description"].as_str().unwrap().contains(scope));
        assert_eq!(
            op["security"],
            json!([{"sessionCookie":[]},{"bearerPat":[]}])
        );
        assert_eq!(op["parameters"][0]["schema"]["format"], "uuid");
    }
    for (path, dto, names) in [
        (
            CAPTURES,
            "CaptureView",
            "limit cursor task_id run_id round_id kind source created_after created_before",
        ),
        (ROUNDS, "RoundView", "limit cursor kind"),
    ] {
        let op = &paths[path]["get"];
        let page = doc
            .pointer(
                response(op)["$ref"]
                    .as_str()
                    .unwrap()
                    .trim_start_matches('#'),
            )
            .unwrap();
        assert_eq!(page["properties"]["items"]["items"], reference(dto));
        let query: Vec<_> = op["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["in"] == "query")
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(query, names.split_whitespace().collect::<Vec<_>>());
    }
}

#[test]
fn uploads_and_links_distinguish_multipart_json_and_replay() {
    let doc: Value = serde_json::from_str(&export_openapi()).unwrap();
    let paths = &doc["paths"];
    for (path, dto) in [
        (INIT, "UploadInitRequest"),
        (ATTACH, "AttachCaptureRequest"),
        (ROUNDS, "CreateRoundRequest"),
    ] {
        assert_eq!(
            paths[path]["post"]["requestBody"]["content"]["application/json"]["schema"],
            reference(dto)
        );
    }
    assert_eq!(
        response(&paths[ROUNDS]["post"])["oneOf"],
        json!([reference("RoundView"), reference("CaptureUploadResponse")])
    );
    for path in [CAPTURES, ROUNDS, ATTACH] {
        let op = &paths[path]["post"];
        assert_eq!(
            op["responses"]["200"]["headers"]["X-Atrium-Idempotent-Replay"]["schema"]["const"],
            true
        );
        let key = op["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "Idempotency-Key")
            .unwrap();
        assert_eq!(key["schema"]["maxLength"], 200);
        assert_eq!(key["required"], false);
    }
    for path in [CAPTURES, ROUNDS] {
        let content = &paths[path]["post"]["requestBody"]["content"];
        assert_eq!(content.get("application/json").is_some(), path == ROUNDS);
        let form = &content["multipart/form-data"];
        assert_eq!(form["schema"]["additionalProperties"], false);
        let rule = &form["schema"]["allOf"][0];
        assert_eq!(
            rule["if"]["properties"]["metadata"]["properties"]["kind"]["const"],
            "trace"
        );
        assert_eq!(rule["then"]["required"], json!(["trace"]));
        assert_eq!(rule["else"]["required"], json!(["media"]));
        assert_eq!(form["schema"]["required"], json!(["metadata"]));
        let parts = &form["schema"]["properties"];
        assert_eq!(parts["metadata"], reference("CaptureUploadMetadata"));
        assert_eq!(parts["media"]["format"], "binary");
        assert_eq!(parts["trace"], reference("TraceDocument"));
        for part in ["metadata", "trace"] {
            assert_eq!(form["encoding"][part]["contentType"], "application/json");
        }
    }
    let times = &doc["components"]["schemas"]["DerivedArtifactView"]["properties"]["timestamps_ms"];
    let description = times["description"].as_str().unwrap();
    for phrase in ["strictly increasing", "duration_ms", "inclusive"] {
        assert!(description.contains(phrase));
    }
    assert_eq!(times["minItems"], 4);
    assert_eq!(times["maxItems"], 4);
}
