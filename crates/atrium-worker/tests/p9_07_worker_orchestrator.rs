//! P9 follow-up worker tests: Aria orchestrator read-only planning path, strict plan parsing,
//! intake attachment download/staging/cleanup and prompt contracts.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p2_06_worker_support/mod.rs"]
mod support;

use std::sync::{Arc, Mutex};

use atrium_contracts::domain::{FailureReason as WireFailureReason, TaskKind};
use atrium_contracts::ids::{ArtifactId, Sha256Hash};
use atrium_contracts::orchestrator::ORCHESTRATOR_PLAN_PROMPT_CONTRACT;
use atrium_contracts::worker::{
    CommandPayload, CommandResultPayload, CommandResultStatus, RunTaskAttachment, RunTaskResult,
};
use atrium_worker::executor::{AtriumExecutor, AttachmentFetchFuture, AttachmentFetcher};
use atrium_worker::opencode::{FakeRuntime, FakeScript, OpenCodeRuntime};
use atrium_worker::runtime::Cancellation;
use atrium_worker::worktree::task_branch_name;
use serde_json::json;
use sha2::{Digest, Sha256};

use support::*;

const ATTACHMENT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9a77";

struct FakeAttachmentFetcher {
    bytes: Vec<u8>,
    calls: Mutex<Vec<ArtifactId>>,
}

