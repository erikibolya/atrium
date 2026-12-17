//! Worker permanent-delete workspace cleanup bridge.
//!
//! Claims durable cleanup jobs produced by server permanent deletes and removes only recorded task
//! worktrees/branches through [`WorktreeService::cleanup`]. Dirty, locked, symlinked or
//! out-of-root paths are preserved and reported; the project base repository checkout is never
//! deleted or reset.

use std::fmt;
use std::time::Duration;

use atrium_contracts::ids::{LeaseId, WorkerId};
use atrium_contracts::lifecycle::{
    DeleteCleanupInventory, DeleteCleanupJobStatus, DeleteCleanupResultStatus,
    WorkerDeleteCleanupJobDispatch, WorkerDeleteCleanupResultRequest,
    WorkerDeleteCleanupResultResponse,
};
use atrium_contracts::time::Timestamp;
use tracing::warn;

use crate::client::{ClientError, WorkerClient};
use crate::exec::CancelToken;
use crate::protocol::timestamp_now;
use crate::worktree::{CleanupRequest, WorktreeError, WorktreeService};

const MAX_RESULT_RETRIES: usize = 3;
const INITIAL_RETRY_BACKOFF: Duration = Duration::from_millis(200);
const MAX_RETRY_BACKOFF: Duration = Duration::from_secs(10);

/// Outcome of one permanent-delete cleanup claim/execute cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteCleanupJobOutcome {
    /// No eligible job was available (`204 No Content`).
    NoJob,
    /// One job was claimed, processed and its typed result was accepted by the server.
    Submitted {
        /// Server job id.
        job_id: String,
        /// Result status submitted by the worker.
        result_status: DeleteCleanupResultStatus,
        /// Resulting server job status.
        job_status: DeleteCleanupJobStatus,
        /// True when the server replayed an idempotent result.
        replayed: bool,
    },
    /// Shutdown/cancellation interrupted before result submission.
    Cancelled {
        /// Server job id.
        job_id: String,
    },
    /// The claimed lease had already expired; no result was submitted.
    LeaseExpired {
        /// Server job id.
        job_id: String,
    },
}

/// Worker bridge wrapping the worktree service for permanent-delete cleanup jobs.
#[derive(Clone)]
pub struct WorkerDeleteCleanupBridge {
    worktree: WorktreeService,
}

impl fmt::Debug for WorkerDeleteCleanupBridge {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WorkerDeleteCleanupBridge")
            .finish_non_exhaustive()
    }
}

impl WorkerDeleteCleanupBridge {
    /// Creates a bridge from the worker's worktree service.
    #[must_use]
    pub const fn new(worktree: WorktreeService) -> Self {
        Self { worktree }
    }

    /// Claims at most one queued cleanup job, safely removes recorded task worktrees/branches on
    /// this worker and submits the typed result.
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] for claim/result transport, auth, protocol or API failures.
    pub async fn claim_and_execute(
        &self,
        client: &WorkerClient,
        worker_id: WorkerId,
        now: Timestamp,
        cancel: Option<CancelToken>,
    ) -> Result<DeleteCleanupJobOutcome, ClientError> {
        let Some(job) = client.claim_delete_cleanup(worker_id).await? else {
            return Ok(DeleteCleanupJobOutcome::NoJob);
        };
        let job_id = job.job_id.clone();
        if is_cancelled(cancel.as_ref()) {
            return Ok(DeleteCleanupJobOutcome::Cancelled { job_id });
        }
        if now.unix_millis() > job.lease_expires_at.unix_millis() {
            return Ok(DeleteCleanupJobOutcome::LeaseExpired { job_id });
        }
        let project_id = job.project_id.as_uuid().to_string();
        let inventory = job.inventory.clone();
        let worktree = self.worktree.clone();
        let cleanup = tokio::task::spawn_blocking(move || {
            execute_cleanup(&worktree, &project_id, &inventory)
        })
        .await
        .unwrap_or_else(|_| CleanupExecution::failed());
        if is_cancelled(cancel.as_ref()) {
            return Ok(DeleteCleanupJobOutcome::Cancelled { job_id });
        }
        if timestamp_now().unix_millis() > job.lease_expires_at.unix_millis() {
            return Ok(DeleteCleanupJobOutcome::LeaseExpired { job_id });
        }
        let request = build_result_request(worker_id, &job, cleanup)?;
        let response = submit_result_with_retry(client, &job_id, &request).await?;
        Ok(DeleteCleanupJobOutcome::Submitted {
            job_id,
            result_status: request.status,
            job_status: response.status,
            replayed: response.replayed,
        })
    }
}

