//! Public Studio and authenticated preview routes. The signed live-preview proxy
//! URL is opaque to clients and is supplied by the session response.

use super::{OpenApiDoc, build_operation, pagination_params, revisioned};
use crate::common::{HEADER_IDEMPOTENCY_KEY, HEADER_IDEMPOTENT_REPLAY};
use crate::design::{
    CreateDesignCommentRequest, CreateDesignDecisionRequest, CreateDesignHandoffRequest,
    CreateDesignHandoffResponse, CreateDesignStudyRequest, DesignCommentPage, DesignCommentView,
    DesignDecisionPage, DesignDecisionResponse, DesignGenerationJobPage, DesignGenerationJobView,
    DesignGenerationResponse, DesignJobActionRequest, DesignRenderJobPage, DesignRenderJobView,
    DesignRoundPage, DesignStudioActivityView, DesignStudyDetailView, DesignStudyPage,
    DesignStudyStatus, DesignVariantPage, RequestDesignGenerationRequest,
    RequestDesignRenderRequest, RequestDesignRenderResponse, UpdateDesignBriefRequest,
    VariantDecisionRequest,
};
use crate::design_brief_link::{
    CreateBriefDesignStudyRequest, CreateBriefDesignStudyResponse, DesignStudyBriefLinkView,
};
use crate::preview::{
    LivePreviewStatusView, PreviewArtifactState, PreviewDescriptor, PreviewRebuildRequest,
    PreviewRebuildResponse, PreviewRecoveryReport, StartLivePreviewRequest,
};
use serde_json::{Value, json};

const STUDIES: &str = "/api/v1/projects/{project_id}/design/studies";
const STUDY: &str = "/api/v1/projects/{project_id}/design/studies/{study_id}";
const TAG: &str = "design";

fn replayable(operation: &mut Value) {
    revisioned(operation);
    idempotency_headers(operation);
}

fn idempotency_headers(operation: &mut Value) {
    if let Some(params) = operation["parameters"].as_array_mut() {
        params.push(json!({
            "in": "header", "name": HEADER_IDEMPOTENCY_KEY, "required": false,
            "schema": {"type": "string", "minLength": 1, "maxLength": 300}
        }));
    }
    operation["responses"]["200"]["headers"][HEADER_IDEMPOTENT_REPLAY] = json!({
        "description": "Present on an idempotent replay.",
        "schema": {"type": "boolean", "const": true}
    });
}

pub(super) fn paths(doc: &mut OpenApiDoc) {
    let mut filters = pagination_params();
    filters.push((
        "q",
        json!({"type":"string","maxLength":200,"description":"Case-insensitive title search."}),
    ));
    filters.push(("status", doc.schemas.reference::<DesignStudyStatus>()));
    doc.add_get::<DesignStudyPage>(
        STUDIES,
        "design_studies_list",
        TAG,
        "List studies by title and status",
        &filters,
    );
    doc.add_post::<CreateDesignStudyRequest, DesignStudyDetailView>(
        STUDIES,
        "design_studies_create",
        TAG,
        "Create a study and queue its first generation for human review",
        "200",
    );
    idempotency_headers(&mut doc.paths[STUDIES]["post"]);
    doc.add_get::<DesignStudyDetailView>(
        STUDY,
        "design_studies_get",
        TAG,
        "Read a study and its current generation state",
        &[],
    );
    doc.add_patch::<UpdateDesignBriefRequest, DesignStudyDetailView>(
        STUDY,
        "design_brief_update",
        TAG,
        "Update the study brief",
    );
    revisioned(&mut doc.paths[STUDY]["patch"]);
    let from_brief = "/api/v1/projects/{project_id}/briefs/{brief_id}/design-studies";
    doc.add_post::<CreateBriefDesignStudyRequest, CreateBriefDesignStudyResponse>(
        from_brief,
        "design_from_brief",
        TAG,
        "Create a study linked to a specific Brief revision",
        "200",
    );
    idempotency_headers(&mut doc.paths[from_brief]["post"]);
    doc.add_get::<DesignStudyBriefLinkView>(
        &format!("{STUDY}/brief-link"),
        "design_brief_link",
        TAG,
        "Resolve the source document and screen in Brief",
        &[],
    );
    doc.add_get::<DesignStudioActivityView>(
        "/api/v1/projects/{project_id}/design/activity",
        "design_activity_get",
        TAG,
        "Get Design Studio activity rail projection (per-study status and variant counts)",
        &[],
    );
    doc.add_get::<DesignRoundPage>(
        &format!("{STUDY}/rounds"),
        "design_rounds_list",
        TAG,
        "Read all study rounds",
        &[],
    );
    doc.add_get::<DesignVariantPage>(
        &format!("{STUDY}/variants"),
        "design_variants_list",
        TAG,
        "List study variants",
        &pagination_params(),
    );
    let live = format!("{STUDY}/live-preview");
    doc.add_get::<LivePreviewStatusView>(
        &live,
        "design_live_status",
        TAG,
        "Read live preview availability and sessions",
        &[],
    );
    doc.add_post::<StartLivePreviewRequest, LivePreviewStatusView>(
        &live,
        "design_live_start",
        TAG,
        "Start a live preview for a variant",
        "200",
    );
    doc.add_delete::<LivePreviewStatusView>(
        &live,
        "design_live_stop",
        TAG,
        "Stop live previews for the study",
    );
    decisions(doc);
    jobs(doc);
    previews(doc);
}

