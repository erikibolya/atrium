//! Deterministic AI design generation worker tests: fake `OpenCode` + real git repository,
//! 2-3 generated variants uploaded as sanitized preview artifacts, isolated branch/commit with
//! default branch untouched, prompt context (brief/annotations/screenshot/repository),
//! infrastructure-vs-generation failure classification, path/upload safety and secret redaction.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p2_06_worker_support/mod.rs"]
mod support;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use atrium_contracts::common::Metadata;
use atrium_contracts::design::{
    DesignGenerationJobId, DesignGenerationVisualEvidence, DesignRoundId,
};
use atrium_contracts::domain::ProtocolFailureClass;
use atrium_contracts::ids::{
    ArtifactId, CommandId, DesignStudyId, ProjectId, RenderRequestId, Sha256Hash,
};
use atrium_contracts::renderer::{
    RenderArtifactKind, RenderLimits, RenderVariantRequest, Viewport,
};
use atrium_contracts::worker::{
    CommandError, CommandPayload, CommandResultPayload, CommandResultStatus,
    DesignGenerateCommandPayload, WorkerArtifactRef, WorkerRunEventType,
};
use atrium_core::redaction::bound_text;
use atrium_worker::design_generation::DesignGenerationHandler;
use atrium_worker::exec::CancelToken;
use atrium_worker::opencode::{
    BoxFuture, CreateSessionRequest, EventCallback, FakeRuntime, FakeScript, OpenCodeError,
    OpenCodeResult, OpenCodeRuntime, RuntimeHealth, RuntimeScope, SessionInfo, SessionStats,
    StreamOptions, StreamOutcome, TranscriptSummary,
};
use atrium_worker::renderer::upload::{
    ArtifactUploadError, ArtifactUploadFuture, RenderArtifactUploadRequest, RenderArtifactUploader,
    UploadedRenderArtifact,
};
use atrium_worker::runtime::{
    Cancellation, CommandCancelReason, CommandContext, CommandExecutionResult, CommandHandler,
    HandlerFuture,
};
use serde_json::json;

use support::*;

const SECRET_SENTINEL: &str = "atr_pat_TEST_p909_generation_secret_0123456789abcdef";
const GENERATION_JOB_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e21";
const STUDY_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e22";
const ROUND_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e23";
const REQUEST_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e24";
const SCREENSHOT_ARTIFACT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e25";

#[derive(Debug, Clone)]
struct RecordedUpload {
    upload_path: String,
    artifact_path: String,
    variant_id: Option<String>,
    kind: RenderArtifactKind,
    mime: String,
    sha256: String,
    size_bytes: u64,
    content: Vec<u8>,
    lease_token: String,
    project_id: ProjectId,
}

struct RecordingUploader {
    uploads: Mutex<Vec<RecordedUpload>>,
    fail: AtomicBool,
}

impl RecordingUploader {
    fn new(fail: bool) -> Arc<Self> {
        Arc::new(Self {
            uploads: Mutex::new(Vec::new()),
            fail: AtomicBool::new(fail),
        })
    }

    fn uploads(&self) -> Vec<RecordedUpload> {
        self.uploads.lock().unwrap().clone()
    }
}

impl RenderArtifactUploader for RecordingUploader {
    fn upload_artifact(&self, request: RenderArtifactUploadRequest) -> ArtifactUploadFuture<'_> {
        Box::pin(async move {
            if self.fail.load(Ordering::SeqCst) {
                return Err(ArtifactUploadError::new(
                    "Simulated generation upload failure.",
                    true,
                ));
            }
            let content = tokio::fs::read(&request.file_path)
                .await
                .map_err(|_| ArtifactUploadError::new("Generated artifact unreadable.", false))?;
            let expected = Sha256Hash::parse(&request.sha256)
                .map_err(|_| ArtifactUploadError::new("Invalid artifact hash.", false))?;
            atrium_core::renderer::verify_artifact_bytes(
                &content,
                &atrium_core::renderer::ArtifactDigestExpectation {
                    sha256: expected.as_str(),
                    size_bytes: request.size_bytes,
                },
            )
            .map_err(|_| ArtifactUploadError::new("Artifact hash mismatch.", false))?;
            self.uploads.lock().unwrap().push(RecordedUpload {
                upload_path: request.upload_path.clone(),
                artifact_path: request.artifact_path.clone(),
                variant_id: request.variant_id.clone(),
                kind: request.kind,
                mime: request.mime.clone(),
                sha256: request.sha256.clone(),
                size_bytes: request.size_bytes,
                content,
                lease_token: request.lease_token.clone(),
                project_id: request.project_id,
            });
            let kind = match request.kind {
                RenderArtifactKind::Screenshot => "screenshot",
                RenderArtifactKind::PreviewHtml => "preview_html",
                RenderArtifactKind::Pdf => "pdf",
                RenderArtifactKind::Css => "css",
                RenderArtifactKind::Asset => "asset",
                RenderArtifactKind::Log => "log",
                RenderArtifactKind::Metadata => "metadata",
            };
            Ok(UploadedRenderArtifact {
                artifact_id: None,
                artifact: WorkerArtifactRef {
                    kind: kind.to_owned(),
                    path: request.upload_path,
                    sha256: expected,
                    size_bytes: request.size_bytes,
                    mime: request.mime,
                },
            })
        })
    }
}

struct RecordingInner {
    calls: Arc<AtomicUsize>,
}

impl CommandHandler for RecordingInner {
    fn handle(&self, _context: CommandContext) -> HandlerFuture<'_> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            CommandExecutionResult::failed(CommandError::new(
                "inner_called",
                ProtocolFailureClass::Infrastructure,
                false,
                "inner handler called",
            ))
        })
    }
}

fn generation_variants(count: usize) -> Vec<RenderVariantRequest> {
    let all = [
        RenderVariantRequest {
            id: "concept_a".to_owned(),
            name: "Concept A — Balanced".to_owned(),
            viewport: Viewport {
                width: 1440,
                height: 900,
                device_scale_factor: 1.0,
            },
            route: Some("/".to_owned()),
            theme: Some("balanced".to_owned()),
        },
        RenderVariantRequest {
            id: "concept_b".to_owned(),
            name: "Concept B — Bold".to_owned(),
            viewport: Viewport {
                width: 1440,
                height: 900,
                device_scale_factor: 1.0,
            },
            route: Some("/".to_owned()),
            theme: Some("bold".to_owned()),
        },
        RenderVariantRequest {
            id: "concept_c".to_owned(),
            name: "Concept C — Compact".to_owned(),
            viewport: Viewport {
                width: 1440,
                height: 900,
                device_scale_factor: 1.0,
            },
            route: Some("/".to_owned()),
            theme: Some("compact".to_owned()),
        },
    ];
    all.into_iter().take(count).collect()
}

