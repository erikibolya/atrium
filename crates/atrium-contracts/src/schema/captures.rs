//! Human capture uploads, links and immutable task rounds (P5-02).

use super::{OpenApiDoc, build_operation, json_body_limit, pagination_params};
use crate::capture::{CaptureKind, CaptureSource, RoundKind, TraceDocument};
use crate::common::{HEADER_IDEMPOTENCY_KEY, HEADER_IDEMPOTENT_REPLAY};
use crate::visual::{
    AttachCaptureRequest, CapturePage, CaptureUploadMetadata, CaptureUploadResponse, CaptureView,
    CreateRoundRequest, DerivationSummaryView, RoundPage, RoundView, UploadInitRequest,
    UploadInitResponse,
};
use serde_json::{Value, json};

const CAPTURES: &str = "/api/v1/projects/{project_id}/captures";
const INIT: &str = "/api/v1/projects/{project_id}/captures/uploads";
const CAPTURE: &str = "/api/v1/captures/{capture_id}";
const DERIVATIONS: &str = "/api/v1/captures/{capture_id}/derivations";
const ATTACH: &str = "/api/v1/captures/{capture_id}/attach";
const ROUNDS: &str = "/api/v1/tasks/{task_id}/rounds";
const ROUND: &str = "/api/v1/rounds/{round_id}";
const TAG: &str = "capture";
const JSON_LIMIT: usize = 64 * 1024;

fn access(op: &mut Value, description: &str) {
    op["security"] = json!([{"sessionCookie":[]},{"bearerPat":[]}]);
    op["parameters"][0]["schema"]["format"] = json!("uuid");
    op["description"] = json!(description);
}

fn replayable(op: &mut Value) {
    if let Some(params) = op["parameters"].as_array_mut() {
        params.push(json!({
            "in":"header","name":HEADER_IDEMPOTENCY_KEY,"required":false,
            "schema":{"type":"string","minLength":1,"maxLength":200},
            "description":"Printable key, trimmed. Scoped to account and route for 24 hours. Reusing the key with a different payload returns 409."
        }));
    }
    op["responses"]["200"]["headers"][HEADER_IDEMPOTENT_REPLAY] = json!({
        "description":"Present on successful replay after access and evidence checks. No new round is created.",
        "schema":{"type":"boolean","const":true}
    });
    op["responses"]["409"] = json!({"$ref":"#/components/responses/ApiError"});
}

fn reads(doc: &mut OpenApiDoc) {
    let mut filters = pagination_params();
    for id in ["task_id", "run_id", "round_id"] {
        filters.push((id, json!({"type":"string","format":"uuid"})));
    }
    filters.push(("kind", doc.schemas.reference::<CaptureKind>()));
    filters.push(("source", doc.schemas.reference::<CaptureSource>()));
    for time in ["created_after", "created_before"] {
        filters.push((time, json!({"type":"string","format":"date-time"})));
    }
    doc.add_get::<CapturePage>(
        CAPTURES,
        "list_captures",
        TAG,
        "List project captures",
        &filters,
    );
    access(
        &mut doc.paths[CAPTURES]["get"],
        concat!(
            "Requires CaptureRead. PATs need capture:read. Use the same filters with the opaque ",
            "cursor (at most 2048 bytes). created_after is inclusive; created_before is exclusive ",
            "and must be later than created_after at millisecond precision."
        ),
    );
    doc.add_get::<CaptureView>(
        CAPTURE,
        "get_capture",
        TAG,
        "Read a capture and its verified derivations",
        &[],
    );
    doc.add_get::<DerivationSummaryView>(
        DERIVATIONS,
        "get_capture_derivations",
        TAG,
        "Read verified capture derivations",
        &[],
    );
    for path in [CAPTURE, DERIVATIONS] {
        access(
            &mut doc.paths[path]["get"],
            concat!(
                "Requires CaptureRead. PATs need capture:read or task:read. When present, a 2×2 video ",
                "contact sheet's timestamps_ms contains exactly four strictly increasing frame times ",
                "in row-major order, from 0 through duration_ms inclusive (at most 10,000 ms)."
            ),
        );
    }
    let mut filters = pagination_params();
    filters.push(("kind", doc.schemas.reference::<RoundKind>()));
    doc.add_get::<RoundPage>(ROUNDS, "list_rounds", TAG, "List task rounds", &filters);
    access(
        &mut doc.paths[ROUNDS]["get"],
        "Requires TaskRead. PATs need capture:read, task:read or run:read. Reuse the cursor with the same task and kind filter.",
    );
    doc.add_get::<RoundView>(
        ROUND,
        "get_round",
        TAG,
        "Read a round and its verified derivations",
        &[],
    );
    access(
        &mut doc.paths[ROUND]["get"],
        "Requires CaptureRead. PATs need capture:read, task:read or run:read.",
    );
}