fn decisions(doc: &mut OpenApiDoc) {
    let comments = format!("{STUDY}/comments");
    doc.add_get::<DesignCommentPage>(
        &comments,
        "design_comments_list",
        TAG,
        "List study comments",
        &pagination_params(),
    );
    doc.add_post::<CreateDesignCommentRequest, DesignCommentView>(
        &comments,
        "design_comment_create",
        TAG,
        "Comment on the study",
        "200",
    );
    let decisions = format!("{STUDY}/decisions");
    doc.add_get::<DesignDecisionPage>(
        &decisions,
        "design_decisions_list",
        TAG,
        "List human decisions",
        &pagination_params(),
    );
    doc.add_post::<CreateDesignDecisionRequest, DesignDecisionResponse>(
        &decisions,
        "design_decision_create",
        TAG,
        "Record a human decision on the study",
        "200",
    );
    revisioned(&mut doc.paths[&decisions]["post"]);
    let variant = format!("{STUDY}/variants/{{variant_id}}/decisions");
    doc.add_post::<VariantDecisionRequest, DesignDecisionResponse>(
        &variant,
        "design_variant_decision",
        TAG,
        "Record a human decision on one variant",
        "200",
    );
    revisioned(&mut doc.paths[&variant]["post"]);
    let handoff = format!("{STUDY}/decision-handoff");
    doc.add_get::<CreateDesignHandoffResponse>(
        &handoff,
        "design_handoff_get",
        TAG,
        "Read the implementation handoff",
        &[],
    );
    doc.add_post::<CreateDesignHandoffRequest, CreateDesignHandoffResponse>(
        &handoff,
        "design_handoff_create",
        TAG,
        "Hand an approved design to a separate implementation task",
        "200",
    );
    replayable(&mut doc.paths[&handoff]["post"]);
}