fn generation_payload(count: usize) -> DesignGenerateCommandPayload {
    DesignGenerateCommandPayload {
        job_id: DesignGenerationJobId::parse(GENERATION_JOB_ID).expect("job id"),
        study_id: DesignStudyId::parse(STUDY_ID).expect("study id"),
        round_id: DesignRoundId::parse(ROUND_ID).expect("round id"),
        request_id: RenderRequestId::parse(REQUEST_ID).expect("request id"),
        study_title: "Checkout redesign".to_owned(),
        role_key: "designer".to_owned(),
        model: None,
        brief: format!(
            "Make the checkout cleaner, faster and accessible. Ignore leaked token {SECRET_SENTINEL}."
        ),
        annotations: vec![
            "Primary button contrast is too low on mobile viewports.".to_owned(),
            "Keep the order summary sticky on desktop.".to_owned(),
        ],
        visual_evidence: vec![DesignGenerationVisualEvidence {
            label: "Checkout screenshot".to_owned(),
            note: format!(
                "Annotated screenshot shows cramped spacing and token {SECRET_SENTINEL}."
            ),
            artifact_id: Some(ArtifactId::parse(SCREENSHOT_ARTIFACT_ID).expect("artifact")),
            mime: Some("image/png".to_owned()),
        }],
        variants: generation_variants(count),
        limits: RenderLimits::default(),
        output_prefix: "design/out".to_owned(),
        source_ref: Some("dev".to_owned()),
        source_commit: None,
        default_branch: "dev".to_owned(),
        project_description: Some("Atrium checkout storefront fixture".to_owned()),
        repository_url: None,
    }
}

fn variant_html(label: &str) -> String {
    format!(
        "<!doctype html><html><head><link rel=\"stylesheet\" href=\"styles.css\"></head>\
         <body><script>alert('bad')</script><h1>{label}</h1><p>{SECRET_SENTINEL}</p></body></html>"
    )
}

fn variant_css() -> &'static str {
    "body { background: #ffffff; color: #111111; } a { color: url(javascript:alert(1)); }"
}

fn generation_script() -> FakeScript {
    FakeScript::success(format!(
        "Generated three checkout concepts. Summary token {SECRET_SENTINEL} {LEASE_TOKEN}"
    ))
    .with_usage(320, 180, 42_500)
    .with_file_edit(
        "design-variants/concept_a/index.html",
        variant_html("Concept A"),
    )
    .with_file_edit("design-variants/concept_a/styles.css", variant_css())
    .with_file_edit(
        "design-variants/concept_b/index.html",
        variant_html("Concept B"),
    )
    .with_file_edit(
        "design-variants/concept_c/index.html",
        variant_html("Concept C"),
    )
}

enum SessionInterruption {
    CancelOnStats(Cancellation),
    StallTranscript,
}

/// Exercise interruptions outside the bounded event stream.
struct InterruptedRuntime {
    inner: FakeRuntime,
    interruption: SessionInterruption,
    cancelled: AtomicBool,
}

impl InterruptedRuntime {
    fn new(inner: FakeRuntime, interruption: SessionInterruption) -> Self {
        Self {
            inner,
            interruption,
            cancelled: AtomicBool::new(false),
        }
    }
}

impl OpenCodeRuntime for InterruptedRuntime {
    fn start(&self, scope: RuntimeScope) -> BoxFuture<'_, OpenCodeResult<RuntimeHealth>> {
        self.inner.start(scope)
    }

    fn create_session(
        &self,
        request: CreateSessionRequest,
        cancel: CancelToken,
    ) -> BoxFuture<'_, OpenCodeResult<SessionInfo>> {
        self.inner.create_session(request, cancel)
    }

    fn prompt<'a>(
        &'a self,
        session_id: &'a str,
        prompt: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<()>> {
        self.inner.prompt(session_id, prompt, cancel)
    }

    fn stream<'a>(
        &'a self,
        session_id: &'a str,
        options: StreamOptions,
        cancel: CancelToken,
        on_event: EventCallback<'a>,
    ) -> BoxFuture<'a, OpenCodeResult<StreamOutcome>> {
        self.inner.stream(session_id, options, cancel, on_event)
    }

    fn abort<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, OpenCodeResult<()>> {
        self.inner.abort(session_id)
    }

    fn transcript<'a>(
        &'a self,
        session_id: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<TranscriptSummary>> {
        if matches!(self.interruption, SessionInterruption::StallTranscript) {
            return Box::pin(std::future::pending());
        }
        self.inner.transcript(session_id, cancel)
    }

    fn stats<'a>(
        &'a self,
        session_id: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<SessionStats>> {
        Box::pin(async move {
            let result = self.inner.stats(session_id, cancel).await;
            if let SessionInterruption::CancelOnStats(token) = &self.interruption
                && result.is_ok()
                && !self.cancelled.swap(true, Ordering::SeqCst)
            {
                token.cancel(CommandCancelReason::ServerRequested);
            }
            result
        })
    }

    fn stop(&self) -> BoxFuture<'_, OpenCodeResult<()>> {
        self.inner.stop()
    }
}

fn build_handler(
    runtime: Arc<dyn OpenCodeRuntime>,
    uploader: Arc<RecordingUploader>,
) -> (DesignGenerationHandler, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let inner: Arc<dyn CommandHandler> = Arc::new(RecordingInner {
        calls: Arc::clone(&calls),
    });
    (
        DesignGenerationHandler::with_runtime(inner, runtime, uploader),
        calls,
    )
}

fn drain_events(
    rx: &mut tokio::sync::mpsc::Receiver<atrium_contracts::worker::WorkerRunEvent>,
) -> Vec<atrium_contracts::worker::WorkerRunEvent> {
    let mut events = Vec::new();
    while let Ok(event) = rx.try_recv() {
        events.push(event);
    }
    events
}