struct CleanupExecution {
    removed_task_ids: Vec<atrium_contracts::ids::TaskId>,
    removed_branches: Vec<String>,
    preserved: Vec<String>,
    repo_missing: usize,
    errors: usize,
}

impl CleanupExecution {
    const fn failed() -> Self {
        Self {
            removed_task_ids: Vec::new(),
            removed_branches: Vec::new(),
            preserved: Vec::new(),
            repo_missing: 0,
            errors: 1,
        }
    }
}

fn execute_cleanup(
    worktree: &WorktreeService,
    project_id: &str,
    inventory: &DeleteCleanupInventory,
) -> CleanupExecution {
    let mut execution = CleanupExecution {
        removed_task_ids: Vec::new(),
        removed_branches: Vec::new(),
        preserved: Vec::new(),
        repo_missing: 0,
        errors: 0,
    };
    for task_id in &inventory.task_ids {
        let task = task_id.as_uuid().to_string();
        let request = CleanupRequest::new(project_id, &task).with_delete_branch(true);
        match worktree.cleanup(&request) {
            Ok(outcome) => {
                let removed_worktree = !outcome.removed_worktrees.is_empty();
                if removed_worktree || outcome.removed_branch {
                    execution.removed_task_ids.push(*task_id);
                }
                if outcome.removed_branch {
                    execution
                        .removed_branches
                        .push(format!("atrium/task-{task}"));
                }
                if !outcome.preserved_dirty.is_empty()
                    || !outcome.preserved_other.is_empty()
                    || !outcome.preserved_outside_root.is_empty()
                {
                    execution
                        .preserved
                        .push(format!("worktree_preserved:{task}"));
                }
                if outcome.branch_present {
                    execution
                        .preserved
                        .push(format!("branch_present:atrium/task-{task}"));
                }
            }
            Err(WorktreeError::RepoMissing { .. }) => {
                execution.repo_missing += 1;
            }
            Err(_) => {
                execution.errors += 1;
                execution.preserved.push(format!("task_error:{task}"));
            }
        }
    }
    if execution.repo_missing > 0 {
        execution
            .preserved
            .push(format!("repo_not_on_worker:{project_id}"));
    }
    execution
}

fn build_result_request(
    worker_id: WorkerId,
    job: &WorkerDeleteCleanupJobDispatch,
    execution: CleanupExecution,
) -> Result<WorkerDeleteCleanupResultRequest, ClientError> {
    let lease_id = LeaseId::from_uuid(job.lease_id.as_uuid());
    let status = if execution.errors > 0 {
        DeleteCleanupResultStatus::Failed
    } else if job.inventory.task_ids.is_empty()
        || execution.repo_missing == job.inventory.task_ids.len()
    {
        DeleteCleanupResultStatus::Skipped
    } else if execution.preserved.is_empty() && execution.repo_missing == 0 {
        DeleteCleanupResultStatus::Succeeded
    } else {
        DeleteCleanupResultStatus::Partial
    };
    Ok(WorkerDeleteCleanupResultRequest {
        worker_id,
        lease_id,
        lease_token: job.lease_token.clone(),
        status,
        removed_task_ids: execution.removed_task_ids,
        removed_branches: execution.removed_branches,
        preserved: execution.preserved,
        error_code: (status == DeleteCleanupResultStatus::Failed)
            .then(|| "worktree_cleanup_failed".to_owned()),
        error_message: (status == DeleteCleanupResultStatus::Failed)
            .then(|| "One or more recorded task worktrees could not be cleaned safely.".to_owned()),
    })
}

