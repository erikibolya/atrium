//! Drive the real review and merge hooks for standalone tasks and planned children.
use atrium_core::{RunStatus, TaskStatus};
use atrium_server::queue::{
    ClaimContext, ClaimedCommand, CommandCompletionStatus, CommandKind, CompleteCommandRequest,
    QueueService,
};
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

pub async fn finish_and_merge(
    service: &QueueService,
    claimed: &ClaimedCommand,
    project: Uuid,
    now: OffsetDateTime,
    base: &str,
    commit: &str,
    expected: TaskStatus,
) {
    let task = claimed.command.task_id.unwrap();
    let branch = format!("atrium/task-{task}");
    let worker = claimed.command.worker_id.unwrap();
    let finish = async |claim: &ClaimedCommand, result: Value| {
        service
            .complete_command(
                &CompleteCommandRequest {
                    command_id: claim.command.id,
                    worker_id: worker,
                    lease_id: claim.lease_id,
                    lease_token: claim.lease_token.clone(),
                    idempotency_key: Some(claim.command.idempotency_key.clone()),
                    status: CommandCompletionStatus::Succeeded,
                    result: Some(result),
                    error: None,
                    usage: None,
                    artifacts: Vec::new(),
                    started_at: claim.command.started_at.or(Some(now)),
                    finished_at: Some(now),
                    now,
                },
                &atrium_server::budgets::BudgetSpendCompletionHook::new(),
            )
            .await
            .expect("complete claimed command");
    };
    finish(
        claimed,
        json!({
            "branch_name":branch,"base_branch":"dev","base_commit":base,
            "head_commit":"b".repeat(40),"changed_files":["src/lib.rs"],
            "verify":{"command":"cargo test","exit_code":0,"timed_out":false,"duration_ms":1,
                      "output":"passed","output_truncated":false},
            "reviewer":{"verdict":"approve","session_id":"independent-review","summary":"Approved"}
        }),
    )
    .await;
    assert_eq!(
        service.get_task(task).await.unwrap().unwrap().status,
        TaskStatus::Review
    );
    let merge = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            available_slots: 1,
            now,
            supported_kinds: vec![CommandKind::MergeRun],
        })
        .await
        .unwrap()
        .expect("verified merge");
    assert_eq!(merge.command.run_id, claimed.command.run_id);
    finish(
        &merge,
        json!({
            "target_branch":"dev","task_branch":branch,"merged":true,
            "target_head":commit,"merge_commit":commit
        }),
    )
    .await;
    assert_eq!(
        service.get_task(task).await.unwrap().unwrap().status,
        expected
    );
    let run = service
        .get_run(claimed.command.run_id.unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(run.status, RunStatus::Succeeded);
    assert_eq!(run.merge_commit.as_deref(), Some(commit));
}