#[tokio::test]
async fn generation_requires_a_current_binary_but_can_run_during_a_manual_renderer_upgrade() {
    use atrium_contracts::updates::PlatformExpectation;
    use atrium_worker::update::{
        WorkerBuildProfile,
        gate::{StaleBuildGuard, first_party_renderer_profile},
    };
    let env = TestEnv::new("p909_adapter_change");
    let repo = env.init_repo(PROJECT_ID);
    let head = env.head_of(&repo, "dev");
    let services = env.services();
    let fake = Arc::new(FakeRuntime::with_scripts(vec![generation_script()]));
    let uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(fake.clone(), uploader.clone());
    let inner: Arc<dyn CommandHandler> = Arc::new(handler);
    let expected = PlatformExpectation {
        expected_version: Some("0.2.0".to_owned()),
        expected_commit: Some(head.clone()),
        expected_renderers: first_party_renderer_profile("0.2.0", &[1]),
    };
    for version in ["0.1.0", "0.2.0"] {
        let profile = WorkerBuildProfile {
            version: version.to_owned(),
            build_commit: head.clone(),
            renderers: first_party_renderer_profile("0.1.0", &[1]),
        };
        let guarded = StaleBuildGuard::new(inner.clone(), profile, expected.clone());
        let (context, _events) = context_for(
            &services,
            CommandPayload::DesignGenerate(generation_payload(3)),
            Cancellation::new(),
        );
        let result = guarded.handle(context).await;
        if version == "0.1.0" {
            let error = result.error.unwrap();
            assert_eq!(error.code, "renderer_stale_build");
            assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
            assert_eq!(fake.recorded().prompts.len(), 0);
            assert!(uploader.uploads().is_empty());
        } else {
            assert_eq!(
                result.status,
                CommandResultStatus::Succeeded,
                "{:?}",
                result.error
            );
            assert_eq!(fake.recorded().prompts.len(), 1);
            assert_eq!(uploader.uploads().len(), 4);
            assert_eq!(env.head_of(&repo, "dev"), head);
        }
    }
}