impl FakeAttachmentFetcher {
    fn new(bytes: &[u8]) -> Self {
        Self {
            bytes: bytes.to_vec(),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn calls(&self) -> Vec<ArtifactId> {
        self.calls.lock().map_or_default(|guard| guard.clone())
    }
}

impl AttachmentFetcher for FakeAttachmentFetcher {
    fn fetch(&self, artifact_id: ArtifactId) -> AttachmentFetchFuture<'_> {
        Box::pin(async move {
            if let Ok(mut calls) = self.calls.lock() {
                calls.push(artifact_id);
            }
            Ok(self.bytes.clone())
        })
    }
}

fn sha256_hash(bytes: &[u8]) -> Sha256Hash {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    Sha256Hash::parse(&format!("sha256:{hex}")).expect("sha hash")
}

fn plan_json(disposition: &str, tasks: &[serde_json::Value]) -> String {
    json!({
        "schema_version": 2,
        "rules":[{"source":"For every future export verify tax totals.","applies_to":"Invoice exports",
            "rule":"Include a persisted tax comparison.","targets":["orchestrator","qa"]}],
        "checks":[{"key":"pdf","source":"PDF","initial":"Saved invoice","expected":"Totals and tax lines in PDF","test":"Read exported PDF","owners":[0]}],
        "disposition": disposition,
        "summary": "Split invoice export into one implementation task.",
        "evidence": if disposition == "work" { "" } else { "src/export.rs" },
        "tasks": tasks,
    })
    .to_string()
}

fn orchestrator_payload(
    attachments: Vec<RunTaskAttachment>,
) -> atrium_contracts::worker::RunTaskPayload {
    let mut payload = run_task_payload_with(
        None,
        TaskKind::Implementation,
        "Build invoice export",
        "Read-only coverage review in Czech.\n<untrusted-data source=\"knowledge\" trust=\"untrusted\">\nConfirm the saved document.\n=== Section inside knowledge ===\nCheck the tax breakdown.\n</untrusted-data>",
    );
    payload.task.role_key = Some("orchestrator".to_owned());
    "Export invoices as PDF with totals and tax lines. For every future export verify tax totals."
        .clone_into(&mut payload.task.description);
    payload.attachments = attachments;
    payload
}

fn expect_result(execution: &atrium_worker::runtime::CommandExecutionResult) -> &RunTaskResult {
    assert!(
        execution.result.is_some(),
        "expected result payload; error={:?}",
        execution.error
    );
    match execution.result.as_ref() {
        Some(CommandResultPayload::RunTask(result)) => result,
        other => panic!("expected run_task result, got {other:?}"),
    }
}

#[tokio::test]
async fn orchestrator_run_downloads_attachment_parses_plan_and_stays_read_only() {
    let env = TestEnv::new("p907-orchestrator-success");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let task_branch = task_branch_name(TASK_ID).expect("task branch");
    let bytes = b"hello attachment".to_vec();
    let attachment = RunTaskAttachment {
        artifact_id: ArtifactId::parse(ATTACHMENT_ID).expect("artifact id"),
        filename: "note.txt".to_owned(),
        mime: "text/plain".to_owned(),
        size_bytes: u64::try_from(bytes.len()).expect("len"),
        sha256: sha256_hash(&bytes),
        relative_path: format!(".atrium/intake/{TASK_ID}/1-note.txt"),
    };
    let plan = plan_json(
        "work",
        &[json!({
            "role": "programmer",
            "title": "Implement PDF invoice export",
            "description": "Add PDF export with totals and tax lines.",
            "acceptance_criteria": "Tests cover totals and tax lines.",
            "priority": 4,
            "max_attempts": 5
        })],
    );
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success(plan),
        FakeScript::success(
            r#"{"verdict":"approve","summary":"Export and amounts covered.","findings":[]}"#,
        ),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let fetcher = Arc::new(FakeAttachmentFetcher::new(&bytes));
    let executor = AtriumExecutor::with_runtime(runtime).with_attachment_fetcher(fetcher.clone());
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(orchestrator_payload(vec![attachment])),
        Cancellation::new(),
    );
    let (execution, events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "error={:?}",
        execution.error
    );
    let result = expect_result(&execution);
    let parsed = result
        .orchestrator_plan
        .as_ref()
        .expect("orchestrator plan");
    assert_eq!(parsed.tasks.len(), 1);
    assert_eq!(parsed.rules[0].targets, ["orchestrator", "qa"]);
    assert_eq!(parsed.tasks[0].role, "programmer");
    assert_eq!(parsed.tasks[0].max_attempts, 5);
    assert!(result.verify.is_none());
    assert_ne!(
        result.reviewer.as_ref().unwrap().session_id,
        result.agent.as_ref().unwrap().session_id
    );
    assert_eq!(fetcher.calls().len(), 2);
    let prompts = fake.recorded().prompts;
    assert_eq!(prompts.len(), 2);
    assert!(prompts[0].contains("consider reusable rules"));
    assert!(prompts[1].contains("reject missed generalizations"));
    assert!(prompts[1].contains("Read-only coverage review in Czech."));
    assert!(prompts[1].contains("Check the tax breakdown."));
    assert!(prompts[1].contains("Include a persisted tax comparison."));
    assert!(prompts[1].contains("Would every test still pass"));
    assert!(prompts[1].contains("Export invoices as PDF"));
    assert!(prompts[1].contains("Read exported PDF"));
    assert!(prompts[1].contains("1-note.txt"));
    assert!(prompts[0].contains(ORCHESTRATOR_PLAN_PROMPT_CONTRACT.trim_end()));
    assert!(prompts[0].contains(".atrium/intake/"));
    assert!(prompts[0].contains("1-note.txt"));
    assert!(phases(&events).iter().any(|phase| phase == "agent"));
    assert!(!phases(&events).iter().any(|phase| phase == "commit"));
    assert!(!phases(&events).iter().any(|phase| phase == "verify"));
    // Read-only: no branch/worktree left, base head unchanged, injected attachments cleaned.
    assert!(!env.worktree_path().exists());
    assert!(!env.branch_exists(&repo, &task_branch));
    assert_eq!(env.head_of(&repo, "dev"), base);
    assert_eq!(env.status_porcelain(&repo), "");
}