async fn submit_result_with_retry(
    client: &WorkerClient,
    job_id: &str,
    request: &WorkerDeleteCleanupResultRequest,
) -> Result<WorkerDeleteCleanupResultResponse, ClientError> {
    let mut retries = 0usize;
    let mut backoff = INITIAL_RETRY_BACKOFF;
    loop {
        match client.submit_delete_cleanup_result(job_id, request).await {
            Ok(response) => return Ok(response),
            Err(error) if error.is_retryable() && retries < MAX_RESULT_RETRIES => {
                retries += 1;
                let delay = error
                    .retry_after_ms()
                    .map_or(backoff, Duration::from_millis)
                    .min(MAX_RETRY_BACKOFF);
                warn!(
                    job_id = %job_id,
                    retry = retries,
                    "delete cleanup result submission failed; retrying idempotently"
                );
                tokio::time::sleep(delay).await;
                backoff = backoff.saturating_mul(2).min(MAX_RETRY_BACKOFF);
            }
            Err(error) => return Err(error),
        }
    }
}

fn is_cancelled(cancel: Option<&CancelToken>) -> bool {
    cancel.is_some_and(CancelToken::is_cancelled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use atrium_contracts::ids::{LeaseId, ProjectId, TaskId};
    use atrium_contracts::lifecycle::PermanentDeleteTargetType;

    const ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6da001";

    fn dispatch(task_ids: Vec<TaskId>) -> WorkerDeleteCleanupJobDispatch {
        WorkerDeleteCleanupJobDispatch {
            job_id: ID.to_owned(),
            project_id: ProjectId::parse(ID).expect("project id"),
            target_type: PermanentDeleteTargetType::Task,
            lease_id: LeaseId::parse(ID).expect("lease id"),
            lease_token: "token".to_owned(),
            lease_expires_at: Timestamp::from_unix_millis(1_000).expect("timestamp"),
            inventory: DeleteCleanupInventory {
                task_ids,
                run_ids: Vec::new(),
                branches: Vec::new(),
                evidence_directories: Vec::new(),
                intake_directories: Vec::new(),
                repository_untouched: true,
            },
        }
    }

    #[test]
    fn cleanup_result_maps_preserved_partial_missing_skipped_and_failed() {
        let worker_id = WorkerId::parse(ID).expect("worker id");
        let task = TaskId::parse(ID).expect("task id");

        let partial = build_result_request(
            worker_id,
            &dispatch(vec![task]),
            CleanupExecution {
                removed_task_ids: vec![task],
                removed_branches: vec![format!("atrium/task-{task}")],
                preserved: vec![format!("worktree_preserved:{task}")],
                repo_missing: 0,
                errors: 0,
            },
        )
        .expect("partial request");
        assert_eq!(partial.status, DeleteCleanupResultStatus::Partial);
        assert_eq!(partial.removed_task_ids, vec![task]);
        assert!(partial.error_code.is_none());

        let skipped = build_result_request(
            worker_id,
            &dispatch(vec![task]),
            CleanupExecution {
                removed_task_ids: Vec::new(),
                removed_branches: Vec::new(),
                preserved: vec!["repo_not_on_worker".to_owned()],
                repo_missing: 1,
                errors: 0,
            },
        )
        .expect("skipped request");
        assert_eq!(skipped.status, DeleteCleanupResultStatus::Skipped);

        let failed =
            build_result_request(worker_id, &dispatch(vec![task]), CleanupExecution::failed())
                .expect("failed request");
        assert_eq!(failed.status, DeleteCleanupResultStatus::Failed);
        assert_eq!(
            failed.error_code.as_deref(),
            Some("worktree_cleanup_failed")
        );
        assert!(failed.error_message.is_some());
    }
}