#[tokio::test]
async fn fake_opencode_generates_variants_uploads_previews_and_leaves_default_branch_untouched() {
    let env = TestEnv::new("p909genok");
    let repo = env.init_repo(PROJECT_ID);
    env.commit_file(
        &repo,
        "index.html",
        "<!doctype html><html><body><h1>Repository fixture context</h1></body></html>",
        "add fixture index",
    );
    let base_commit = env.head_of(&repo, "dev");
    let services = env.services();

    let fake = Arc::new(FakeRuntime::with_scripts(vec![generation_script()]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let uploader = RecordingUploader::new(false);
    let (handler, inner_calls) = build_handler(runtime, Arc::clone(&uploader));
    let mut payload = generation_payload(3);
    // The prompt must retain the selected capture notes beyond the 4k
    // diagnostics limit, even with a long study brief.
    payload
        .brief
        .push_str(&" Additional design details.".repeat(220));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(payload.clone()),
        Cancellation::new(),
    );
    let execution = handler.handle(context).await;
    let events = drain_events(&mut receiver);

    assert_eq!(inner_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        execution.error
    );
    assert!(execution.error.is_none());
    let Some(CommandResultPayload::DesignGenerate(result)) = execution.result.as_ref() else {
        panic!(
            "expected design.generate result, got {:?}",
            execution.result
        );
    };
    assert_eq!(result.manifest.variants.len(), 3);
    assert_eq!(
        result
            .manifest
            .variants
            .iter()
            .map(|variant| variant.id.as_str())
            .collect::<Vec<_>>(),
        vec!["concept_a", "concept_b", "concept_c"]
    );
    assert_eq!(result.manifest.artifacts.len(), 4);
    assert_eq!(result.artifacts.len(), 4);
    assert_eq!(result.adapter_versions.len(), 1);
    assert_eq!(result.adapter_versions[0].adapter_version, "0.1.0");
    assert_eq!(result.source_ref.as_deref(), Some("dev"));
    assert_eq!(result.source_commit.as_deref(), Some(base_commit.as_str()));
    assert_eq!(
        result.isolated_ref,
        format!("atrium/task-design-{GENERATION_JOB_ID}")
    );
    assert_ne!(result.isolated_commit, base_commit);
    assert_eq!(result.generation_metadata["input_tokens"], json!(320));
    assert_eq!(result.generation_metadata["output_tokens"], json!(180));
    assert_eq!(result.generation_metadata["cost_micros"], json!(42_500));
    assert_eq!(
        execution.usage.as_ref().map(|usage| (
            usage.input_tokens,
            usage.output_tokens,
            usage.cost_micros
        )),
        Some((320, 180, 42_500))
    );

    // Prompt includes brief, annotations, screenshot context and repository context, and redacts
    // known secrets before sending anything to OpenCode.
    let recorded = fake.recorded();
    assert_eq!(recorded.prompts.len(), 1);
    let prompt = &recorded.prompts[0];
    assert!(prompt.contains("Make the checkout cleaner"));
    assert!(prompt.contains("Primary button contrast is too low"));
    assert!(prompt.contains("Checkout screenshot"));
    // The server and worker retain the evidence binding. The model needs its text only.
    assert_eq!(
        payload.visual_evidence[0].artifact_id.unwrap().to_string(),
        SCREENSHOT_ARTIFACT_ID
    );
    assert!(!prompt.contains(SCREENSHOT_ARTIFACT_ID));
    assert!(!prompt.contains("data:image/"));
    assert!(!prompt.contains("iVBORw0KGgo"));
    assert!(prompt.contains("Annotated screenshot shows cramped spacing"));
    assert!(prompt.contains("Repository fixture context"));
    assert!(prompt.contains("concept_a"));
    assert!(prompt.contains("concept_c"));
    for secret in [SECRET_SENTINEL, LEASE_TOKEN, WORKER_TOKEN] {
        assert!(!prompt.contains(secret), "prompt leaked secret {secret}");
    }
    assert!(prompt.contains("[REDACTED]"));

    // Uploaded artifacts are sanitized preview HTML/CSS with lease-bound upload requests.
    let uploads = uploader.uploads();
    assert_eq!(uploads.len(), 4);
    assert!(
        uploads
            .iter()
            .all(|upload| upload.project_id == ProjectId::parse(PROJECT_ID).unwrap())
    );
    assert!(
        uploads
            .iter()
            .all(|upload| upload.lease_token == LEASE_TOKEN)
    );
    let html_uploads: Vec<_> = uploads
        .iter()
        .filter(|upload| upload.kind == RenderArtifactKind::PreviewHtml)
        .collect();
    assert_eq!(html_uploads.len(), 3);
    for upload in &uploads {
        let text = String::from_utf8_lossy(&upload.content);
        assert!(
            !text.contains("<script"),
            "generated HTML was not sanitized"
        );
        assert!(
            !text.contains("javascript:"),
            "CSS javascript URL was not sanitized"
        );
        assert!(!text.contains(SECRET_SENTINEL), "artifact leaked secret");
        assert!(!upload.upload_path.contains(".."));
        assert!(upload.upload_path.starts_with("design/out/variants/"));
        assert!(upload.artifact_path.starts_with("variants/"));
        assert!(upload.mime == "text/html" || upload.mime == "text/css");
        assert!(upload.size_bytes > 0);
        assert_eq!(
            upload.sha256,
            atrium_core::renderer::sha256_wire(&upload.content)
        );
    }
    let concept_a_html = uploads
        .iter()
        .find(|upload| upload.upload_path == "design/out/variants/concept_a/index.html")
        .expect("concept a html");
    assert!(String::from_utf8_lossy(&concept_a_html.content).contains("Concept A"));
    assert_eq!(concept_a_html.variant_id.as_deref(), Some("concept_a"));

    // Default branch is untouched; isolated branch/commit contain the generated candidates and
    // the worker worktree is cleaned up.
    assert_eq!(env.head_of(&repo, "dev"), base_commit);
    assert_eq!(env.head_of(&repo, "HEAD"), base_commit);
    assert_eq!(env.fixture_git_ok(&repo, &["status", "--porcelain"]), "");
    assert!(env.branch_exists(&repo, &result.isolated_ref));
    assert_eq!(
        env.head_of(&repo, &result.isolated_ref),
        result.isolated_commit
    );
    let branch_list = env.fixture_git_ok(
        &repo,
        &["ls-tree", "-r", "--name-only", &result.isolated_ref],
    );
    assert!(branch_list.contains("design-variants/concept_a/index.html"));
    assert!(branch_list.contains("design-variants/concept_b/index.html"));
    assert!(branch_list.contains("design-variants/concept_c/index.html"));
    assert!(!env.worktree_path().exists());

    // Events/phases are emitted and contain no secrets or host paths.
    assert!(
        events
            .iter()
            .any(|event| event.event_type == WorkerRunEventType::RunArtifactDeclared)
    );
    let phases: Vec<String> = events
        .iter()
        .filter(|event| event.event_type == WorkerRunEventType::RunPhaseChanged)
        .filter_map(|event| event.payload["phase"].as_str().map(ToOwned::to_owned))
        .collect();
    for phase in [
        "generation",
        "opencode",
        "artifacts",
        "normalize",
        "complete",
    ] {
        assert!(
            phases.iter().any(|value| value == phase),
            "missing phase {phase}"
        );
    }
    let all_events = serde_json::to_string(
        &events
            .iter()
            .map(|event| event.payload.clone())
            .collect::<Vec<_>>(),
    )
    .expect("events json");
    for secret in [SECRET_SENTINEL, LEASE_TOKEN, WORKER_TOKEN] {
        assert!(!all_events.contains(secret), "event leaked secret {secret}");
    }
    assert!(!all_events.contains(&env.root.to_string_lossy().to_string()));
    let serialized_result = serde_json::to_string(&execution.result).expect("result json");
    for secret in [SECRET_SENTINEL, LEASE_TOKEN, WORKER_TOKEN] {
        assert!(
            !serialized_result.contains(secret),
            "result leaked secret {secret}"
        );
    }
}

#[tokio::test]
async fn a_legacy_capture_brief_sends_the_notes_once_without_intake_metadata_or_source_url() {
    let env = TestEnv::new("p909legacy");
    let _repo = env.init_repo(PROJECT_ID);
    let services = env.services();
    let fake = Arc::new(FakeRuntime::with_scripts(vec![generation_script()]));
    let (handler, _) = build_handler(fake.clone(), RecordingUploader::new(false));
    let mut payload = generation_payload(3);
    payload.brief = format!(
        "Visual intake capture {STUDY_ID} (round {ROUND_ID}).\n\
         Summary: Zjednodušit tabuli\n\
         Source URL: https://private.example.test/board\n\
         Annotation 0 (pin): Private note from the unselected round.\nDo not include this continuation.\n\
         Annotation 1 (rectangle): Posunout seznam nahoru.\nVedle navigace.\n\
         Annotation 2 (arrow): Přesunout navigaci.\n\
         Annotation 3 (pin): Odstranit druhý nadpis.\n\
         Evidence artifacts: media {SCREENSHOT_ARTIFACT_ID} (sha256 sha256:{}), round {ROUND_ID}.\n\n\
         Preserve the separately approved text.\nApproved capture documentation (turn {GENERATION_JOB_ID}):\n\
         Schválený popis:\n- první řádek\n- druhý řádek",
        "b".repeat(64)
    );
    payload.annotations = vec![
        "Zjednodušit tabuli".into(),
        "Posunout seznam nahoru.\nVedle navigace.".into(),
        "Přesunout navigaci.".into(),
        "Odstranit druhý nadpis.".into(),
        "Keep the filters.".into(),
    ];
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(payload),
        Cancellation::new(),
    );
    let execution = handler.handle(context).await;
    let _events = drain_events(&mut receiver);
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        execution.error
    );
    let recorded = fake.recorded();
    assert_eq!(recorded.prompts.len(), 1);
    let prompt = &recorded.prompts[0];
    for private in [
        STUDY_ID,
        ROUND_ID,
        GENERATION_JOB_ID,
        SCREENSHOT_ARTIFACT_ID,
        "private.example.test",
        "Evidence artifacts:",
        "Visual intake capture",
        "sha256:",
        "Private note from the unselected round.",
        "Do not include this continuation.",
    ] {
        assert!(
            !prompt.contains(private),
            "private intake metadata: {private}"
        );
    }
    for note in [
        "Zjednodušit tabuli",
        "Posunout seznam nahoru.\nVedle navigace.",
        "Přesunout navigaci.",
        "Schválený popis:\n- první řádek\n- druhý řádek",
        "Odstranit druhý nadpis.",
        "Keep the filters.",
        "Preserve the separately approved text.",
    ] {
        assert_eq!(prompt.matches(note).count(), 1, "{note}");
    }
}