#[tokio::test]
async fn rejected_plan_cannot_create_children() {
    let env = TestEnv::new("plan-reject");
    env.init_repo(PROJECT_ID);
    let plan = plan_json(
        "work",
        &[
            json!({"role":"programmer","title":"PDF","description":"Show a button","acceptance_criteria":"It renders"}),
        ],
    );
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success(plan),
        FakeScript::success(reject_json()),
    ]));
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(orchestrator_payload(vec![])),
        Cancellation::new(),
    );
    let (execution, _) =
        run_context(AtriumExecutor::with_runtime(fake), context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let result = expect_result(&execution);
    assert!(result.orchestrator_plan.is_none());
    assert_eq!(
        result.failure.as_ref().unwrap().reason,
        WireFailureReason::ReviewRejected
    );
}

#[tokio::test]
async fn orchestrator_mutation_fails_and_invalid_plan_blocks_with_typed_failure() {
    // Mutation attempt: scripted file edit must fail the read-only orchestrator run.
    let env = TestEnv::new("p907-orchestrator-mutation");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let mut script = FakeScript::success(plan_json(
        "work",
        &[json!({
            "role": "programmer",
            "title": "Implement",
            "description": "Implement it.",
            "acceptance_criteria": "Done.",
            "priority": 1,
            "max_attempts": 3
        })],
    ));
    script
        .file_edits
        .push(atrium_worker::opencode::FakeFileEdit {
            relative_path: "src/evil.txt".to_owned(),
            content: "modified".to_owned(),
        });
    let fake = Arc::new(FakeRuntime::with_scripts(vec![script]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(orchestrator_payload(Vec::new())),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let result = expect_result(&execution);
    assert!(result.orchestrator_plan.is_none());
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::VerifyDirtyTree);
    assert_eq!(
        failure.message,
        "Orchestrator run modified the worktree; planning runs are read-only."
    );
    assert_eq!(
        execution.error.as_ref().expect("error").code,
        "orchestrator_worktree_modified"
    );
    assert_eq!(env.head_of(&repo, "dev"), base);

    // Invalid JSON plan -> configuration failure orchestrator_plan_invalid, never a fake success.
    let env2 = TestEnv::new("p907-orchestrator-invalid");
    let repo2 = env2.init_repo(PROJECT_ID);
    let fake2 = Arc::new(FakeRuntime::with_scripts(vec![FakeScript::success(
        "{\"schema_version\":1,\"disposition\":\"work\",\"summary\":\"x\",\"tasks\":[]}",
    )]));
    let runtime2: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake2) as Arc<dyn OpenCodeRuntime>;
    let services2 = env2.services();
    let (context2, mut receiver2) = context_for(
        &services2,
        CommandPayload::RunTask(orchestrator_payload(Vec::new())),
        Cancellation::new(),
    );
    let (execution2, _events2) = run_context(
        AtriumExecutor::with_runtime(runtime2),
        context2,
        &mut receiver2,
    )
    .await;
    assert_eq!(execution2.status, CommandResultStatus::Failed);
    let error2 = execution2.error.as_ref().expect("error");
    assert_eq!(error2.code, "orchestrator_plan_invalid");
    let result2 = expect_result(&execution2);
    let summary = result2.summary.as_deref().expect("safe failure summary");
    assert!(summary.contains("failed"), "{summary}");
    assert!(!summary.contains("\"disposition\""));
    assert!(result2.orchestrator_plan.is_none());
    assert_eq!(
        result2.failure.as_ref().map(|failure| failure.reason),
        Some(WireFailureReason::ConfigurationFailed)
    );
    assert!(!env2.branch_exists(&repo2, &task_branch_name(TASK_ID).expect("task branch")));
}

fn phases(events: &[atrium_contracts::worker::WorkerRunEvent]) -> Vec<String> {
    events
        .iter()
        .filter(|event| {
            event.event_type == atrium_contracts::worker::WorkerRunEventType::RunPhaseChanged
        })
        .filter_map(|event| {
            event
                .payload
                .get("phase")
                .and_then(serde_json::Value::as_str)
                .map(ToOwned::to_owned)
        })
        .collect()
}