fn multipart(doc: &mut OpenApiDoc) -> Value {
    let metadata = doc.schemas.reference::<CaptureUploadMetadata>();
    let trace = doc.schemas.reference::<TraceDocument>();
    json!({
        "schema":{
            "type":"object","additionalProperties":false,"required":["metadata"],
            "description":concat!(
                "Prefer sending JSON metadata first, with source extension or desktop and round_kind intake ",
                "(default) or revision. Send each part at most once. Screenshots require image media; ",
                "videos require video media. Trace captures require trace JSON and may include image ",
                "media. Other kinds may include trace JSON. A run_id requires a task. ",
                "Check POST /api/v1/projects/{project_id}/captures/uploads for configured limits. ",
                "Default part limits: metadata 2 MiB, image 25 MiB, video 500 MiB, trace 5 MiB. ",
                "Multipart requests are rate limited per account (default 120 per hour)."
            ),
            "properties":{"metadata":metadata,"media":{"type":"string","format":"binary"},"trace":trace},
            "allOf":[
                {"if":{"properties":{"metadata":{"properties":{"kind":{"const":"trace"}}}}},
                 "then":{"required":["trace"]},"else":{"required":["media"]}}
            ]
        },
        "encoding":{
            "metadata":{"contentType":"application/json"},
            "media":{"contentType":"image/png, image/jpeg, image/webp, video/mp4, video/webm"},
            "trace":{"contentType":"application/json"}
        }
    })
}

pub(super) fn paths(doc: &mut OpenApiDoc) {
    reads(doc);
    doc.add_post::<UploadInitRequest, UploadInitResponse>(
        INIT,
        "init_capture_upload",
        TAG,
        "Read current upload limits, part names and MIME types",
        "200",
    );
    let init = &mut doc.paths[INIT]["post"];
    access(
        init,
        "Requires CaptureWrite. Sessions require X-CSRF-Token; writable PATs need capture:write. Use extension or desktop. If supplied, declared_size_bytes must be positive.",
    );
    json_body_limit(init, JSON_LIMIT);

    doc.add_post::<AttachCaptureRequest, RoundView>(
        ATTACH,
        "attach_capture",
        TAG,
        "Attach a capture to a task in the same project",
        "200",
    );
    let attach = &mut doc.paths[ATTACH]["post"];
    access(
        attach,
        "Requires TaskWrite and CaptureWrite. Sessions require X-CSRF-Token; writable PATs need both task:write and capture:write. Use intake (default) or revision.",
    );
    json_body_limit(attach, JSON_LIMIT);
    replayable(attach);

    let upload = doc.schemas.reference::<CaptureUploadResponse>();
    let round = doc.schemas.reference::<RoundView>();
    let form = multipart(doc);
    let mut project = build_operation(
        CAPTURES,
        "upload_capture",
        TAG,
        "Upload a capture and create its round",
        None,
        None,
        "200",
        Some(("application/json", upload.clone())),
        &[],
    );
    access(
        &mut project,
        concat!(
            "Requires CaptureWrite. Sessions require X-CSRF-Token; writable PATs need capture:write. ",
            "Supplying metadata.task_id also requires TaskWrite and PAT scope task:write."
        ),
    );
    doc.insert("post", CAPTURES, project);
    doc.add_post::<CreateRoundRequest, RoundView>(
        ROUNDS,
        "create_round_for_task",
        TAG,
        "Link an existing capture or upload a new capture for a task",
        "200",
    );
    let task = &mut doc.paths[ROUNDS]["post"];
    access(
        task,
        concat!(
            "Requires TaskWrite and CaptureWrite. Sessions require X-CSRF-Token; writable PATs need ",
            "both task:write and capture:write. JSON (64 KiB maximum) links a same-project capture ",
            "as intake (default) or revision and returns RoundView. Multipart returns CaptureUploadResponse; ",
            "metadata.task_id, if supplied, must match the route task."
        ),
    );
    task["responses"]["200"]["content"]["application/json"]["schema"] =
        json!({"oneOf":[round,upload]});
    task["requestBody"]["content"]["application/json"]["x-atrium-max-bytes"] = json!(JSON_LIMIT);
    for path in [CAPTURES, ROUNDS] {
        let op = &mut doc.paths[path]["post"];
        op["requestBody"]["required"] = json!(true);
        op["requestBody"]["content"]["multipart/form-data"] = form.clone();
        replayable(op);
        for status in ["413", "415", "422", "429"] {
            op["responses"][status] = json!({"$ref":"#/components/responses/ApiError"});
        }
    }
}