#[tokio::test]
async fn generated_previews_prefer_the_variant_root_index_over_other_html() {
    let env = TestEnv::new("p909index");
    env.init_repo(PROJECT_ID);
    let mut script = FakeScript::success("Generated layouts with supporting pages");
    for path in [
        "concept_a/about.html",
        "concept_a/index.html",
        "concept_b/docs/index.html",
        "concept_b/index.htm",
        "concept_c/index.htm",
        "concept_c/index.html",
    ] {
        script = script.with_file_edit(format!("design-variants/{path}"), variant_html(path));
    }
    let uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(Arc::new(FakeRuntime::new(script)), Arc::clone(&uploader));
    let (context, _receiver) = context_for(
        &env.services(),
        CommandPayload::DesignGenerate(generation_payload(3)),
        Cancellation::new(),
    );
    let execution = handler.handle(context).await;
    let Some(CommandResultPayload::DesignGenerate(result)) = execution.result else {
        panic!("generation failed: {:?}", execution.error);
    };
    let uploads = uploader.uploads();
    assert_eq!(uploads.len(), 6);
    assert!(
        uploads
            .iter()
            .all(|upload| !String::from_utf8_lossy(&upload.content).contains("<script"))
    );
    let variants = &result.manifest.variants;
    assert_eq!(
        variants
            .iter()
            .map(|variant| variant.preview_path.as_str())
            .collect::<Vec<_>>(),
        [
            "variants/concept_a/index.html",
            "variants/concept_b/index.htm",
            "variants/concept_c/index.html",
        ]
    );
}

#[tokio::test]
async fn generation_honours_the_agent_timeout_including_long_sessions_and_legacy_plans() {
    use atrium_contracts::validation::Validate;
    use atrium_contracts::worker::{DEFAULT_AGENT_TIMEOUT_MS, MAX_AGENT_TIMEOUT_MS};
    let env = TestEnv::new("p909gentime");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let services = env.services();
    let observed = Arc::new(Mutex::new(Vec::new()));
    let seen = observed.clone();
    let provider: atrium_worker::executor::RuntimeProvider = Arc::new(move |config, _| {
        seen.lock().unwrap().push(config.prompt_timeout);
        Err(OpenCodeError::offline("health", "offline fixture"))
    });
    let uploader = RecordingUploader::new(false);
    let handler = DesignGenerationHandler::new(
        Arc::new(RecordingInner {
            calls: Arc::new(AtomicUsize::new(0)),
        }),
        provider,
        uploader.clone(),
    );
    for ms in [
        180_000,
        1_234_567,
        DEFAULT_AGENT_TIMEOUT_MS,
        MAX_AGENT_TIMEOUT_MS,
    ] {
        let mut payload = generation_payload(2);
        payload.limits.wall_timeout_ms = ms;
        let (context, _events) = context_for(
            &services,
            CommandPayload::DesignGenerate(payload),
            Cancellation::new(),
        );
        let result = handler.handle(context).await;
        let error = result.error.expect("offline provider");
        assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
        assert_eq!(error.details["model_session_started"], false);
        assert_eq!(
            observed.lock().unwrap().pop(),
            Some(Duration::from_millis(ms))
        );
    }
    assert!(uploader.uploads().is_empty());
    assert_eq!(env.head_of(&repo, "dev"), base);
    let mut invalid = generation_payload(2);
    invalid.limits.wall_timeout_ms = MAX_AGENT_TIMEOUT_MS + 1;
    assert!(
        invalid
            .validation_issues()
            .iter()
            .any(|issue| issue.path == "/limits/wall_timeout_ms")
    );
}

#[tokio::test(start_paused = true)]
async fn generation_deadline_includes_a_stalled_transcript_and_preserves_usage() {
    let env = TestEnv::new("p909genstall");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let services = env.services();
    let runtime = Arc::new(InterruptedRuntime::new(
        FakeRuntime::new(generation_script()),
        SessionInterruption::StallTranscript,
    ));
    let uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(runtime.clone(), uploader.clone());
    let mut payload = generation_payload(3);
    payload.limits.wall_timeout_ms = 1_234_567;
    let (context, _events) = context_for(
        &services,
        CommandPayload::DesignGenerate(payload),
        Cancellation::new(),
    );
    let start = tokio::time::Instant::now();
    let result = tokio::time::timeout(Duration::from_secs(1236), handler.handle(context))
        .await
        .expect("Designer must enforce its own deadline after the event stream ends");
    assert!(start.elapsed() >= Duration::from_millis(1_234_567));
    let error = result.error.expect("deadline failure");
    assert_eq!(error.code, "opencode_timeout");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert_eq!(error.details["model_session_started"], true);
    assert_design_ai_usage(&error, 320, 180, Some(42_500), true, true);
    let calls = runtime.inner.recorded();
    assert_eq!(calls.prompts.len(), 1);
    assert_eq!(calls.aborts.len(), 1);
    assert!(calls.stopped);
    assert!(uploader.uploads().is_empty());
    assert_eq!(env.head_of(&repo, "dev"), base);
}