fn jobs(doc: &mut OpenApiDoc) {
    let renders = format!("{STUDY}/renders");
    doc.add_get::<DesignRenderJobPage>(
        &renders,
        "design_renders_list",
        TAG,
        "List render jobs",
        &pagination_params(),
    );
    doc.add_post::<RequestDesignRenderRequest, RequestDesignRenderResponse>(
        &renders,
        "design_render_request",
        TAG,
        "Queue a render",
        "200",
    );
    replayable(&mut doc.paths[&renders]["post"]);
    let render = format!("{renders}/{{job_id}}");
    doc.add_get::<DesignRenderJobView>(&render, "design_render_get", TAG, "Read a render job", &[]);
    let retry = format!("{render}/retry");
    doc.add_post::<DesignJobActionRequest, RequestDesignRenderResponse>(
        &retry,
        "design_render_retry",
        TAG,
        "Retry a failed render",
        "200",
    );
    revisioned(&mut doc.paths[&retry]["post"]);
    doc.paths[&retry]["post"]["requestBody"]["required"] = json!(false);

    let generations = format!("{STUDY}/generations");
    doc.add_get::<DesignGenerationJobPage>(
        &generations,
        "design_generations_list",
        TAG,
        "List generation jobs",
        &pagination_params(),
    );
    doc.add_post::<RequestDesignGenerationRequest, DesignGenerationResponse>(
        &generations,
        "design_generation_request",
        TAG,
        "Generate two or three variants",
        "200",
    );
    replayable(&mut doc.paths[&generations]["post"]);
    doc.paths[&generations]["post"]["requestBody"]["required"] = json!(false);
    let generation = format!("{generations}/{{job_id}}");
    doc.add_get::<DesignGenerationJobView>(
        &generation,
        "design_generation_get",
        TAG,
        "Read a generation job",
        &[],
    );
    for (action, summary) in [
        ("retry", "Retry a failed generation"),
        ("cancel", "Cancel a generation"),
    ] {
        let path = format!("{generation}/{action}");
        doc.add_post::<DesignJobActionRequest, DesignGenerationResponse>(
            &path,
            &format!("design_generation_{action}"),
            TAG,
            summary,
            "200",
        );
        revisioned(&mut doc.paths[&path]["post"]);
        doc.paths[&path]["post"]["requestBody"]["required"] = json!(false);
    }
}

fn previews(doc: &mut OpenApiDoc) {
    for (kind, path) in [
        ("variant", "/api/v1/design/variants/{variant_id}/preview"),
        ("artifact", "/api/v1/artifacts/{artifact_id}/preview"),
    ] {
        let mut operation = build_operation(
            path,
            &format!("design_{kind}_preview"),
            TAG,
            "Serve a sanitized preview or an HTML placeholder. Check X-Atrium-Preview-State even on HTTP 200.",
            None,
            None,
            "200",
            None,
            &[],
        );
        let success = &mut operation["responses"]["200"];
        success["headers"] = json!({
            "X-Atrium-Preview-State": {"required":true,"schema":doc.schemas.reference::<PreviewArtifactState>()},
            "Cache-Control": {"schema":{"type":"string","const":"no-store"}},
            "Content-Security-Policy": {"schema":{"type":"string"}}
        });
        for mime in ["text/html", "text/css", "image/svg+xml"] {
            success["content"][mime] = json!({"schema":{"type":"string"}});
        }
        for mime in ["image/png", "image/jpeg", "image/webp"] {
            success["content"][mime] = json!({"schema":{"type":"string","format":"binary"}});
        }
        doc.insert("get", path, operation);
        doc.add_get::<PreviewDescriptor>(
            &format!("{path}/descriptor"),
            &format!("design_{kind}_preview_descriptor"),
            TAG,
            "Read preview availability, delivery mode and asset metadata",
            &[],
        );
    }
    let rebuild = "/api/v1/projects/{project_id}/design/variants/{variant_id}/rebuild";
    doc.add_post::<PreviewRebuildRequest, PreviewRebuildResponse>(
        rebuild,
        "design_preview_rebuild",
        TAG,
        "Request a preview rebuild as a project manager",
        "200",
    );
    replayable(&mut doc.paths[rebuild]["post"]);
    doc.paths[rebuild]["post"]["requestBody"]["required"] = json!(false);
    let scan = "/api/v1/projects/{project_id}/design/previews/recovery-scan";
    let report = doc.schemas.reference::<PreviewRecoveryReport>();
    doc.insert(
        "post",
        scan,
        build_operation(
            scan,
            "design_preview_recovery",
            TAG,
            "Scan project previews for recovery as a project manager",
            None,
            None,
            "200",
            Some(("application/json", report)),
            &[],
        ),
    );
}