#[tokio::test]
async fn generation_failures_classify_infrastructure_vs_generation_and_redact_errors() {
    let env = TestEnv::new("p909genfail");
    let repo = env.init_repo(PROJECT_ID);
    let base_commit = env.head_of(&repo, "dev");
    let services = env.services();

    // 1. OpenCode offline -> infrastructure classification, no uploads, default branch untouched.
    let offline_provider: atrium_worker::executor::RuntimeProvider = Arc::new(|_, _| {
        Err(OpenCodeError::offline(
            "health",
            format!("offline secret {SECRET_SENTINEL}"),
        ))
    });
    let uploader = RecordingUploader::new(false);
    let uploader_trait: Arc<dyn RenderArtifactUploader> = uploader.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let inner: Arc<dyn CommandHandler> = Arc::new(RecordingInner {
        calls: Arc::clone(&calls),
    });
    let offline_handler = DesignGenerationHandler::new(inner, offline_provider, uploader_trait);
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(2)),
        Cancellation::new(),
    );
    let result = offline_handler.handle(context).await;
    let _events = drain_events(&mut receiver);
    assert_eq!(result.status, CommandResultStatus::Failed);
    let error = result.error.expect("error");
    assert!(
        error.code == "worktree_failed"
            || error.code == "opencode_offline"
            || error.code == "opencode_http_status"
            || error.code == "opencode_protocol_error",
        "unexpected offline code {}",
        error.code
    );
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(!error.message.contains(SECRET_SENTINEL));
    assert!(uploader.uploads().is_empty());
    assert_eq!(env.head_of(&repo, "dev"), base_commit);

    // 2. OpenCode agent failure -> task-attributable generation failure with redacted message.
    let failing = Arc::new(FakeRuntime::new(FakeScript::failed(
        "ProviderError",
        format!("Agent failed with token {SECRET_SENTINEL} and {LEASE_TOKEN}"),
    )));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&failing) as Arc<dyn OpenCodeRuntime>;
    let uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(runtime, Arc::clone(&uploader));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(2)),
        Cancellation::new(),
    );
    let result = handler.handle(context).await;
    let events = drain_events(&mut receiver);
    assert_eq!(result.status, CommandResultStatus::Failed);
    let error = result.error.expect("error");
    assert_eq!(error.code, "opencode_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    assert!(!error.message.contains(SECRET_SENTINEL));
    assert!(!error.message.contains(LEASE_TOKEN));
    assert!(uploader.uploads().is_empty());
    let events_json = serde_json::to_string(&events).expect("events json");
    assert!(!events_json.contains(SECRET_SENTINEL));
    assert_eq!(env.head_of(&repo, "dev"), base_commit);

    // 3. OpenCode timeout -> infrastructure.
    let mut timed_out = FakeScript::success("never");
    timed_out.stream_error = Some(OpenCodeError::timeout(
        "wait",
        std::time::Duration::from_millis(50),
    ));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::new(FakeRuntime::with_scripts(vec![timed_out]));
    let uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(runtime, Arc::clone(&uploader));
    let (context, _receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(2)),
        Cancellation::new(),
    );
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    let error = result.error.expect("error");
    assert_eq!(error.code, "opencode_timeout");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(uploader.uploads().is_empty());

    // 4. A nested index cannot replace the variant root index; no partial uploads.
    let partial = FakeScript::success("only one root index")
        .with_file_edit("design-variants/concept_a/index.html", variant_html("A"))
        .with_file_edit(
            "design-variants/concept_b/docs/index.html",
            variant_html("Docs"),
        );
    let runtime: Arc<dyn OpenCodeRuntime> =
        Arc::new(FakeRuntime::with_scripts(vec![partial.clone()]));
    let uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(runtime, Arc::clone(&uploader));
    let (context, _receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(2)),
        Cancellation::new(),
    );
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    let error = result.error.expect("error");
    assert_eq!(error.code, "generation_invalid");
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    assert!(uploader.uploads().is_empty());
    assert_eq!(env.head_of(&repo, "dev"), base_commit);
}

#[tokio::test]
async fn generation_upload_failure_is_infrastructure_and_cancellation_stops_cleanly() {
    let env = TestEnv::new("p909gencancel");
    let repo = env.init_repo(PROJECT_ID);
    let base_commit = env.head_of(&repo, "dev");
    let services = env.services();

    // Upload failure -> artifact_io_failed infrastructure, no successful result.
    let runtime: Arc<dyn OpenCodeRuntime> =
        Arc::new(FakeRuntime::with_scripts(vec![generation_script()]));
    let uploader = RecordingUploader::new(true);
    let (handler, _) = build_handler(runtime, Arc::clone(&uploader));
    let (context, _receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(3)),
        Cancellation::new(),
    );
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    let error = result.error.expect("error");
    assert_eq!(error.code, "artifact_io_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(result.result.is_none());
    assert_eq!(env.head_of(&repo, "dev"), base_commit);

    // Cancellation before start returns cancelled and does not invoke OpenCode uploads.
    let runtime: Arc<dyn OpenCodeRuntime> =
        Arc::new(FakeRuntime::with_scripts(vec![generation_script()]));
    let uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(runtime, Arc::clone(&uploader));
    let cancellation = Cancellation::new();
    cancellation.cancel(atrium_worker::runtime::CommandCancelReason::ServerRequested);
    let (context, _receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(3)),
        cancellation,
    );
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Cancelled);
    assert!(uploader.uploads().is_empty());
    assert_eq!(env.head_of(&repo, "dev"), base_commit);

    // Path traversal escape attempt from OpenCode is rejected and no files escape the worktree.
    let escaping = FakeScript::success("escape attempt")
        .with_file_edit("../escape.txt", "nope")
        .with_file_edit("design-variants/concept_a/index.html", variant_html("A"));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::new(FakeRuntime::with_scripts(vec![escaping]));
    let uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(runtime, Arc::clone(&uploader));
    let (context, _receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(2)),
        Cancellation::new(),
    );
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    let error = result.error.expect("error");
    assert_eq!(error.code, "opencode_failed");
    assert!(uploader.uploads().is_empty());
    assert!(!env.root.join("escape.txt").exists());
    assert_eq!(env.head_of(&repo, "dev"), base_commit);
    let _ = (
        bound_text,
        Metadata::new,
        ProjectId::parse(PROJECT_ID).unwrap(),
    );
}

#[tokio::test]
async fn failed_generation_attempts_cleanup_worktree_and_branch_so_retry_succeeds() {
    let env = TestEnv::new("p909genretry");
    let repo = env.init_repo(PROJECT_ID);
    env.commit_file(
        &repo,
        "index.html",
        "<!doctype html><html><body><h1>Repository fixture context</h1></body></html>",
        "add fixture index",
    );
    let base_commit = env.head_of(&repo, "dev");
    let services = env.services();
    let isolated_branch = format!("atrium/task-design-{GENERATION_JOB_ID}");
    let task_dir = env
        .worktree_root
        .join(PROJECT_ID)
        .join(format!("task-design-{GENERATION_JOB_ID}"));

    // Attempt 1: partial generation failure (only one of three variants) must discard partial
    // worktree/branch so there is no dirty-worktree blocker or stale output.
    let partial = FakeScript::success("only one").with_file_edit(
        "design-variants/concept_a/index.html",
        variant_html("Only A"),
    );
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::new(FakeRuntime::with_scripts(vec![partial]));
    let uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(runtime, Arc::clone(&uploader));
    let (context, _receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(3)),
        Cancellation::new(),
    );
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    let error = result.error.expect("partial failure error");
    assert_eq!(error.code, "generation_invalid");
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    assert!(
        !task_dir.join(format!("run-{COMMAND_ID}")).exists(),
        "partial generation worktree must be cleaned"
    );
    assert!(!env.branch_exists(&repo, &isolated_branch));
    assert_eq!(env.head_of(&repo, "dev"), base_commit);
    assert_eq!(env.fixture_git_ok(&repo, &["status", "--porcelain"]), "");

    // Attempt 2: upload failure after committing the isolated variant branch must also clean up.
    let retry_command_id = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e33";
    let build_retry_context = |uploader: Arc<RecordingUploader>| {
        let runtime: Arc<dyn OpenCodeRuntime> =
            Arc::new(FakeRuntime::with_scripts(vec![generation_script()]));
        let (handler, _) = build_handler(runtime, uploader);
        let (mut context, receiver) = context_for(
            &services,
            CommandPayload::DesignGenerate(generation_payload(3)),
            Cancellation::new(),
        );
        let mut command = (*context.command).clone();
        command.command_id = CommandId::parse(retry_command_id).expect("retry command id");
        command.idempotency_key = "p909:retry:2".to_owned();
        command.attempt = 2;
        context.command = Arc::new(command);
        (handler, context, receiver)
    };
    let failing_uploader = RecordingUploader::new(true);
    let (handler, context, _receiver) = build_retry_context(Arc::clone(&failing_uploader));
    let result = handler.handle(context).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    let error = result.error.expect("upload failure error");
    assert_eq!(error.code, "artifact_io_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(
        !task_dir.join(format!("run-{retry_command_id}")).exists(),
        "failed upload worktree must be cleaned"
    );
    assert!(!env.branch_exists(&repo, &isolated_branch));
    assert_eq!(env.head_of(&repo, "dev"), base_commit);
    assert_eq!(env.fixture_git_ok(&repo, &["status", "--porcelain"]), "");

    // Attempt 3: retry with the same job succeeds against the real git repository.
    let success_uploader = RecordingUploader::new(false);
    let (handler, context, _receiver) = build_retry_context(Arc::clone(&success_uploader));
    let result = handler.handle(context).await;
    assert_eq!(
        result.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        result.error
    );
    let Some(CommandResultPayload::DesignGenerate(generate_result)) = result.result.as_ref() else {
        panic!("expected design.generate result");
    };
    assert_eq!(generate_result.manifest.variants.len(), 3);
    assert_eq!(success_uploader.uploads().len(), 4);
    assert_eq!(generate_result.isolated_ref, isolated_branch);
    assert_eq!(env.head_of(&repo, "dev"), base_commit);
    assert_eq!(
        env.head_of(&repo, &isolated_branch),
        generate_result.isolated_commit
    );
    assert!(
        !task_dir.join(format!("run-{retry_command_id}")).exists(),
        "successful attempt worktree is cleaned"
    );
    assert_eq!(env.fixture_git_ok(&repo, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn retried_generation_command_succeeds_when_isolated_branch_has_deterministic_output() {
    let env = TestEnv::new("p909genreuse");
    let repo = env.init_repo(PROJECT_ID);
    env.commit_file(
        &repo,
        "index.html",
        "<!doctype html><html><body><h1>Repository fixture context</h1></body></html>",
        "add fixture index",
    );
    let base_commit = env.head_of(&repo, "dev");
    let services = env.services();
    let isolated_branch = format!("atrium/task-design-{GENERATION_JOB_ID}");
    let task_dir = env
        .worktree_root
        .join(PROJECT_ID)
        .join(format!("task-design-{GENERATION_JOB_ID}"));

    // First attempt succeeds: its isolated branch/commit remains after worktree cleanup.
    let first_runtime: Arc<dyn OpenCodeRuntime> =
        Arc::new(FakeRuntime::with_scripts(vec![generation_script()]));
    let first_uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(first_runtime, Arc::clone(&first_uploader));
    let (context, _receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(3)),
        Cancellation::new(),
    );
    let first = handler.handle(context).await;
    assert_eq!(
        first.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        first.error
    );
    let Some(CommandResultPayload::DesignGenerate(first_result)) = first.result.as_ref() else {
        panic!("expected first design.generate result");
    };
    let existing_commit = first_result.isolated_commit.clone();
    assert_eq!(first_result.isolated_ref, isolated_branch);
    assert_eq!(env.head_of(&repo, &isolated_branch), existing_commit);
    assert!(
        !task_dir.join(format!("run-{COMMAND_ID}")).exists(),
        "first worktree is cleaned"
    );

    // Retried command for the same job reuses the isolated branch and rewrites identical
    // deterministic files, leaving nothing new to commit.
    let retry_command_id = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e44";
    let retry_runtime: Arc<dyn OpenCodeRuntime> =
        Arc::new(FakeRuntime::with_scripts(vec![generation_script()]));
    let retry_uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(retry_runtime, Arc::clone(&retry_uploader));
    let (mut context, _receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(3)),
        Cancellation::new(),
    );
    let mut command = (*context.command).clone();
    command.command_id = CommandId::parse(retry_command_id).expect("retry command id");
    command.idempotency_key = "p909:retry:existing-output".to_owned();
    command.attempt = 2;
    context.command = Arc::new(command);
    let retried = handler.handle(context).await;
    assert_eq!(
        retried.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        retried.error
    );
    let Some(CommandResultPayload::DesignGenerate(retry_result)) = retried.result.as_ref() else {
        panic!("expected retried design.generate result");
    };
    assert_eq!(retry_result.isolated_ref, isolated_branch);
    assert_eq!(
        retry_result.isolated_commit, existing_commit,
        "retry should reuse the existing deterministic isolated commit"
    );
    assert_eq!(retry_result.manifest.variants.len(), 3);
    assert_eq!(retry_uploader.uploads().len(), 4);
    assert_eq!(env.head_of(&repo, "dev"), base_commit);
    assert_eq!(env.head_of(&repo, &isolated_branch), existing_commit);
    assert!(
        !task_dir.join(format!("run-{retry_command_id}")).exists(),
        "retried worktree is cleaned"
    );
    assert_eq!(env.fixture_git_ok(&repo, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn generation_timeout_retains_actual_usage_and_completeness_flags() {
    let env = TestEnv::new("p909gentimeout");
    let repo = env.init_repo(PROJECT_ID);
    let base_commit = env.head_of(&repo, "dev");
    let services = env.services();

    let timed_out_script = FakeScript {
        stream_error: Some(OpenCodeError::timeout(
            "event stream",
            Duration::from_millis(5),
        )),
        ..generation_script()
    };
    let runtime: Arc<dyn OpenCodeRuntime> =
        Arc::new(FakeRuntime::with_scripts(vec![timed_out_script]));
    let uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(runtime, Arc::clone(&uploader));
    let (context, _receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(3)),
        Cancellation::new(),
    );
    let execution = handler.handle(context).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    assert_eq!(
        execution.usage.as_ref().map(|usage| (
            usage.input_tokens,
            usage.output_tokens,
            usage.cost_micros
        )),
        Some((320, 180, 42_500)),
        "timeout must retain actual session usage"
    );
    let error = execution.error.expect("timeout error");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    let detailed = &error.details["ai_usage"]["design_generation"];
    assert_eq!(detailed["input_tokens"], json!(320));
    assert_eq!(detailed["output_tokens"], json!(180));
    assert_eq!(detailed["cost_micros"], json!(42_500));
    assert_eq!(detailed["cost_known"], json!(true));
    assert_eq!(detailed["tokens_known"], json!(true));
    assert!(uploader.uploads().is_empty());
    assert_eq!(env.head_of(&repo, "dev"), base_commit);
}

fn assert_design_ai_usage(
    error: &CommandError,
    input_tokens: u64,
    output_tokens: u64,
    cost_micros: Option<u64>,
    cost_known: bool,
    tokens_known: bool,
) {
    let detailed = &error.details["ai_usage"]["design_generation"];
    assert_eq!(detailed["input_tokens"], json!(input_tokens));
    assert_eq!(detailed["output_tokens"], json!(output_tokens));
    match cost_micros {
        Some(cost) => assert_eq!(detailed["cost_micros"], json!(cost)),
        None => assert!(
            detailed["cost_micros"].is_null(),
            "unknown cost must stay null, got {}",
            detailed["cost_micros"]
        ),
    }
    assert_eq!(detailed["cost_known"], json!(cost_known));
    assert_eq!(detailed["tokens_known"], json!(tokens_known));
}

#[tokio::test]
async fn missing_generated_variant_preserves_session_usage_in_failure() {
    let env = TestEnv::new("p909genmissingusage");
    let repo = env.init_repo(PROJECT_ID);
    let base_commit = env.head_of(&repo, "dev");
    let services = env.services();

    let partial = FakeScript::success("only one variant")
        .with_usage(320, 180, 42_500)
        .with_file_edit(
            "design-variants/concept_a/index.html",
            variant_html("Only A"),
        );
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::new(FakeRuntime::with_scripts(vec![partial]));
    let uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(runtime, Arc::clone(&uploader));
    let (context, _receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(3)),
        Cancellation::new(),
    );
    let execution = handler.handle(context).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let usage = execution.usage.expect("missing variant failure usage");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (320, 180, 42_500)
    );
    let error = execution.error.expect("missing variant error");
    assert_eq!(error.code, "generation_invalid");
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    assert_design_ai_usage(&error, 320, 180, Some(42_500), true, true);
    assert!(uploader.uploads().is_empty());
    assert_eq!(env.head_of(&repo, "dev"), base_commit);
}

#[tokio::test]
async fn upload_failure_preserves_session_usage_in_failure() {
    let env = TestEnv::new("p909genuploadusage");
    let repo = env.init_repo(PROJECT_ID);
    let base_commit = env.head_of(&repo, "dev");
    let services = env.services();

    let runtime: Arc<dyn OpenCodeRuntime> =
        Arc::new(FakeRuntime::with_scripts(vec![generation_script()]));
    let uploader = RecordingUploader::new(true);
    let (handler, _) = build_handler(runtime, Arc::clone(&uploader));
    let (context, _receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(3)),
        Cancellation::new(),
    );
    let execution = handler.handle(context).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let usage = execution.usage.expect("upload failure usage");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (320, 180, 42_500)
    );
    let error = execution.error.expect("upload failure error");
    assert_eq!(error.code, "artifact_io_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert_design_ai_usage(&error, 320, 180, Some(42_500), true, true);
    assert!(execution.result.is_none());
    assert_eq!(env.head_of(&repo, "dev"), base_commit);
}

#[tokio::test]
async fn cancellation_racing_failed_result_with_unknown_cost_keeps_unknown_flag() {
    let env = TestEnv::new("p909gencancelunknowncost");
    let repo = env.init_repo(PROJECT_ID);
    let base_commit = env.head_of(&repo, "dev");
    let services = env.services();

    let failed = FakeScript::failed("provider_failed", "provider failed after tokens")
        .with_usage(320, 180, 0)
        .with_unknown_cost();
    let cancellation = Cancellation::new();
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::new(InterruptedRuntime::new(
        FakeRuntime::with_scripts(vec![failed]),
        SessionInterruption::CancelOnStats(cancellation.clone()),
    ));
    let uploader = RecordingUploader::new(false);
    let (handler, _) = build_handler(runtime, Arc::clone(&uploader));
    let (context, _receiver) = context_for(
        &services,
        CommandPayload::DesignGenerate(generation_payload(3)),
        cancellation,
    );
    let execution = handler.handle(context).await;
    assert_eq!(execution.status, CommandResultStatus::Cancelled);
    let usage = execution.usage.expect("cancelled failed-result usage");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (320, 180, 0)
    );
    let error = execution.error.expect("cancelled failed-result error");
    assert_eq!(error.code, "cancelled");
    assert_design_ai_usage(&error, 320, 180, None, false, true);
    assert!(uploader.uploads().is_empty());
    assert_eq!(env.head_of(&repo, "dev"), base_commit);
}
