//! P2-06 server run lifecycle/evidence/merge/review-gate tests against real PostgreSQL.
//!
//! Covers the full-autonomy success slice (`run_task` evidence -> reviewer decision -> `merge_run`
//! enqueue -> merge result -> acceptance pending/run succeeded + replay idempotency), human/design/visual
//! auto-merge restrictions, verify/reviewer feedback signatures and limits, attempt exhaustion,
//! infrastructure-budget retries (including MSB3026 classification and worker reclassification
//! rejection), configuration blocks without attempt consumption, malformed result rollback,
//! merge conflicts and merge infrastructure retries.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::type_complexity
)]

mod support;

use atrium_contracts::common::TokenUsage;
use atrium_contracts::domain::{
    ProtocolFailureClass, ReviewFinding as WireFinding, ReviewFindingSeverity as WireSeverity,
    ReviewVerdict as WireVerdict,
};
use atrium_contracts::ids::Sha256Hash;
use atrium_contracts::worker::{
    AgentRunStats, CommandError, CommitSummary, GitConflictInfo, MergeRunResult, ReviewerOutcome,
    RunTaskFailure, RunTaskResult, VerifyEvidence, WorkerArtifactRef,
};
use atrium_core::{ReviewFeedbackLimits, TaskKind};
use atrium_server::queue::{
    AppendWorkerEventsRequest, ClaimContext, ClaimedCommand, CommandCompletionHook,
    CommandCompletionStatus, CommandKind, CompleteCommandRequest, CompletionOutcome,
    CreateTaskInput, ProjectLoopState, QueueActor, QueueError, QueueService, QueueTaskRequest,
    RenewLeaseRequest, SetProjectLoopStateRequest, WorkerEventInput,
};
use atrium_server::runs::RunsCompletionHook;
use atrium_worker::exec::{CommandRunner, ExecPolicy};
use atrium_worker::worktree::{
    CleanupRequest, MergeToDefaultRequest, PrepareRequest, WorktreeConfig, WorktreeError,
    WorktreeService,
};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("fixed timestamp")
}

fn new_id() -> Uuid {
    Uuid::now_v7()
}

async fn seed_account(pool: &PgPool, email: &str) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role, status) \
         VALUES ($1, $2, 'P206 Test User', 'owner', 'active')",
    )
    .bind(id)
    .bind(email)
    .execute(pool)
    .await
    .expect("insert account");
    id
}

async fn seed_project(
    pool: &PgPool,
    slug: &str,
    created_by: Uuid,
    policy: &str,
    verify_command: Option<&str>,
    default_branch: &str,
) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, verify_command, review_policy, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(format!("Project {slug}"))
    .bind(slug)
    .bind(default_branch)
    .bind(verify_command)
    .bind(policy)
    .bind(created_by)
    .execute(pool)
    .await
    .expect("insert project");
    id
}

async fn seed_worker(pool: &PgPool, key: &str) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, status, last_heartbeat_at, capacity_slots) \
         VALUES ($1, $2, 'P206 Worker', 'idle', $3, 1)",
    )
    .bind(id)
    .bind(key)
    .bind(at(0))
    .execute(pool)
    .await
    .expect("insert worker");
    id
}

async fn create_task(
    service: &QueueService,
    project: Uuid,
    account: Uuid,
    kind: TaskKind,
    title: &str,
    now: OffsetDateTime,
) -> Uuid {
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: title.to_owned(),
            description: Some("P2-06 test task".to_owned()),
            kind,
            priority: 0,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: Some("Verify passes and reviewer approves.".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(account),
            now,
        })
        .await
        .expect("create task");
    let queued = service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now,
        })
        .await
        .expect("queue task");
    assert_eq!(queued.command.kind, CommandKind::RunTask);
    task.id
}

async fn set_task_limits(pool: &PgPool, task_id: Uuid, max_attempts: i32, max_infra: i32) {
    sqlx::query("UPDATE tasks SET max_attempts = $1, max_infra_attempts = $2 WHERE id = $3")
        .bind(max_attempts)
        .bind(max_infra)
        .bind(task_id)
        .execute(pool)
        .await
        .expect("update task limits");
}

async fn claim_next(
    service: &QueueService,
    worker: Uuid,
    project: Uuid,
    now: OffsetDateTime,
    kinds: &[CommandKind],
) -> ClaimedCommand {
    service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: kinds.to_vec(),
            available_slots: 1,
            now,
        })
        .await
        .expect("claim")
        .expect("claimed command")
}

fn hash_char(ch: char) -> Sha256Hash {
    Sha256Hash::parse(&format!("sha256:{}", ch.to_string().repeat(64))).expect("sha hash")
}

fn sample_artifact() -> WorkerArtifactRef {
    WorkerArtifactRef {
        kind: "log".to_owned(),
        path: "logs/verify.txt".to_owned(),
        sha256: hash_char('a'),
        size_bytes: 42,
        mime: "text/plain".to_owned(),
    }
}

fn sample_usage() -> TokenUsage {
    TokenUsage {
        input_tokens: 10,
        output_tokens: 5,
        cost_micros: 250_000,
    }
}

fn approve_result(branch: &str, verify_command: &str) -> RunTaskResult {
    RunTaskResult {
        branch_name: Some(branch.to_owned()),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: vec![CommitSummary {
            sha: "head222".to_owned(),
            subject: "Implement the task".to_owned(),
        }],
        changed_files: vec!["src/lib.rs".to_owned(), "src/footer.rs".to_owned()],
        diff_stat: Some("2 files changed, 14 insertions(+)".to_owned()),
        diff_summary: Some("Implemented feature password=TEST_p06_diff_secret".to_owned()),
        verify: Some(VerifyEvidence {
            command: verify_command.to_owned(),
            exit_code: Some(0),
            timed_out: false,
            duration_ms: 42,
            output: "all tests passed atr_pat_TEST_p06_verify_secret".to_owned(),
            output_truncated: false,
        }),
        agent: Some(AgentRunStats {
            session_id: Some("ses_p06".to_owned()),
            model: Some("fixture/model".to_owned()),
            duration_ms: Some(100),
            usage: sample_usage(),
            stats: serde_json::Map::new(),
        }),
        reviewer: Some(ReviewerOutcome {
            verdict: Some(WireVerdict::Approve),
            findings: vec![WireFinding {
                file: "src/lib.rs".to_owned(),
                line: Some(1),
                severity: WireSeverity::Minor,
                message: "Looks good".to_owned(),
            }],
            feedback: Some("Approved password=TEST_p06_review_secret".to_owned()),
            summary: Some("Approved".to_owned()),
            failure: None,
            session_id: Some("rev_p06".to_owned()),
            model: None,
        }),
        failure: None,
        dirty_tree: false,
        summary: Some("Completed feature".to_owned()),
        artifacts: vec![sample_artifact()],
        audit_report: None,
        orchestrator_plan: None,
    }
}

fn verify_failure_result(verify_command: &str, output: &str) -> RunTaskResult {
    RunTaskResult {
        branch_name: Some("atrium/task-verify-fail".to_owned()),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: Vec::new(),
        changed_files: vec!["src/lib.rs".to_owned()],
        diff_stat: None,
        diff_summary: None,
        verify: Some(VerifyEvidence {
            command: verify_command.to_owned(),
            exit_code: Some(1),
            timed_out: false,
            duration_ms: 10,
            output: output.to_owned(),
            output_truncated: false,
        }),
        agent: None,
        reviewer: None,
        failure: None,
        dirty_tree: false,
        summary: None,
        artifacts: Vec::new(),
        audit_report: None,
        orchestrator_plan: None,
    }
}

fn reviewer_reject_result(
    branch: &str,
    verify_command: &str,
    findings: Vec<WireFinding>,
    feedback: &str,
) -> RunTaskResult {
    let mut result = approve_result(branch, verify_command);
    result.reviewer = Some(ReviewerOutcome {
        verdict: Some(WireVerdict::Reject),
        findings,
        feedback: Some(feedback.to_owned()),
        summary: Some("Changes requested".to_owned()),
        failure: None,
        session_id: Some("rev_p06".to_owned()),
        model: None,
    });
    result
}

#[allow(clippy::too_many_arguments)]
async fn complete_run_task(
    service: &QueueService,
    hook: &dyn CommandCompletionHook,
    claimed: &ClaimedCommand,
    status: CommandCompletionStatus,
    result: Option<RunTaskResult>,
    error: Option<CommandError>,
    usage: Option<TokenUsage>,
    artifacts: Vec<WorkerArtifactRef>,
    now: OffsetDateTime,
) -> Result<CompletionOutcome, QueueError> {
    let result_value = result.map(|result| serde_json::to_value(result).expect("run result json"));
    let error_value = error.map(|error| serde_json::to_value(error).expect("error json"));
    let artifacts_value = artifacts
        .into_iter()
        .map(|artifact| serde_json::to_value(artifact).expect("artifact json"))
        .collect();
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: claimed.command.worker_id.expect("worker id"),
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: Some(claimed.command.idempotency_key.clone()),
                status,
                result: result_value,
                error: error_value,
                usage: usage.map(|usage| serde_json::to_value(usage).expect("usage json")),
                artifacts: artifacts_value,
                started_at: claimed.command.started_at.or(Some(at(1))),
                finished_at: Some(now),
                now,
            },
            hook,
        )
        .await
}

#[allow(clippy::too_many_arguments)]
async fn complete_merge_run(
    service: &QueueService,
    hook: &dyn CommandCompletionHook,
    claimed: &ClaimedCommand,
    status: CommandCompletionStatus,
    result: Option<MergeRunResult>,
    error: Option<CommandError>,
    now: OffsetDateTime,
) -> Result<CompletionOutcome, QueueError> {
    let result_value =
        result.map(|result| serde_json::to_value(result).expect("merge result json"));
    let error_value = error.map(|error| serde_json::to_value(error).expect("error json"));
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: claimed.command.worker_id.expect("worker id"),
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: Some(claimed.command.idempotency_key.clone()),
                status,
                result: result_value,
                error: error_value,
                usage: None,
                artifacts: Vec::new(),
                started_at: claimed.command.started_at.or(Some(at(3))),
                finished_at: Some(now),
                now,
            },
            hook,
        )
        .await
}

async fn column_string(pool: &PgPool, sql: &'static str, id: Uuid) -> String {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("scalar")
}

async fn assert_no_secret_anywhere(pool: &PgPool, secret: &str) {
    let events: Vec<String> = sqlx::query_scalar("SELECT payload::text FROM events")
        .fetch_all(pool)
        .await
        .expect("events");
    for row in events {
        assert!(!row.contains(secret), "event leaked secret: {row}");
    }
    let audits: Vec<String> = sqlx::query_scalar("SELECT metadata::text FROM audit_events")
        .fetch_all(pool)
        .await
        .expect("audit");
    for row in audits {
        assert!(!row.contains(secret), "audit leaked secret: {row}");
    }
    let results: Vec<String> =
        sqlx::query_scalar("SELECT result::text FROM worker_commands WHERE result IS NOT NULL")
            .fetch_all(pool)
            .await
            .expect("results");
    for row in results {
        assert!(!row.contains(secret), "stored result leaked secret: {row}");
    }
    let run_rows: Vec<String> = sqlx::query_scalar("SELECT COALESCE(verify_output, '') FROM runs")
        .fetch_all(pool)
        .await
        .expect("runs");
    for row in run_rows {
        assert!(!row.contains(secret), "run evidence leaked secret: {row}");
    }
    let feedback: Vec<String> =
        sqlx::query_scalar("SELECT COALESCE(feedback, '') FROM review_decisions")
            .fetch_all(pool)
            .await
            .expect("review feedback");
    for row in feedback {
        assert!(
            !row.contains(secret),
            "review feedback leaked secret: {row}"
        );
    }
}

struct GitFixture {
    root: PathBuf,
    repo_root: PathBuf,
    fixture_home: PathBuf,
    fixture_tmp: PathBuf,
    git_exe: PathBuf,
    git_dir: PathBuf,
    service: WorktreeService,
}

impl GitFixture {
    fn new(label: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("atrium-p206-{label}-{}", Uuid::now_v7().simple()));
        let repo_root = root.join("repos");
        let worktree_root = root.join("worktrees");
        let run_root = root.join("run");
        let fixture_home = root.join("home");
        let fixture_tmp = root.join("tmp");
        for dir in [
            &repo_root,
            &worktree_root,
            &run_root,
            &fixture_home,
            &fixture_tmp,
        ] {
            fs::create_dir_all(dir).expect("create git fixture dir");
        }
        let root = fs::canonicalize(&root).expect("canonical git fixture root");
        let repo_root = fs::canonicalize(&repo_root).expect("canonical repo root");
        let worktree_root = fs::canonicalize(&worktree_root).expect("canonical worktree root");
        let run_root = fs::canonicalize(&run_root).expect("canonical run root");
        let fixture_home = fs::canonicalize(&fixture_home).expect("canonical home");
        let fixture_tmp = fs::canonicalize(&fixture_tmp).expect("canonical tmp");
        let git_exe = find_git_executable();
        let git_dir =
            fs::canonicalize(git_exe.parent().expect("git parent")).expect("canonical git dir");
        let policy = ExecPolicy::builder()
            .allowed_root(&root)
            .run_root(&run_root)
            .path_dir(&git_dir)
            .build()
            .expect("exec policy");
        let runner = CommandRunner::with_direct_sandbox(policy);
        let service = WorktreeService::new(WorktreeConfig::new(&worktree_root, &repo_root), runner)
            .expect("worktree service");
        Self {
            root,
            repo_root,
            fixture_home,
            fixture_tmp,
            git_exe,
            git_dir,
            service,
        }
    }

    fn git_command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(&self.git_exe);
        for (key, value) in [
            ("core.autocrlf", "false"),
            ("core.safecrlf", "false"),
            ("core.fsmonitor", "false"),
            ("commit.gpgsign", "false"),
            ("gc.auto", "0"),
            ("user.name", "Atrium P206 Fixture"),
            ("user.email", "p206@atrium.invalid"),
        ] {
            command.arg("-c").arg(format!("{key}={value}"));
        }
        command.args(args);
        command.current_dir(cwd);
        command.env_clear();
        command.env("PATH", &self.git_dir);
        command.env("HOME", &self.fixture_home);
        command.env("TMPDIR", &self.fixture_tmp);
        command.env("TMP", &self.fixture_tmp);
        command.env("TEMP", &self.fixture_tmp);
        command.env("LC_ALL", "C");
        command.env("GIT_CONFIG_NOSYSTEM", "1");
        command.env("GIT_CONFIG_GLOBAL", "/dev/null");
        command.env("GIT_TERMINAL_PROMPT", "0");
        command.stdin(Stdio::null());
        command
    }

    fn git_ok(&self, cwd: &Path, args: &[&str]) -> String {
        let output = self
            .git_command(cwd, args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .expect("run fixture git");
        assert!(
            output.status.success(),
            "fixture git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn init_repo(&self, project_id: &str) -> PathBuf {
        let repo = self.repo_root.join(project_id);
        fs::create_dir_all(&repo).expect("create repo");
        self.git_ok(&repo, &["init", "-b", "dev"]);
        fs::write(repo.join("README.md"), "initial\n").expect("write readme");
        self.git_ok(&repo, &["add", "README.md"]);
        self.git_ok(&repo, &["commit", "-m", "initial commit"]);
        repo
    }

    fn head_of(&self, repo: &Path, reference: &str) -> String {
        self.git_ok(repo, &["rev-parse", &format!("{reference}^{{commit}}")])
            .trim()
            .to_owned()
    }

    fn branch_exists(&self, repo: &Path, branch: &str) -> bool {
        self.git_command(
            repo,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
        )
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
    }
}

fn find_git_executable() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(format!("git{}", std::env::consts::EXE_SUFFIX));
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("git executable not found in PATH");
}

impl Drop for GitFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[tokio::test]
async fn cancellation_waiting_for_approval_captures_new_merge() {
    let Some(db) = migrated_test_db_or_skip("cancel_approval_race").await else {
        return;
    };
    let pool = db.pool();
    let service = QueueService::new(pool.clone());
    let account = seed_account(pool, "race@example.test").await;
    let project = seed_project(
        pool,
        "race",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(pool, "race-worker").await;
    let task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Race",
        at(0),
    )
    .await;
    let claimed = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    let run = claimed.run.as_ref().unwrap().id;
    let request = atrium_server::queue::CancelTaskRequest {
        task_id: task,
        expected_revision: None,
        reason: None,
        actor: QueueActor::User(account),
        now: at(3),
    };
    // Hold the task until delivery owns the command and cancellation is queued behind it.
    let mut barrier = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE")
        .bind(task)
        .execute(barrier.as_mut())
        .await
        .unwrap();
    let hook = RunsCompletionHook::new();
    let approve = || {
        complete_run_task(
            &service,
            &hook,
            &claimed,
            CommandCompletionStatus::Succeeded,
            Some(approve_result(&format!("atrium/task-{task}"), "verify.sh")),
            None,
            Some(sample_usage()),
            vec![],
            at(2),
        )
    };
    let (completion, cancelled, ()) = tokio::join!(
        approve(),
        async {
            support::db::wait_for_lock_wait(pool, "FROM tasks", None, "completion").await;
            service.cancel_task(&request).await.unwrap()
        },
        async {
            support::db::wait_for_lock_wait(pool, "FROM worker_commands", None, "cancel").await;
            barrier.commit().await.unwrap();
        },
    );
    assert!(!completion.unwrap().replayed);
    assert_eq!(cancelled.cancelled_commands.len(), 1);
    let merge = &cancelled.cancelled_commands[0];
    assert_eq!(merge.kind, CommandKind::MergeRun);
    assert_eq!(merge.run_id, Some(run));
    assert_eq!(merge.task_id, Some(task));
    assert_eq!(merge.project_id, project);
    assert_eq!(merge.attempt, 0);
    assert!(approve().await.unwrap().replayed);
    let replay = service.cancel_task(&request).await.unwrap();
    assert!(replay.replayed && replay.cancelled_commands.is_empty());
    assert_eq!(replay.task.revision, cancelled.task.revision);
    assert_eq!(
        (replay.task.attempts_used, replay.task.infra_attempts),
        (1, 0)
    );
    let states: (String, String, String, String) = sqlx::query_as(
        "SELECT t.status, r.status, c.status, m.status FROM tasks t JOIN runs r ON r.task_id=t.id \
         JOIN worker_commands c ON c.run_id=r.id AND c.kind='run_task' \
         JOIN worker_commands m ON m.run_id=r.id AND m.kind='merge_run' WHERE m.id=$1 AND t.id=$2",
    )
    .bind(merge.id)
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        states,
        (
            "cancelled".into(),
            "cancelled".into(),
            "completed".into(),
            "cancelled".into()
        )
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn cancellation_counts_mixed_commands_without_decoding_design_as_run() {
    let Some(db) = migrated_test_db_or_skip("cancel_linked_design").await else {
        return;
    };
    let pool = db.pool();
    let service = QueueService::new(pool.clone());
    let account = seed_account(pool, "design-link@example.test").await;
    let project = seed_project(
        pool,
        "design-link",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Linked",
        at(0),
    )
    .await;
    for kind in ["design.generate", "design.render"] {
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, kind, idempotency_key) \
                     VALUES ($1,$2,$3,$4,$4)",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .bind(kind)
        .execute(pool)
        .await
        .unwrap();
    }
    let cancelled = service
        .cancel_task(&atrium_server::queue::CancelTaskRequest {
            task_id: task,
            expected_revision: None,
            reason: None,
            actor: QueueActor::User(account),
            now: at(2),
        })
        .await
        .unwrap();
    assert_eq!(cancelled.cancelled_commands.len(), 1);
    assert_eq!(cancelled.cancelled_command_count, 3);
    assert_eq!(cancelled.cancelled_commands[0].kind, CommandKind::RunTask);
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id=$1 AND kind LIKE 'design.%' \
         AND status='cancelled'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(count, 2);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn stale_merge_after_cancellation_cannot_be_claimed() {
    let Some(db) = migrated_test_db_or_skip("cancel_stale_merge").await else {
        return;
    };
    let pool = db.pool();
    let service = QueueService::new(pool.clone());
    let account = seed_account(pool, "stale@example.test").await;
    let project = seed_project(
        pool,
        "stale",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(pool, "stale-worker").await;
    let task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Stale",
        at(0),
    )
    .await;
    let claimed = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    let run = claimed.run.unwrap().id;
    service
        .cancel_task(&atrium_server::queue::CancelTaskRequest {
            task_id: task,
            expected_revision: None,
            reason: None,
            actor: QueueActor::User(account),
            now: at(2),
        })
        .await
        .unwrap();
    // Simulate a stranded queued command from a pre-fix cancellation.
    let id = new_id();
    sqlx::query("INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, status, idempotency_key, payload) \
                 VALUES ($1,$2,$3,$4,'merge_run','queued','stale','{}')")
        .bind(id).bind(project).bind(task).bind(run).execute(pool).await.unwrap();
    assert!(
        service
            .claim_next(&ClaimContext {
                worker_id: worker,
                allowed_project_ids: vec![project],
                supported_kinds: vec![CommandKind::MergeRun],
                available_slots: 1,
                now: at(3),
            })
            .await
            .unwrap()
            .is_none()
    );
    let state: (String, i32, Option<Uuid>) =
        sqlx::query_as("SELECT status, attempt, lease_id FROM worker_commands WHERE id=$1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(state, ("cancelled".into(), 0, None));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn full_autonomy_success_merge_evidence_and_replay_idempotency() {
    let Some(db) =
        migrated_test_db_or_skip("p206_full_autonomy_success_merge_evidence_and_replay").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-success@example.test").await;
    let project = seed_project(
        &pool,
        "p206-success",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-success-worker").await;
    let task_id = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Build feature",
        at(0),
    )
    .await;
    let claimed = claim_next(
        &service,
        worker,
        project,
        at(1),
        &[CommandKind::RunTask, CommandKind::MergeRun],
    )
    .await;
    let run_id = claimed.run.as_ref().expect("run").id;
    let branch = format!("atrium/task-{task_id}");
    let result = approve_result(&branch, "verify.sh");
    let artifact = sample_artifact();
    let outcome = complete_run_task(
        &service,
        &hook,
        &claimed,
        CommandCompletionStatus::Succeeded,
        Some(result),
        None,
        Some(sample_usage()),
        vec![artifact],
        at(2),
    )
    .await
    .expect("complete run_task");
    assert!(!outcome.replayed);

    // Task waits in Review; run stays Running for the policy-authorized merge phase.
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task_id).await,
        "review"
    );
    let task_row = sqlx::query("SELECT attempts_used, branch_name FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .expect("task row");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 1);
    assert_eq!(
        task_row.get::<Option<String>, _>("branch_name").as_deref(),
        Some(branch.as_str())
    );
    let run_row = sqlx::query(
        "SELECT status, branch_name, base_branch, base_commit, head_commit, verify_command, \
         verify_exit_code, verify_output, tokens_in, tokens_out, \
         cost_usd::double precision AS cost_usd, merge_commit \
         FROM runs WHERE id = $1",
    )
    .bind(run_id)
    .fetch_one(&pool)
    .await
    .expect("run row");
    assert_eq!(run_row.get::<String, _>("status"), "running");
    assert_eq!(
        run_row.get::<Option<String>, _>("branch_name").as_deref(),
        Some(branch.as_str())
    );
    assert_eq!(
        run_row.get::<Option<String>, _>("base_branch").as_deref(),
        Some("dev")
    );
    assert_eq!(
        run_row.get::<Option<String>, _>("base_commit").as_deref(),
        Some("base111")
    );
    assert_eq!(
        run_row.get::<Option<String>, _>("head_commit").as_deref(),
        Some("head222")
    );
    assert_eq!(
        run_row
            .get::<Option<String>, _>("verify_command")
            .as_deref(),
        Some("verify.sh")
    );
    assert_eq!(run_row.get::<Option<i32>, _>("verify_exit_code"), Some(0));
    let verify_output = run_row
        .get::<Option<String>, _>("verify_output")
        .expect("verify output");
    assert!(verify_output.contains("all tests passed"));
    assert!(verify_output.contains("[REDACTED]"));
    assert!(!verify_output.contains("TEST_p06_verify_secret"));
    assert_eq!(run_row.get::<Option<i64>, _>("tokens_in"), Some(10));
    assert_eq!(run_row.get::<Option<i64>, _>("tokens_out"), Some(5));
    let cost = run_row.get::<Option<f64>, _>("cost_usd").expect("cost");
    assert!((cost - 0.25).abs() < 0.000001, "cost {cost}");
    assert!(run_row.get::<Option<String>, _>("merge_commit").is_none());

    // Reviewer decision recorded as evidence; feedback redacted.
    let decisions: Vec<(String, String, Option<String>, Value, Value)> = sqlx::query_as(
        "SELECT source, verdict, feedback, findings, policy_snapshot FROM review_decisions \
         WHERE run_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(run_id)
    .fetch_all(&pool)
    .await
    .expect("review decisions");
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0].0, "reviewer_agent");
    assert_eq!(decisions[0].1, "approve");
    assert_eq!(
        decisions[0].2.as_deref(),
        Some("Approved password=[REDACTED]")
    );
    assert_eq!(decisions[0].3[0]["file"], "src/lib.rs");
    assert_eq!(decisions[0].4["review_policy"], "full_autonomy");
    assert_eq!(decisions[0].4["task_kind"], "implementation");

    // Exactly one queued merge_run command targeting dev, never main/force, and it must outrank
    // planner-scheduled run_task commands so autonomous merges cannot starve.
    let merge_commands: Vec<(Uuid, String, i32, Value)> = sqlx::query_as(
        "SELECT id, status, priority, payload FROM worker_commands \
         WHERE run_id = $1 AND kind = 'merge_run'",
    )
    .bind(run_id)
    .fetch_all(&pool)
    .await
    .expect("merge commands");
    assert_eq!(merge_commands.len(), 1);
    assert_eq!(merge_commands[0].1, "queued");
    assert_eq!(merge_commands[0].2, 1_000_000);
    assert_eq!(merge_commands[0].3["target_branch"], "dev");
    let merge_payload_text = merge_commands[0].3.to_string();
    assert!(!merge_payload_text.contains("main"));
    assert!(!merge_payload_text.contains("force"));

    // Evidence event persists redacted/bounded fields.
    let evidence: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'run.evidence_recorded' LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(&pool)
    .await
    .expect("evidence event");
    let evidence = evidence.expect("evidence event stored");
    assert_eq!(evidence["agent"]["session_id"], "ses_p06");
    assert_eq!(evidence["agent"]["usage"]["input_tokens"], 10);
    assert_eq!(evidence["reviewer"]["verdict"], "approve");
    assert_eq!(evidence["reviewer"]["summary"], "Approved");
    assert_eq!(evidence["dirty_tree"], false);
    assert_eq!(evidence["verify"]["exit_code"], 0);
    assert_eq!(evidence["artifacts"].as_array().unwrap().len(), 1);
    assert_eq!(evidence["commits"][0]["sha"], "head222");
    let events_merge: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.enqueued' LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(&pool)
    .await
    .expect("merge enqueued event");
    assert!(events_merge.is_some());
    let audit_actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_events WHERE project_id = $1 ORDER BY seq ASC",
    )
    .bind(project)
    .fetch_all(&pool)
    .await
    .expect("audit actions");
    for action in [
        "run.evidence_recorded",
        "review.decision_recorded",
        "review.merge_enqueued",
        "queue.command_completed",
    ] {
        assert!(
            audit_actions.iter().any(|value| value == action),
            "missing audit action {action}: {audit_actions:?}"
        );
    }
    for secret in [
        "TEST_p06_diff_secret",
        "TEST_p06_verify_secret",
        "TEST_p06_review_secret",
    ] {
        assert_no_secret_anywhere(&pool, secret).await;
    }

    // Claim and complete the merge_run command.
    let merge_claim = claim_next(
        &service,
        worker,
        project,
        at(3),
        &[CommandKind::RunTask, CommandKind::MergeRun],
    )
    .await;
    assert_eq!(merge_claim.command.kind, CommandKind::MergeRun);
    assert_eq!(merge_claim.command.run_id, Some(run_id));
    let merge_result = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(branch.clone()),
        merge_commit: Some("merge333".to_owned()),
        target_head: Some("dev444".to_owned()),
        merged: true,
        conflict: None,
        failure_reason: None,
        failure: None,
        post_merge_status: Some("merged".to_owned()),
    };
    let merge_outcome = complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Succeeded,
        Some(merge_result),
        None,
        at(4),
    )
    .await
    .expect("complete merge");
    assert!(!merge_outcome.replayed);
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task_id).await,
        "blocked"
    );
    assert_eq!(
        column_string(
            &pool,
            "SELECT needs_attention_reason FROM tasks WHERE id=$1",
            task_id
        )
        .await,
        "goal_evidence_missing"
    );
    assert_eq!(
        column_string(
            &pool,
            "SELECT build_commit FROM goal_acceptance_plans WHERE task_id=$1",
            task_id
        )
        .await,
        "merge333"
    );
    let final_run = sqlx::query("SELECT status, merge_commit, finished_at FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(&pool)
        .await
        .expect("final run");
    assert_eq!(final_run.get::<String, _>("status"), "succeeded");
    assert_eq!(
        final_run
            .get::<Option<String>, _>("merge_commit")
            .as_deref(),
        Some("merge333")
    );
    assert!(
        final_run
            .get::<Option<OffsetDateTime>, _>("finished_at")
            .is_some()
    );
    let merge_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.completed' LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(&pool)
    .await
    .expect("merge completed event");
    let merge_event = merge_event.expect("merge completed event");
    assert_eq!(merge_event["merge_commit"], "merge333");
    assert_eq!(merge_event["target_head"], "dev444");
    assert_eq!(merge_event["target_branch"], "dev");
    assert!(
        sqlx::query_scalar::<_, String>(
            "SELECT action FROM audit_events WHERE action = 'merge.completed' AND target_id = $1",
        )
        .bind(run_id)
        .fetch_optional(&pool)
        .await
        .expect("merge audit")
        .is_some()
    );

    // Duplicate submissions replay without duplicate transitions/events/audits/decisions/merges.
    let event_count: i64 = sqlx::query_scalar("SELECT count(*) FROM events")
        .fetch_one(&pool)
        .await
        .unwrap();
    let audit_count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    let replay_run = complete_run_task(
        &service,
        &hook,
        &claimed,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&branch, "verify.sh")),
        None,
        Some(sample_usage()),
        vec![sample_artifact()],
        at(2),
    )
    .await
    .expect("replay run_task");
    assert!(replay_run.replayed);
    let replay_merge = complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Succeeded,
        Some(MergeRunResult {
            target_branch: "dev".to_owned(),
            task_branch: Some(branch.clone()),
            merge_commit: Some("merge333".to_owned()),
            target_head: Some("dev444".to_owned()),
            merged: true,
            conflict: None,
            failure_reason: None,
            failure: None,
            post_merge_status: Some("merged".to_owned()),
        }),
        None,
        at(4),
    )
    .await
    .expect("replay merge");
    assert!(replay_merge.replayed);
    let event_count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM events")
        .fetch_one(&pool)
        .await
        .unwrap();
    let audit_count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(event_count_after, event_count);
    assert_eq!(audit_count_after, audit_count);
    let decisions_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE run_id = $1")
            .bind(run_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(decisions_count, 1);
    let merge_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run'",
    )
    .bind(run_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(merge_count, 1);
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task_id).await,
        "blocked"
    );
    assert_eq!(
        column_string(&pool, "SELECT status FROM runs WHERE id = $1", run_id).await,
        "succeeded"
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn protected_publication_requires_separate_review_sessions_before_local_merge() {
    let Some(db) = migrated_test_db_or_skip("p206_protected_review_session").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "session-evidence@example.test").await;
    for (index, (builder, reviewer)) in [
        (Some("same"), Some(" same ")),
        (None, Some("review")),
        (Some("build"), None),
        (Some("build"), Some("[REDACTED]")),
    ]
    .into_iter()
    .enumerate()
    {
        let slug = format!("protected-session-{index}");
        let project = seed_project(
            &pool,
            &slug,
            account,
            "full_autonomy",
            Some("verify.sh"),
            "dev",
        )
        .await;
        sqlx::query("UPDATE projects SET settings = $2 WHERE id=$1")
            .bind(project)
            .bind(
                json!({"checkout_sync":{"mode":"protected_integration","gitea":{
                    "base_url":"https://git.example.invalid","repository":"org/repo",
                    "secret_ref":"secret://atrium/test","auto_merge":false
                }}}),
            )
            .execute(&pool)
            .await
            .unwrap();
        let worker = seed_worker(&pool, &slug).await;
        let task = create_task(
            &service,
            project,
            account,
            TaskKind::Implementation,
            "Isolated review",
            at(0),
        )
        .await;
        let claim = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
        let mut result = approve_result(&format!("atrium/task-{task}"), "verify.sh");
        result.base_commit = Some("1".repeat(40));
        result.head_commit = Some("2".repeat(40));
        result.agent.as_mut().unwrap().session_id = builder.map(str::to_owned);
        result.reviewer.as_mut().unwrap().session_id = reviewer.map(str::to_owned);
        complete_run_task(
            &service,
            &hook,
            &claim,
            CommandCompletionStatus::Succeeded,
            Some(result),
            None,
            Some(sample_usage()),
            Vec::new(),
            at(2),
        )
        .await
        .unwrap();
        let state: (String, i32, bool, bool) = sqlx::query_as(
            "SELECT status,attempts_used,
               EXISTS(SELECT FROM review_decisions WHERE task_id=$1 AND verdict='approve'),
               EXISTS(SELECT FROM worker_commands WHERE task_id=$1 AND kind='merge_run')
             FROM tasks WHERE id=$1",
        )
        .bind(task)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(state, ("blocked".to_owned(), 0, false, false), "{slug}");
    }
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn human_approval_design_study_and_visual_task_wait_for_human_without_auto_merge() {
    let Some(db) = migrated_test_db_or_skip("p206_wait_for_human_no_auto_merge").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-wait@example.test").await;
    let cases = [
        ("human_approval", TaskKind::Implementation, "human-impl"),
        ("full_autonomy", TaskKind::DesignStudy, "autonomy-design"),
        ("full_autonomy", TaskKind::VisualTask, "autonomy-visual"),
    ];
    for (index, (policy, kind, slug)) in cases.iter().enumerate() {
        let offset = i64::try_from(index).unwrap() * 10;
        let project = seed_project(&pool, slug, account, policy, Some("verify.sh"), "dev").await;
        let worker = seed_worker(&pool, &format!("p206-wait-worker-{slug}")).await;
        let task_id = create_task(
            &service,
            project,
            account,
            *kind,
            &format!("Task {slug}"),
            at(offset),
        )
        .await;
        let claimed = claim_next(
            &service,
            worker,
            project,
            at(offset + 1),
            &[CommandKind::RunTask, CommandKind::MergeRun],
        )
        .await;
        let branch = format!("atrium/task-{task_id}");
        complete_run_task(
            &service,
            &hook,
            &claimed,
            CommandCompletionStatus::Succeeded,
            Some(approve_result(&branch, "verify.sh")),
            None,
            Some(sample_usage()),
            Vec::new(),
            at(offset + 2),
        )
        .await
        .expect("complete run_task");
        assert_eq!(
            column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task_id).await,
            "review",
            "case {slug} task must wait in review"
        );
        assert_eq!(
            column_string(
                &pool,
                "SELECT status FROM runs WHERE id = $1",
                claimed.run.as_ref().expect("run").id
            )
            .await,
            "waiting_for_approval",
            "case {slug} run waits for explicit human decision"
        );
        let merge_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
        )
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(merge_count, 0, "case {slug} must not auto-merge");
        let reviewer_approvals: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM review_decisions WHERE task_id = $1 \
             AND source = 'reviewer_agent' AND verdict = 'approve'",
        )
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            reviewer_approvals, 1,
            "reviewer approval stored as evidence"
        );
        let awaiting_event: Option<Value> = sqlx::query_scalar(
            "SELECT payload FROM events WHERE task_id = $1 AND type = 'run.event' \
             AND payload->>'event_type' = 'review.awaiting_human' LIMIT 1",
        )
        .bind(task_id)
        .fetch_optional(&pool)
        .await
        .expect("awaiting event");
        assert!(awaiting_event.is_some(), "case {slug} awaits human event");
    }
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn verify_failure_new_signature_retries_then_same_signature_blocks() {
    let Some(db) = migrated_test_db_or_skip("p206_verify_failure_feedback_gate").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-verify@example.test").await;
    let project = seed_project(
        &pool,
        "p206-verify",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-verify-worker").await;
    let task_id = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Verify gate",
        at(0),
    )
    .await;
    set_task_limits(&pool, task_id, 5, 5).await;
    let first = claim_next(
        &service,
        worker,
        project,
        at(1),
        &[CommandKind::RunTask, CommandKind::MergeRun],
    )
    .await;
    complete_run_task(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("verify.sh", "assertion A failed")),
        None,
        None,
        Vec::new(),
        at(2),
    )
    .await
    .expect("first verify failure");
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task_id).await,
        "ready"
    );
    let task_row = sqlx::query(
        "SELECT attempts_used, last_feedback_signature, same_signature_streak \
         FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("task row");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 1);
    let signature1 = task_row
        .get::<Option<String>, _>("last_feedback_signature")
        .expect("signature");
    assert_eq!(signature1.len(), 64);
    assert_eq!(task_row.get::<i32, _>("same_signature_streak"), 1);
    let decision1: (String, String, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT source, verdict, feedback, feedback_signature FROM review_decisions \
         WHERE run_id = $1",
    )
    .bind(first.run.as_ref().expect("run").id)
    .fetch_one(&pool)
    .await
    .expect("decision1");
    assert_eq!(decision1.0, "system");
    assert_eq!(decision1.1, "reject");
    assert_eq!(decision1.2.as_deref(), Some("assertion A failed"));
    assert_eq!(decision1.3.as_deref(), Some(signature1.as_str()));
    let first_run =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(first.run.as_ref().expect("run").id)
            .fetch_one(&pool)
            .await
            .expect("first run");
    assert_eq!(first_run.get::<String, _>("status"), "failed");
    assert_eq!(
        first_run
            .get::<Option<String>, _>("failure_class")
            .as_deref(),
        Some("task_attributable")
    );
    assert_eq!(
        first_run
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("verify_failed")
    );
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active, 1, "next run_task command enqueued");

    // Second attempt with the same verify feedback signature blocks immediately.
    let second = claim_next(
        &service,
        worker,
        project,
        at(3),
        &[CommandKind::RunTask, CommandKind::MergeRun],
    )
    .await;
    assert_eq!(second.command.kind, CommandKind::RunTask);
    complete_run_task(
        &service,
        &hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("verify.sh", "assertion A failed")),
        None,
        None,
        Vec::new(),
        at(4),
    )
    .await
    .expect("second verify failure");
    let blocked_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used, same_signature_streak \
         FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("blocked task");
    assert_eq!(blocked_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        blocked_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("same_signature")
    );
    assert_eq!(blocked_row.get::<i32, _>("attempts_used"), 2);
    assert_eq!(blocked_row.get::<i32, _>("same_signature_streak"), 2);
    let active_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active_after, 0, "blocked task has no queued command");
    let decision2_signature: Option<String> =
        sqlx::query_scalar("SELECT feedback_signature FROM review_decisions WHERE run_id = $1")
            .bind(second.run.as_ref().expect("run").id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(decision2_signature.as_deref(), Some(signature1.as_str()));
    let policy_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'review.feedback_policy' LIMIT 1",
    )
    .bind(second.run.as_ref().expect("run").id)
    .fetch_optional(&pool)
    .await
    .expect("policy event");
    let policy_event = policy_event.expect("policy event");
    assert_eq!(policy_event["reason"], "same_signature");
    assert_eq!(policy_event["action"], "split");
    assert_eq!(policy_event["next_status"], "blocked");
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn progressing_feedback_retries_attempts_exhausted_multiple_blockers_and_distinct_limit() {
    let Some(db) = migrated_test_db_or_skip("p206_feedback_limits_and_exhaustion").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let account = seed_account(&pool, "p206-limits@example.test").await;
    let project = seed_project(
        &pool,
        "p206-limits",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-limits-worker").await;
    let hook = RunsCompletionHook::new();

    // Progressing new signature stays Ready; repeated signature code path covered elsewhere.
    let advancing_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Advancing feedback",
        at(0),
    )
    .await;
    set_task_limits(&pool, advancing_task, 5, 5).await;
    let advance1 = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &advance1,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("verify.sh", "failure output A")),
        None,
        None,
        Vec::new(),
        at(2),
    )
    .await
    .expect("advance failure A");
    assert_eq!(
        column_string(
            &pool,
            "SELECT status FROM tasks WHERE id = $1",
            advancing_task
        )
        .await,
        "ready"
    );
    let advance2 = claim_next(&service, worker, project, at(3), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &advance2,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("verify.sh", "failure output B")),
        None,
        None,
        Vec::new(),
        at(4),
    )
    .await
    .expect("advance failure B");
    let advance_row = sqlx::query(
        "SELECT status, attempts_used, same_signature_streak, last_feedback_signature \
         FROM tasks WHERE id = $1",
    )
    .bind(advancing_task)
    .fetch_one(&pool)
    .await
    .expect("advance task");
    assert_eq!(advance_row.get::<String, _>("status"), "ready");
    assert_eq!(advance_row.get::<i32, _>("attempts_used"), 2);
    assert_eq!(advance_row.get::<i32, _>("same_signature_streak"), 1);
    assert!(
        advance_row
            .get::<Option<String>, _>("last_feedback_signature")
            .is_some()
    );
    let next_active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued'",
    )
    .bind(advancing_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(next_active, 1);
    sqlx::query(
        "UPDATE worker_commands SET status = 'cancelled' WHERE task_id = $1 AND status = 'queued'",
    )
    .bind(advancing_task)
    .execute(&pool)
    .await
    .expect("cancel unused queued command");

    // Agent attempts exhausted on a new signature blocks with agent_budget.
    let exhausted_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Exhausted attempts",
        at(5),
    )
    .await;
    set_task_limits(&pool, exhausted_task, 1, 5).await;
    let exhausted_claim =
        claim_next(&service, worker, project, at(6), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &exhausted_claim,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("verify.sh", "fatal failure C")),
        None,
        None,
        Vec::new(),
        at(7),
    )
    .await
    .expect("exhausted failure");
    let exhausted_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(exhausted_task)
    .fetch_one(&pool)
    .await
    .expect("exhausted task");
    assert_eq!(exhausted_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        exhausted_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("agent_budget")
    );
    assert_eq!(exhausted_row.get::<i32, _>("attempts_used"), 1);
    let exhausted_active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(exhausted_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(exhausted_active, 0);

    // Multiple independent blocker findings split/block immediately.
    let blockers_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Multiple blockers",
        at(8),
    )
    .await;
    set_task_limits(&pool, blockers_task, 5, 5).await;
    let blockers_claim =
        claim_next(&service, worker, project, at(9), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &blockers_claim,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &format!("atrium/task-{blockers_task}"),
            "verify.sh",
            vec![
                WireFinding {
                    file: "src/a.rs".to_owned(),
                    line: Some(1),
                    severity: WireSeverity::Blocker,
                    message: "blocker one".to_owned(),
                },
                WireFinding {
                    file: "src/b.rs".to_owned(),
                    line: None,
                    severity: WireSeverity::Blocker,
                    message: "blocker two".to_owned(),
                },
            ],
            "fix both blockers",
        )),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(10),
    )
    .await
    .expect("multiple blockers");
    let blockers_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(blockers_task)
    .fetch_one(&pool)
    .await
    .expect("blockers task");
    assert_eq!(blockers_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        blockers_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("multiple_blockers")
    );
    assert_eq!(blockers_row.get::<i32, _>("attempts_used"), 1);
    let blockers_decision: (String, String, Value) =
        sqlx::query_as("SELECT source, verdict, findings FROM review_decisions WHERE task_id = $1")
            .bind(blockers_task)
            .fetch_one(&pool)
            .await
            .expect("blockers decision");
    assert_eq!(blockers_decision.0, "reviewer_agent");
    assert_eq!(blockers_decision.1, "reject");
    assert_eq!(blockers_decision.2.as_array().unwrap().len(), 2);

    // Distinct-signature limit blocks after the configured number of distinct signatures.
    let distinct_hook = RunsCompletionHook::new().with_review_limits(ReviewFeedbackLimits {
        same_signature_limit: 10,
        max_distinct_attempts: 2,
        multiple_blocker_limit: 2,
    });
    let distinct_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Distinct signatures",
        at(11),
    )
    .await;
    set_task_limits(&pool, distinct_task, 10, 5).await;
    for (index, output) in ["distinct A", "distinct B", "distinct C"]
        .iter()
        .enumerate()
    {
        let offset = 12 + i64::try_from(index).unwrap() * 2;
        let claimed = claim_next(
            &service,
            worker,
            project,
            at(offset),
            &[CommandKind::RunTask],
        )
        .await;
        complete_run_task(
            &service,
            &distinct_hook,
            &claimed,
            CommandCompletionStatus::Succeeded,
            Some(verify_failure_result("verify.sh", output)),
            None,
            None,
            Vec::new(),
            at(offset + 1),
        )
        .await
        .expect("distinct failure");
    }
    let distinct_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(distinct_task)
    .fetch_one(&pool)
    .await
    .expect("distinct task");
    assert_eq!(distinct_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        distinct_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("distinct_signature_limit")
    );
    assert_eq!(distinct_row.get::<i32, _>("attempts_used"), 3);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn reviewer_rejection_new_signature_retries_then_same_signature_blocks() {
    let Some(db) = migrated_test_db_or_skip("p206_reviewer_reject_feedback_gate").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-reviewer@example.test").await;
    let project = seed_project(
        &pool,
        "p206-reviewer",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-reviewer-worker").await;
    let task_id = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Reviewer rejection",
        at(0),
    )
    .await;
    set_task_limits(&pool, task_id, 5, 5).await;
    let branch = format!("atrium/task-{task_id}");
    let findings = vec![WireFinding {
        file: "src/lib.rs".to_owned(),
        line: Some(12),
        severity: WireSeverity::Major,
        message: "missing error handling".to_owned(),
    }];
    let first = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &branch,
            "verify.sh",
            findings.clone(),
            "Please add error handling",
        )),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .expect("first rejection");
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task_id).await,
        "ready"
    );
    let first_run = first.run.as_ref().expect("run");
    assert_eq!(
        column_string(&pool, "SELECT status FROM runs WHERE id = $1", first_run.id).await,
        "failed"
    );
    let decision: (String, String, Option<String>, Value) = sqlx::query_as(
        "SELECT source, verdict, feedback, findings FROM review_decisions WHERE run_id = $1",
    )
    .bind(first_run.id)
    .fetch_one(&pool)
    .await
    .expect("decision");
    assert_eq!(decision.0, "reviewer_agent");
    assert_eq!(decision.1, "reject");
    assert_eq!(decision.2.as_deref(), Some("Please add error handling"));
    assert_eq!(decision.3[0]["severity"], "major");
    let second = claim_next(&service, worker, project, at(3), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &branch,
            "verify.sh",
            findings,
            "Please add error handling",
        )),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(4),
    )
    .await
    .expect("second rejection");
    let row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("blocked");
    assert_eq!(row.get::<String, _>("status"), "blocked");
    assert_eq!(
        row.get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("same_signature")
    );
    assert_eq!(row.get::<i32, _>("attempts_used"), 2);
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active, 0);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn unsolicited_diagnosis_cannot_stop_a_retry_and_pre_upgrade_findings_are_read_only() {
    let Some(db) = migrated_test_db_or_skip("p206_diagnosis_scope").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let account = seed_account(&pool, "p206-advice@example.test").await;
    let project = seed_project(
        &pool,
        "p206-advice",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-advice-worker").await;
    let task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Retry",
        at(0),
    )
    .await;
    let first = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    let mut result = reviewer_reject_result(
        &format!("atrium/task-{task}"),
        "verify.sh",
        vec![WireFinding {
            file: "src/lib.rs".into(),
            line: Some(11),
            severity: WireSeverity::Major,
            message: "Add a boundary test. password=TEST_p06_handoff_secret".into(),
        }],
        "Fix the boundary.",
    );
    result.failure = Some(RunTaskFailure {
        reason: atrium_contracts::domain::FailureReason::ReviewRejected,
        classification: ProtocolFailureClass::Task,
        message: "Review rejected.".into(),
        diagnostics: serde_json::Map::from_iter([(
            "review_diagnosis".into(),
            json!({"action":"external_dependency", "guidance":"Unsolicited advice."}),
        )]),
        retryable: false,
    });
    complete_run_task(
        &service,
        &RunsCompletionHook::new(),
        &first,
        CommandCompletionStatus::Failed,
        Some(result),
        Some(CommandError {
            code: "review_rejected".into(),
            classification: ProtocolFailureClass::Task,
            message: "Review rejected.".into(),
            details: serde_json::Map::new(),
            retryable: false,
        }),
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .unwrap();
    let saved: (String, String, bool) = sqlx::query_as(
        "SELECT t.status,d.source,d.policy_snapshot ? 'review_diagnosis'
         FROM tasks t JOIN review_decisions d ON d.task_id=t.id WHERE t.id=$1",
    )
    .bind(task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(saved, ("ready".into(), "reviewer_agent".into(), false));

    // Reproduce the 0.1.4 storage shape in this isolated DB. Keep the actual
    // delivered result, run, task and queue from the completion above.
    sqlx::query(
        "UPDATE review_decisions SET source='system', findings='[]',
        policy_snapshot='{\"decision\":\"system_failure\",\"failure_reason\":\"review_rejected\"}'
        WHERE task_id=$1",
    )
    .bind(task)
    .execute(&pool)
    .await
    .unwrap();
    let context = atrium_server::runs::load_task_feedback_for_run(&pool, task, None)
        .await
        .unwrap()
        .unwrap();
    let text = context.previous_feedback.unwrap();
    assert!(text.contains("[major] src/lib.rs:11: Add a boundary test."));
    assert!(!text.contains("TEST_p06_handoff_secret") && !text.contains("Unsolicited"));
    let stored: (String, Value) =
        sqlx::query_as("SELECT source,findings FROM review_decisions WHERE task_id=$1")
            .bind(task)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, ("system".into(), json!([])));
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn infrastructure_failures_use_infra_budget_and_respect_core_classification() {
    let Some(db) = migrated_test_db_or_skip("p206_infrastructure_budget_and_classification").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-infra@example.test").await;
    let project = seed_project(
        &pool,
        "p206-infra",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-infra-worker").await;

    // Infrastructure error retries on the separate budget; attempts_used is refunded.
    let task_id = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "OpenCode offline",
        at(0),
    )
    .await;
    set_task_limits(&pool, task_id, 3, 2).await;
    let first = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    let offline_error = CommandError {
        code: "opencode_offline".to_owned(),
        classification: ProtocolFailureClass::Infrastructure,
        retryable: true,
        message: "OpenCode unavailable atr_pat_TEST_p06_infra_secret".to_owned(),
        details: serde_json::Map::new(),
    };
    complete_run_task(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Failed,
        None,
        Some(offline_error.clone()),
        None,
        Vec::new(),
        at(2),
    )
    .await
    .expect("infra failure one");
    let row = sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .expect("task");
    assert_eq!(row.get::<String, _>("status"), "ready");
    assert_eq!(
        row.get::<i32, _>("attempts_used"),
        0,
        "agent attempt refunded"
    );
    assert_eq!(row.get::<i32, _>("infra_attempts"), 1);
    let run1 = first.run.as_ref().expect("run");
    let run_row =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(run1.id)
            .fetch_one(&pool)
            .await
            .expect("run1");
    assert_eq!(run_row.get::<String, _>("status"), "failed");
    assert_eq!(
        run_row.get::<Option<String>, _>("failure_class").as_deref(),
        Some("infrastructure")
    );
    assert_eq!(
        run_row
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("opencode_offline")
    );
    let decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(task_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        decisions, 0,
        "infrastructure failures bypass review feedback"
    );
    assert_no_secret_anywhere(&pool, "TEST_p06_infra_secret").await;
    let queued_again: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued'",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(queued_again, 1);

    let second = claim_next(&service, worker, project, at(3), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &second,
        CommandCompletionStatus::Failed,
        None,
        Some(CommandError {
            code: "timeout".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: true,
            message: "Agent timed out".to_owned(),
            details: serde_json::Map::new(),
        }),
        None,
        Vec::new(),
        at(4),
    )
    .await
    .expect("infra failure two");
    let exhausted = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used, infra_attempts \
         FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("exhausted");
    assert_eq!(exhausted.get::<String, _>("status"), "blocked");
    assert_eq!(
        exhausted
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("infrastructure_exhausted")
    );
    assert_eq!(exhausted.get::<i32, _>("attempts_used"), 0);
    assert_eq!(exhausted.get::<i32, _>("infra_attempts"), 2);
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active, 0);

    // MSB3026/MSB3027 verify failures classify as infrastructure via the shared core classifier.
    let msb_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "DLL lock failure",
        at(5),
    )
    .await;
    set_task_limits(&pool, msb_task, 3, 2).await;
    let msb_claim = claim_next(&service, worker, project, at(6), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &msb_claim,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "verify.sh",
            "error MSB3026: could not copy file to bin/app.dll",
        )),
        None,
        None,
        Vec::new(),
        at(7),
    )
    .await
    .expect("msb verify failure");
    let msb_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(msb_task)
            .fetch_one(&pool)
            .await
            .expect("msb task");
    assert_eq!(msb_row.get::<String, _>("status"), "ready");
    assert_eq!(msb_row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(msb_row.get::<i32, _>("infra_attempts"), 1);
    let msb_run = sqlx::query("SELECT failure_class, failure_reason FROM runs WHERE id = $1")
        .bind(msb_claim.run.as_ref().expect("run").id)
        .fetch_one(&pool)
        .await
        .expect("msb run");
    assert_eq!(
        msb_run.get::<Option<String>, _>("failure_class").as_deref(),
        Some("infrastructure")
    );
    assert_eq!(
        msb_run
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("verify_failed")
    );
    let msb_decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(msb_task)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(msb_decisions, 0);
    sqlx::query(
        "UPDATE worker_commands SET status = 'cancelled' WHERE task_id = $1 AND status = 'queued'",
    )
    .bind(msb_task)
    .execute(&pool)
    .await
    .expect("cancel msb retry command");

    // Worker proposing infrastructure for a real verify failure is reclassified as task-attributable.
    let reclass_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Worker reclassification",
        at(8),
    )
    .await;
    set_task_limits(&pool, reclass_task, 3, 2).await;
    let reclass_claim = claim_next(&service, worker, project, at(9), &[CommandKind::RunTask]).await;
    assert_eq!(reclass_claim.command.task_id, Some(reclass_task));
    complete_run_task(
        &service,
        &hook,
        &reclass_claim,
        CommandCompletionStatus::Failed,
        None,
        Some(CommandError {
            code: "verify_failed".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: true,
            message: "tests failed in checkout".to_owned(),
            details: serde_json::Map::new(),
        }),
        None,
        Vec::new(),
        at(10),
    )
    .await
    .expect("reclassification");
    let reclass_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(reclass_task)
            .fetch_one(&pool)
            .await
            .expect("reclass task");
    assert_eq!(reclass_row.get::<String, _>("status"), "ready");
    assert_eq!(reclass_row.get::<i32, _>("attempts_used"), 1);
    assert_eq!(reclass_row.get::<i32, _>("infra_attempts"), 0);
    let reclass_run = sqlx::query("SELECT failure_class, failure_reason FROM runs WHERE id = $1")
        .bind(reclass_claim.run.as_ref().expect("run").id)
        .fetch_one(&pool)
        .await
        .expect("reclass run");
    assert_eq!(
        reclass_run
            .get::<Option<String>, _>("failure_class")
            .as_deref(),
        Some("task_attributable")
    );
    assert_eq!(
        reclass_run
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("verify_failed")
    );
    let reclass_decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(reclass_task)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(reclass_decisions, 1);
    // The generic command error contains no infrastructure marker; use the actual verify output.
    for (offset, output) in [
        (
            0,
            r#"could not resize shared memory segment "/PostgreSQL.123" to 33554432 bytes: No space left on device"#,
        ),
        (
            1,
            "error: failed to write metadata: No space left on device (os error 28)",
        ),
    ] {
        let retry = claim_next(
            &service,
            worker,
            project,
            at(11 + offset * 2),
            &[CommandKind::RunTask],
        )
        .await;
        assert_eq!(retry.command.task_id, Some(reclass_task));
        let mut result = verify_failure_result("verify.sh", output);
        result.failure = Some(RunTaskFailure {
            reason: atrium_contracts::domain::FailureReason::VerifyFailed,
            classification: ProtocolFailureClass::Task,
            message: "Verify exited with 101".into(),
            diagnostics: serde_json::Map::new(),
            retryable: false,
        });
        complete_run_task(
            &service,
            &hook,
            &retry,
            CommandCompletionStatus::Failed,
            Some(result),
            Some(CommandError {
                code: "verify_failed".into(),
                classification: ProtocolFailureClass::Task,
                message: "Verify exited with 101".into(),
                details: serde_json::Map::new(),
                retryable: false,
            }),
            None,
            Vec::new(),
            at(12 + offset * 2),
        )
        .await
        .unwrap();
        let saved: (String, i32, i32, i64, String) = sqlx::query_as(
            "SELECT t.status,t.attempts_used,t.infra_attempts,
          (SELECT count(*) FROM review_decisions WHERE task_id=t.id),r.failure_class
         FROM tasks t JOIN runs r ON r.task_id=t.id WHERE r.id=$1",
        )
        .bind(retry.run.unwrap().id)
        .fetch_one(&pool)
        .await
        .unwrap();
        // Two separate infrastructure incidents exhaust this fixture's infra
        // allowance. Neither changes the one previous task-attributable failure.
        let expected = if offset == 0 { "ready" } else { "blocked" };
        assert_eq!(
            saved,
            (
                expected.into(),
                1,
                i32::try_from(offset + 1).unwrap(),
                1,
                "infrastructure".into()
            )
        );
    }
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn dirty_tree_missing_verify_config_reviewer_failure_and_malformed_result() {
    let Some(db) =
        migrated_test_db_or_skip("p206_blocks_dirty_missing_verify_reviewer_malformed").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-blocks@example.test").await;
    let worker = seed_worker(&pool, "p206-blocks-worker").await;

    // Missing project verify_command blocks without consuming the claimed attempt.
    let missing_project = seed_project(
        &pool,
        "p206-missing-verify",
        account,
        "full_autonomy",
        None,
        "dev",
    )
    .await;
    let missing_task = create_task(
        &service,
        missing_project,
        account,
        TaskKind::Implementation,
        "Missing verify config",
        at(0),
    )
    .await;
    let missing_claim = claim_next(
        &service,
        worker,
        missing_project,
        at(1),
        &[CommandKind::RunTask],
    )
    .await;
    let branch = format!("atrium/task-{missing_task}");
    complete_run_task(
        &service,
        &hook,
        &missing_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&branch, "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .expect("missing verify config result");
    let missing_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(missing_task)
    .fetch_one(&pool)
    .await
    .expect("missing task");
    assert_eq!(missing_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        missing_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("configuration_failed")
    );
    assert_eq!(
        missing_row.get::<i32, _>("attempts_used"),
        0,
        "configuration failure consumes no attempt"
    );
    let missing_run =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(missing_claim.run.as_ref().expect("run").id)
            .fetch_one(&pool)
            .await
            .expect("missing run");
    assert_eq!(missing_run.get::<String, _>("status"), "failed");
    assert_eq!(
        missing_run
            .get::<Option<String>, _>("failure_class")
            .as_deref(),
        Some("configuration")
    );
    assert_eq!(
        missing_run
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("configuration_failed")
    );
    let missing_merges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(missing_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(missing_merges, 0, "configuration failure never merges");
    let missing_approvals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM review_decisions WHERE task_id = $1 AND verdict = 'approve'",
    )
    .bind(missing_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        missing_approvals, 0,
        "no fake approval on configuration failure"
    );

    // Reviewer malformed/mutated failure blocks without fake approval or consuming an attempt.
    let project = seed_project(
        &pool,
        "p206-reviewer-config",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let reviewer_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Reviewer failure",
        at(3),
    )
    .await;
    let reviewer_claim =
        claim_next(&service, worker, project, at(4), &[CommandKind::RunTask]).await;
    let mut reviewer_failure_result =
        approve_result(&format!("atrium/task-{reviewer_task}"), "verify.sh");
    // A reviewer that mutated the worktree reports both a dirty tree and the reviewer failure;
    // the configuration failure must win and block without consuming an attempt.
    reviewer_failure_result.dirty_tree = true;
    reviewer_failure_result.reviewer = Some(ReviewerOutcome {
        verdict: Some(WireVerdict::Approve),
        findings: Vec::new(),
        feedback: Some("Approved looks fine".to_owned()),
        summary: Some("Approved".to_owned()),
        failure: Some(CommandError {
            code: "reviewer_config_failed".to_owned(),
            classification: ProtocolFailureClass::Task,
            retryable: false,
            message: "Reviewer was unavailable: This ChatGPT sign-in has expired or was revoked. Connect again."
                .to_owned(),
            details: serde_json::Map::new(),
        }),
        session_id: Some("rev_bad".to_owned()),
        model: None,
    });
    complete_run_task(
        &service,
        &hook,
        &reviewer_claim,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_failure_result),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(5),
    )
    .await
    .expect("reviewer failure result");
    let reviewer_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(reviewer_task)
    .fetch_one(&pool)
    .await
    .expect("reviewer task");
    assert_eq!(reviewer_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        reviewer_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("reviewer_config_failed")
    );
    assert_eq!(reviewer_row.get::<i32, _>("attempts_used"), 0);
    let reviewer_run =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(reviewer_claim.run.as_ref().expect("run").id)
            .fetch_one(&pool)
            .await
            .expect("reviewer run");
    assert_eq!(
        reviewer_run
            .get::<Option<String>, _>("failure_class")
            .as_deref(),
        Some("configuration")
    );
    assert_eq!(
        reviewer_run
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("reviewer_config_failed")
    );
    let reviewer_approvals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM review_decisions WHERE task_id = $1 AND verdict = 'approve'",
    )
    .bind(reviewer_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reviewer_approvals, 0);
    let reviewer_merges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(reviewer_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reviewer_merges, 0);
    let reviewer_evidence: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE task_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'run.evidence_recorded' LIMIT 1",
    )
    .bind(reviewer_task)
    .fetch_optional(&pool)
    .await
    .expect("reviewer evidence");
    let reviewer_evidence = reviewer_evidence.expect("reviewer evidence event");
    assert_eq!(
        reviewer_evidence["reviewer"]["failure"]["code"],
        "reviewer_config_failed"
    );

    // Reviewer outcome with no verdict and no failure (malformed output) also blocks safely.
    let malformed_reviewer_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Reviewer missing verdict",
        at(6),
    )
    .await;
    let malformed_reviewer_claim =
        claim_next(&service, worker, project, at(7), &[CommandKind::RunTask]).await;
    let mut missing_verdict_result = approve_result(
        &format!("atrium/task-{malformed_reviewer_task}"),
        "verify.sh",
    );
    missing_verdict_result.reviewer = Some(ReviewerOutcome {
        verdict: None,
        findings: Vec::new(),
        feedback: None,
        summary: None,
        failure: None,
        session_id: None,
        model: None,
    });
    complete_run_task(
        &service,
        &hook,
        &malformed_reviewer_claim,
        CommandCompletionStatus::Succeeded,
        Some(missing_verdict_result),
        None,
        None,
        Vec::new(),
        at(8),
    )
    .await
    .expect("missing verdict result");
    let mv_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(malformed_reviewer_task)
    .fetch_one(&pool)
    .await
    .expect("missing verdict task");
    assert_eq!(mv_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        mv_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("reviewer_config_failed")
    );
    assert_eq!(mv_row.get::<i32, _>("attempts_used"), 0);

    // Dirty tree is a task-attributable failure: consumes the attempt and returns Ready with feedback.
    let dirty_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Dirty tree",
        at(9),
    )
    .await;
    let dirty_claim = claim_next(&service, worker, project, at(10), &[CommandKind::RunTask]).await;
    let mut dirty_result = approve_result(&format!("atrium/task-{dirty_task}"), "verify.sh");
    dirty_result.dirty_tree = true;
    dirty_result.summary = Some("Untracked leftover file present".to_owned());
    complete_run_task(
        &service,
        &hook,
        &dirty_claim,
        CommandCompletionStatus::Succeeded,
        Some(dirty_result),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(11),
    )
    .await
    .expect("dirty tree result");
    let dirty_row = sqlx::query(
        "SELECT status, attempts_used, last_feedback_signature FROM tasks WHERE id = $1",
    )
    .bind(dirty_task)
    .fetch_one(&pool)
    .await
    .expect("dirty task");
    assert_eq!(dirty_row.get::<String, _>("status"), "ready");
    assert_eq!(dirty_row.get::<i32, _>("attempts_used"), 1);
    assert!(
        dirty_row
            .get::<Option<String>, _>("last_feedback_signature")
            .is_some()
    );
    let dirty_run = sqlx::query("SELECT failure_class, failure_reason FROM runs WHERE id = $1")
        .bind(dirty_claim.run.as_ref().expect("run").id)
        .fetch_one(&pool)
        .await
        .expect("dirty run");
    assert_eq!(
        dirty_run
            .get::<Option<String>, _>("failure_class")
            .as_deref(),
        Some("task_attributable")
    );
    assert_eq!(
        dirty_run
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("verify_dirty_tree")
    );
    let dirty_merges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(dirty_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(dirty_merges, 0);
    sqlx::query(
        "UPDATE worker_commands SET status = 'cancelled' WHERE task_id = $1 AND status = 'queued'",
    )
    .bind(dirty_task)
    .execute(&pool)
    .await
    .expect("cancel dirty task retry command");

    // Malformed/mismatched result payload rolls back the command result without faking state.
    let malformed_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Malformed result",
        at(12),
    )
    .await;
    let malformed_claim =
        claim_next(&service, worker, project, at(13), &[CommandKind::RunTask]).await;
    let malformed_run = malformed_claim.run.as_ref().expect("run").id;
    let bad_result = service
        .complete_command(
            &CompleteCommandRequest {
                command_id: malformed_claim.command.id,
                worker_id: worker,
                lease_id: malformed_claim.lease_id,
                lease_token: malformed_claim.lease_token.clone(),
                idempotency_key: Some(malformed_claim.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(json!({
                    "target_branch": "dev",
                    "merged": true,
                    "merge_commit": "merge999"
                })),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: malformed_claim.command.started_at,
                finished_at: Some(at(14)),
                now: at(14),
            },
            &hook,
        )
        .await;
    assert!(matches!(bad_result, Err(QueueError::Validation(_))));
    let malformed_command = sqlx::query("SELECT status, result FROM worker_commands WHERE id = $1")
        .bind(malformed_claim.command.id)
        .fetch_one(&pool)
        .await
        .expect("malformed command");
    assert_eq!(malformed_command.get::<String, _>("status"), "running");
    assert!(
        malformed_command
            .get::<Option<Value>, _>("result")
            .is_none()
    );
    assert_eq!(
        column_string(
            &pool,
            "SELECT status FROM tasks WHERE id = $1",
            malformed_task
        )
        .await,
        "running"
    );
    assert_eq!(
        column_string(
            &pool,
            "SELECT status FROM runs WHERE id = $1",
            malformed_run
        )
        .await,
        "starting"
    );
    let malformed_decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(malformed_task)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(malformed_decisions, 0);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn merge_conflict_returns_task_ready_with_guidance_within_attempt_budget() {
    let Some(db) = migrated_test_db_or_skip("p206_merge_conflict_auto_retry").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-merge-auto@example.test").await;
    let project = seed_project(
        &pool,
        "p206-merge-auto",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-merge-auto-worker").await;
    let task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Merge conflict auto retry",
        at(0),
    )
    .await;
    let run_claim = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    let branch = format!("atrium/task-{task}");
    complete_run_task(
        &service,
        &hook,
        &run_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&branch, "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .expect("run_task success");
    let merge_claim = claim_next(&service, worker, project, at(3), &[CommandKind::MergeRun]).await;
    let run_id = run_claim.run.as_ref().expect("run").id;
    let conflict_result = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(branch.clone()),
        merge_commit: None,
        target_head: Some("devhead".to_owned()),
        merged: false,
        conflict: Some(GitConflictInfo {
            paths: vec!["src/lib.rs".to_owned()],
            message: Some("CONFLICT (content): Merge conflict in src/lib.rs".to_owned()),
        }),
        failure_reason: Some("merge_conflict".to_owned()),
        failure: None,
        post_merge_status: Some("target_unchanged".to_owned()),
    };
    support::db::with_project_reader(
        &pool,
        project,
        task,
        Box::pin(complete_merge_run(
            &service,
            &hook,
            &merge_claim,
            CommandCompletionStatus::Failed,
            Some(conflict_result),
            Some(CommandError {
                code: "merge_conflict".to_owned(),
                classification: ProtocolFailureClass::Task,
                retryable: false,
                message: "Merge conflict in src/lib.rs".to_owned(),
                details: serde_json::Map::new(),
            }),
            at(4),
        )),
    )
    .await
    .expect("merge conflict auto retry");
    let task_row = sqlx::query(
        "SELECT status, needs_attention_reason, retry_guidance FROM tasks WHERE id = $1",
    )
    .bind(task)
    .fetch_one(&pool)
    .await
    .expect("task row");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert!(
        task_row
            .get::<Option<String>, _>("needs_attention_reason")
            .is_none()
    );
    let guidance = task_row
        .get::<Option<String>, _>("retry_guidance")
        .expect("retry guidance");
    assert!(guidance.contains("src/lib.rs"));
    let next_run_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued'",
    )
    .bind(task)
    .fetch_one(&pool)
    .await
    .expect("queued retry command");
    assert_eq!(next_run_commands, 1);
    let conflict_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.conflict' LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(&pool)
    .await
    .expect("conflict event");
    let conflict_event = conflict_event.expect("merge conflict event");
    assert_eq!(conflict_event["task_status"], "ready");
    assert!(conflict_event["next_command_id"].is_string());
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn merge_conflict_blocks_target_unchanged_and_merge_infra_retries() {
    let Some(db) = migrated_test_db_or_skip("p206_merge_conflict_and_infra_retry").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-merge@example.test").await;
    let project = seed_project(
        &pool,
        "p206-merge",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-merge-worker").await;

    // Helper closure-like block to prepare an approved merge_run claim.
    let first_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Merge conflict",
        at(0),
    )
    .await;
    let first_claim = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    let first_branch = format!("atrium/task-{first_task}");
    complete_run_task(
        &service,
        &hook,
        &first_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&first_branch, "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .expect("run_task success");
    let merge_claim = claim_next(&service, worker, project, at(3), &[CommandKind::MergeRun]).await;
    assert_eq!(merge_claim.command.kind, CommandKind::MergeRun);
    let first_run_id = first_claim.run.as_ref().expect("run").id;

    // Succeeded merge result without merged=true/merge_commit is rejected and rolled back.
    let invalid_success = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(first_branch.clone()),
        merge_commit: None,
        target_head: Some("devhead".to_owned()),
        merged: false,
        conflict: None,
        failure_reason: None,
        failure: None,
        post_merge_status: Some("target_unchanged".to_owned()),
    };
    let rejected = complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Succeeded,
        Some(invalid_success),
        None,
        at(4),
    )
    .await;
    assert!(matches!(rejected, Err(QueueError::Validation(_))));
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", first_task).await,
        "review"
    );
    assert_eq!(
        column_string(&pool, "SELECT status FROM runs WHERE id = $1", first_run_id).await,
        "running"
    );
    let command_after_reject =
        sqlx::query("SELECT status, result FROM worker_commands WHERE id = $1")
            .bind(merge_claim.command.id)
            .fetch_one(&pool)
            .await
            .expect("merge command");
    assert_eq!(command_after_reject.get::<String, _>("status"), "running");
    assert!(
        command_after_reject
            .get::<Option<Value>, _>("result")
            .is_none()
    );

    // With the agent attempt budget already exhausted (attempts_used=1, max_attempts=1), a merge
    // conflict blocks the task and leaves the target branch state unchanged.
    set_task_limits(&pool, first_task, 1, 5).await;
    let conflict_result = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(first_branch.clone()),
        merge_commit: None,
        target_head: Some("devhead".to_owned()),
        merged: false,
        conflict: Some(GitConflictInfo {
            paths: vec!["src/lib.rs".to_owned()],
            message: Some("CONFLICT (content): Merge conflict in src/lib.rs".to_owned()),
        }),
        failure_reason: Some("merge_conflict".to_owned()),
        failure: None,
        post_merge_status: Some("target_unchanged".to_owned()),
    };
    complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Failed,
        Some(conflict_result),
        Some(CommandError {
            code: "merge_conflict".to_owned(),
            classification: ProtocolFailureClass::Task,
            retryable: false,
            message: "Merge conflict in src/lib.rs".to_owned(),
            details: serde_json::Map::new(),
        }),
        at(5),
    )
    .await
    .expect("merge conflict");
    let blocked = sqlx::query("SELECT status, needs_attention_reason FROM tasks WHERE id = $1")
        .bind(first_task)
        .fetch_one(&pool)
        .await
        .expect("blocked task");
    assert_eq!(blocked.get::<String, _>("status"), "blocked");
    assert_eq!(
        blocked
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("merge_conflict")
    );
    let conflict_run = sqlx::query("SELECT status, merge_commit FROM runs WHERE id = $1")
        .bind(first_run_id)
        .fetch_one(&pool)
        .await
        .expect("conflict run");
    assert_eq!(conflict_run.get::<String, _>("status"), "failed");
    assert!(
        conflict_run
            .get::<Option<String>, _>("merge_commit")
            .is_none()
    );
    let conflict_merges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run'",
    )
    .bind(first_run_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(conflict_merges, 1, "conflict does not enqueue a retry");
    let conflict_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.conflict' LIMIT 1",
    )
    .bind(first_run_id)
    .fetch_optional(&pool)
    .await
    .expect("conflict event");
    let conflict_event = conflict_event.expect("merge conflict event");
    assert_eq!(conflict_event["target_unchanged"], true);
    assert_eq!(conflict_event["conflict_paths"][0], "src/lib.rs");
    let verification = column_string(
        &pool,
        "SELECT verify_output FROM runs WHERE id = $1",
        first_run_id,
    )
    .await;
    assert!(verification.starts_with("all tests passed"));
    assert!(!verification.contains("p06_verify_secret"));
    assert_eq!(
        column_string(
            &pool,
            "SELECT default_branch FROM projects WHERE id = $1",
            project
        )
        .await,
        "dev"
    );

    // Merge infrastructure failure retries on the infra budget without consuming an attempt.
    let retry_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Merge retry",
        at(6),
    )
    .await;
    set_task_limits(&pool, retry_task, 3, 2).await;
    let retry_run_claim =
        claim_next(&service, worker, project, at(7), &[CommandKind::RunTask]).await;
    let retry_branch = format!("atrium/task-{retry_task}");
    complete_run_task(
        &service,
        &hook,
        &retry_run_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&retry_branch, "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(8),
    )
    .await
    .expect("retry run_task success");
    let retry_run_id = retry_run_claim.run.as_ref().expect("run").id;
    let merge_retry_claim =
        claim_next(&service, worker, project, at(9), &[CommandKind::MergeRun]).await;
    complete_merge_run(
        &service,
        &hook,
        &merge_retry_claim,
        CommandCompletionStatus::Failed,
        None,
        Some(CommandError {
            code: "timeout".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: true,
            message: "Merge command timed out".to_owned(),
            details: serde_json::Map::new(),
        }),
        at(10),
    )
    .await
    .expect("merge infra failure");
    let retry_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(retry_task)
            .fetch_one(&pool)
            .await
            .expect("retry task");
    assert_eq!(retry_row.get::<String, _>("status"), "review");
    assert_eq!(retry_row.get::<i32, _>("attempts_used"), 1);
    assert_eq!(retry_row.get::<i32, _>("infra_attempts"), 1);
    assert_eq!(
        column_string(&pool, "SELECT status FROM runs WHERE id = $1", retry_run_id).await,
        "running"
    );
    let retry_commands: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, status, idempotency_key FROM worker_commands \
         WHERE run_id = $1 AND kind = 'merge_run' ORDER BY created_at ASC, id ASC",
    )
    .bind(retry_run_id)
    .fetch_all(&pool)
    .await
    .expect("retry commands");
    assert_eq!(retry_commands.len(), 2);
    assert_eq!(retry_commands[0].1, "failed");
    assert_eq!(retry_commands[1].1, "queued");
    assert!(retry_commands[1].2.contains(":retry:"));
    let retry_claim = claim_next(&service, worker, project, at(11), &[CommandKind::MergeRun]).await;
    assert_eq!(retry_claim.command.id, retry_commands[1].0);
    complete_merge_run(
        &service,
        &hook,
        &retry_claim,
        CommandCompletionStatus::Succeeded,
        Some(MergeRunResult {
            target_branch: "dev".to_owned(),
            task_branch: Some(retry_branch),
            merge_commit: Some("merge555".to_owned()),
            target_head: Some("dev666".to_owned()),
            merged: true,
            conflict: None,
            failure_reason: None,
            failure: None,
            post_merge_status: Some("merged".to_owned()),
        }),
        None,
        at(12),
    )
    .await
    .expect("merge retry success");
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", retry_task).await,
        "blocked"
    );
    let final_retry_run = sqlx::query("SELECT status, merge_commit FROM runs WHERE id = $1")
        .bind(retry_run_id)
        .fetch_one(&pool)
        .await
        .expect("final retry run");
    assert_eq!(final_retry_run.get::<String, _>("status"), "succeeded");
    assert_eq!(
        final_retry_run
            .get::<Option<String>, _>("merge_commit")
            .as_deref(),
        Some("merge555")
    );
    let retry_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.retry_scheduled' LIMIT 1",
    )
    .bind(retry_run_id)
    .fetch_optional(&pool)
    .await
    .expect("retry event");
    assert!(retry_event.is_some());

    // Protected default branch (main) never auto-merges; task blocks for a human.
    let protected_project = seed_project(
        &pool,
        "p206-protected",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "main",
    )
    .await;
    let protected_task = create_task(
        &service,
        protected_project,
        account,
        TaskKind::Implementation,
        "Protected target",
        at(13),
    )
    .await;
    let protected_claim = claim_next(
        &service,
        worker,
        protected_project,
        at(14),
        &[CommandKind::RunTask],
    )
    .await;
    complete_run_task(
        &service,
        &hook,
        &protected_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(
            &format!("atrium/task-{protected_task}"),
            "verify.sh",
        )),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(15),
    )
    .await
    .expect("protected target result");
    assert_eq!(
        column_string(
            &pool,
            "SELECT status FROM tasks WHERE id = $1",
            protected_task
        )
        .await,
        "blocked"
    );
    let protected_merges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(protected_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(protected_merges, 0, "main is never a merge target");
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn shared_worker_skips_a_busy_merge_without_changing_its_review() {
    let Some(db) = migrated_test_db_or_skip("p206_busy_merge").await else {
        return;
    };
    let pool = db.pool();
    let service = QueueService::new(pool.clone());
    let owner = seed_account(pool, "busy-merge@example.test").await;
    let project = seed_project(
        pool,
        "busy-merge",
        owner,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let builder = seed_worker(pool, "busy-merge-builder").await;
    let task = create_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Reviewed",
        at(0),
    )
    .await;
    let run = claim_next(&service, builder, project, at(1), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &RunsCompletionHook::new(),
        &run,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&format!("atrium/task-{task}"), "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .unwrap();
    let merge: Uuid = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE kind='merge_run' AND task_id=$1 AND status='queued'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    for (index, lock) in [
        "SELECT id FROM projects WHERE id=(SELECT project_id FROM tasks WHERE id=$1) FOR NO KEY UPDATE",
        "SELECT id FROM tasks WHERE id=$1 FOR UPDATE",
        "SELECT id FROM runs WHERE task_id=$1 FOR UPDATE",
        "SELECT project_id FROM project_loops WHERE project_id=(SELECT project_id FROM tasks WHERE id=$1) FOR UPDATE",
    ].into_iter().enumerate() {
        let label = format!("unrelated-{index}");
        let free = seed_project(pool, &label, owner, "full_autonomy", Some("verify.sh"), "dev").await;
        let other = create_task(&service, free, owner, TaskKind::Implementation, &label, at(3)).await;
        let worker = seed_worker(pool, &label).await;
        let mut writer = pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(lock)).bind(task).fetch_one(writer.as_mut()).await.unwrap();
        let claim = tokio::time::timeout(std::time::Duration::from_secs(5), service.claim_next(&ClaimContext{
            worker_id:worker,
            allowed_project_ids:vec![project, free],
            supported_kinds:vec![CommandKind::MergeRun,CommandKind::RunTask],
            available_slots:1,
            now:at(4),
        })).await.unwrap_or_else(|_| panic!("worker waited on {lock}")).unwrap()
           .unwrap_or_else(|| panic!("worker ignored available work under {lock}"));
        assert_eq!(claim.command.task_id,Some(other),"worker bypassed {lock}");
        let unchanged: bool=sqlx::query_scalar(
            "SELECT c.attempt=0 AND c.status='queued' AND c.lease_id IS NULL AND t.status='review'
               AND (SELECT count(*) FROM review_decisions WHERE run_id=c.run_id AND verdict='approve')=1
             FROM worker_commands c JOIN tasks t ON t.id=c.task_id WHERE c.id=$1"
        ).bind(merge).fetch_one(writer.as_mut()).await.unwrap();
        assert!(unchanged);
        writer.rollback().await.unwrap();
    }
    let claimed = claim_next(&service, builder, project, at(5), &[CommandKind::MergeRun]).await;
    assert_eq!(claimed.command.id, merge);
    assert_eq!(claimed.attempt, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn forbidden_queued_merge_cannot_leave_an_active_run_without_a_command() {
    let Some(db) = migrated_test_db_or_skip("p206_ineligible_merge_queue").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let owner = seed_account(&pool, "legacy-queue@example.test").await;
    let worker = seed_worker(&pool, "merge-legacy-worker").await;
    for (index, kind, lost) in [
        (0, TaskKind::Audit, false),
        (1, TaskKind::DesignStudy, false),
        (2, TaskKind::Audit, true),
        (3, TaskKind::DesignStudy, true),
    ] {
        let project = seed_project(
            &pool,
            &format!("old-merge-{index}"),
            owner,
            "full_autonomy",
            Some("verify.sh"),
            "dev",
        )
        .await;
        let start = at(index * 500);
        support::idle_heartbeat(&service, worker, start).await;
        let id = create_task(
            &service,
            project,
            owner,
            TaskKind::Implementation,
            "Reviewed work",
            start,
        )
        .await;
        let run = claim_next(
            &service,
            worker,
            project,
            start + Duration::seconds(1),
            &[CommandKind::RunTask],
        )
        .await;
        complete_run_task(
            &service,
            &RunsCompletionHook::new(),
            &run,
            CommandCompletionStatus::Succeeded,
            Some(approve_result(&format!("atrium/task-{id}"), "verify.sh")),
            None,
            Some(sample_usage()),
            Vec::new(),
            start + Duration::seconds(2),
        )
        .await
        .unwrap();
        let now = if lost {
            let merge = claim_next(
                &service,
                worker,
                project,
                start + Duration::seconds(3),
                &[CommandKind::MergeRun],
            )
            .await;
            let recovered = service
                .recover_expired(merge.lease_expires_at)
                .await
                .unwrap();
            assert!(recovered.recovered_commands[0].new_command_id.is_some());
            merge.lease_expires_at + Duration::seconds(1)
        } else {
            start + Duration::seconds(3)
        };
        // Upgrade with a pending merge or a queued replacement for an issued lease.
        sqlx::query("UPDATE tasks SET kind=$2 WHERE id=$1")
            .bind(id)
            .bind(kind.as_str())
            .execute(&pool)
            .await
            .unwrap();
        if lost {
            sqlx::query("UPDATE runs SET merge_evidence_held_at=$2 WHERE task_id=$1")
                .bind(id)
                .bind(now)
                .execute(&pool)
                .await
                .unwrap();
        }
        support::idle_heartbeat(&service, worker, now).await;
        let claimed = service
            .claim_next(&ClaimContext {
                worker_id: worker,
                allowed_project_ids: vec![project],
                supported_kinds: vec![CommandKind::MergeRun],
                available_slots: 1,
                now,
            })
            .await
            .unwrap();
        assert!(claimed.is_none());
        let safe: bool = sqlx::query_scalar(
            "SELECT t.status='blocked' AND t.needs_attention_reason=$2
               AND r.status='failed' AND r.merge_commit IS NULL AND t.attempts_used=1 AND t.infra_attempts=$3
               AND EXISTS(SELECT FROM review_decisions WHERE run_id=r.id AND verdict='approve')
               AND EXISTS(SELECT FROM worker_commands WHERE run_id=r.id AND kind='merge_run'
                   AND status='cancelled' AND claimed_at IS NULL)
               AND NOT EXISTS(SELECT FROM worker_commands WHERE run_id=r.id AND status IN ('queued','claimed','running'))
             FROM tasks t JOIN runs r ON r.task_id=t.id WHERE t.id=$1",
        ).bind(id).bind(if lost { "merge_reconciliation_required" } else { "merge_not_allowed" })
            .bind(i32::from(lost)).fetch_one(&pool).await.unwrap();
        assert!(safe, "{kind:?}, previous lease lost: {lost}");
        let final_event: bool = sqlx::query_scalar(
            "SELECT r.merge_evidence_held_at IS NULL
               AND (SELECT count(*) FROM events e WHERE e.run_id=r.id AND e.actor_type='system'
                 AND e.type='run.event' AND e.payload->>'event_type'='merge.failed'
                 AND e.payload->>'outcome'='merge_not_allowed'
                 AND e.payload->>'attention_reason'=t.needs_attention_reason
                 AND e.payload->>'failure_reason'=r.failure_reason
                 AND e.payload->>'failure_class'=r.failure_class
                 AND e.resource_revision=r.revision)=1
               AND NOT EXISTS(SELECT FROM events WHERE run_id=r.id AND payload->>'event_type'='merge.evidence_verified')
             FROM tasks t JOIN runs r ON r.task_id=t.id WHERE t.id=$1",
        ).bind(id).fetch_one(&pool).await.unwrap();
        assert!(
            final_event,
            "Missing final recovery event for {kind:?}, previous lease lost: {lost}"
        );
        let next = create_task(
            &service,
            project,
            owner,
            TaskKind::Implementation,
            "Next work",
            now,
        )
        .await;
        let available = claim_next(
            &service,
            worker,
            project,
            now + Duration::seconds(1),
            &[CommandKind::RunTask],
        )
        .await;
        assert_eq!(available.command.task_id, Some(next));
        complete_run_task(
            &service,
            &RunsCompletionHook::new(),
            &available,
            CommandCompletionStatus::Succeeded,
            Some(approve_result(&format!("atrium/task-{next}"), "verify.sh")),
            None,
            Some(sample_usage()),
            Vec::new(),
            now + Duration::seconds(2),
        )
        .await
        .unwrap();
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn expired_archived_merge_requires_reconciliation_and_leaves_other_workers_unblocked() {
    check_unavailable_merge(None).await;
}

#[tokio::test]
async fn pre_upgrade_design_and_audit_merges_lose_their_lease_without_retry() {
    for kind in [TaskKind::DesignStudy, TaskKind::Audit] {
        check_unavailable_merge(Some(kind)).await;
    }
}

async fn check_unavailable_merge(legacy_kind: Option<TaskKind>) {
    let Some(db) = migrated_test_db_or_skip("p206_unavailable_merge_recovery").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let owner = seed_account(&pool, "archived-merge@example.test").await;
    let project = seed_project(
        &pool,
        "archived-merge",
        owner,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "merge-archive-worker").await;
    let task = create_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Review",
        at(0),
    )
    .await;
    let run = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &RunsCompletionHook::new(),
        &run,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&format!("atrium/task-{task}"), "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .unwrap();
    let merge = claim_next(&service, worker, project, at(3), &[CommandKind::MergeRun]).await;
    if let Some(kind) = legacy_kind {
        // A pre-upgrade lease for a kind that can never be merged. Keep
        // the actual review, command, secret and expiry issued above.
        sqlx::query("UPDATE tasks SET kind=$2 WHERE id=$1 RETURNING id")
            .bind(task)
            .bind(kind.as_str())
            .fetch_one(&pool)
            .await
            .unwrap();
        let renewal = service
            .renew_lease(&RenewLeaseRequest {
                command_id: merge.command.id,
                worker_id: worker,
                lease_id: merge.lease_id,
                lease_token: merge.lease_token.clone(),
                extend_ms: None,
                now: at(4),
            })
            .await;
        let result = complete_merge_run(
            &service,
            &RunsCompletionHook::new(),
            &merge,
            CommandCompletionStatus::Succeeded,
            Some(MergeRunResult {
                target_branch: "dev".to_owned(),
                task_branch: Some(format!("atrium/task-{task}")),
                merge_commit: Some("merge333".to_owned()),
                target_head: Some("dev444".to_owned()),
                merged: true,
                conflict: None,
                failure_reason: None,
                failure: None,
                post_merge_status: Some("merged".to_owned()),
            }),
            None,
            at(5),
        )
        .await;
        assert!(
            matches!(renewal, Err(QueueError::LeaseLost)),
            "renewed {kind:?}"
        );
        assert!(
            matches!(result, Err(QueueError::LeaseLost)),
            "accepted {kind:?}"
        );
    } else {
        sqlx::query("UPDATE projects SET status='archived', archived_at=$2 WHERE id=$1")
            .bind(project)
            .bind(at(4))
            .execute(&pool)
            .await
            .unwrap();
    }
    let active = seed_project(
        &pool,
        "available-after-merge",
        owner,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let other = create_task(
        &service,
        active,
        owner,
        TaskKind::Implementation,
        "Next",
        at(5),
    )
    .await;
    let next = claim_next(
        &service,
        worker,
        active,
        merge.lease_expires_at + Duration::seconds(1),
        &[CommandKind::RunTask],
    )
    .await;
    assert_eq!(next.command.task_id, Some(other));
    let persisted: (String, String, i32, i32, String, String, i64) = sqlx::query_as(
        "SELECT t.status,t.needs_attention_reason,t.attempts_used,t.infra_attempts,c.status,r.status,
          (SELECT count(*) FROM worker_commands WHERE run_id=r.id AND kind='merge_run')
         FROM tasks t JOIN worker_commands c ON c.task_id=t.id JOIN runs r ON r.id=c.run_id
         WHERE c.id=$1 AND r.merge_commit IS NULL"
    ).bind(merge.command.id).fetch_one(&pool).await.unwrap();
    assert_eq!(
        persisted,
        (
            "blocked".into(),
            "merge_reconciliation_required".into(),
            1,
            1,
            "failed".into(),
            "failed".into(),
            1
        )
    );
    let outcome: String = sqlx::query_scalar(
        "SELECT payload->>'outcome' FROM events WHERE task_id=$1
           AND type='run.event' AND payload->>'event_type'='merge.failed'",
    )
    .bind(task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        outcome,
        if legacy_kind.is_some() {
            "merge_not_allowed"
        } else {
            "project_archived"
        }
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_outage_lease_expiry_late_results_and_takeover_never_duplicate_merge() {
    let Some(db) = migrated_test_db_or_skip(
        "worker_outage_lease_expiry_late_results_and_takeover_never_duplicate_merge",
    )
    .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-outage@example.test").await;
    let project = seed_project(
        &pool,
        "p206-outage",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker_a = seed_worker(&pool, "p206-outage-worker-a").await;
    let worker_b = seed_worker(&pool, "p206-outage-worker-b").await;

    // --- Implementation heartbeat outage: lease expires while the agent is running. ---
    let task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Outage takeover",
        at(0),
    )
    .await;
    let first_claim = claim_next(&service, worker_a, project, at(1), &[CommandKind::RunTask]).await;
    let first_run = first_claim.run.as_ref().expect("first run").id;
    assert_eq!(first_claim.lease_expires_at, at(121));

    // No premature recovery before the 120s lease TTL expires (check 1 ms before expiry).
    let early = service
        .recover_expired(first_claim.lease_expires_at - Duration::milliseconds(1))
        .await
        .expect("early sweep");
    assert!(
        early
            .recovered_commands
            .iter()
            .all(|command| command.command_id != first_claim.command.id)
    );

    // A late reply that arrives after the lease expiry but before any recovery sweep is
    // already rejected as lease_lost and must not mutate the command, run or task.
    let lease_expiry = first_claim.lease_expires_at;
    let pre_sweep_late = complete_run_task(
        &service,
        &hook,
        &first_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&format!("atrium/task-{task}"), "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        lease_expiry + Duration::milliseconds(250),
    )
    .await
    .expect_err("late result before recovery sweep must be lease_lost");
    assert!(matches!(pre_sweep_late, QueueError::LeaseLost));
    let first_command_before_sweep: (String, Option<Value>) =
        sqlx::query_as("SELECT status, result FROM worker_commands WHERE id = $1")
            .bind(first_claim.command.id)
            .fetch_one(&pool)
            .await
            .expect("first command before sweep");
    assert!(
        matches!(first_command_before_sweep.0.as_str(), "claimed" | "running"),
        "expired but unrecovered command must stay active: {first_command_before_sweep:?}"
    );
    assert!(first_command_before_sweep.1.is_none());
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task).await,
        "running"
    );
    assert_eq!(
        column_string(&pool, "SELECT status FROM runs WHERE id = $1", first_run).await,
        "starting"
    );

    // Simulate a sweep 750 ms after the lease expired and measure the persisted recovery
    // delay from the recorded lease expiry to the recorded completion time, not from a
    // hard-coded "now" value. Recovery must be prompt (well under the 30s sweep budget).
    let recovery_sweep_at = lease_expiry + Duration::milliseconds(750);
    let sweep_started = std::time::Instant::now();
    let recovered = service
        .recover_expired(recovery_sweep_at)
        .await
        .expect("recover first lease");
    let sweep_elapsed_ms = u64::try_from(sweep_started.elapsed().as_millis()).unwrap_or(u64::MAX);
    assert!(
        sweep_elapsed_ms <= 30_000,
        "lease recovery sweep took {sweep_elapsed_ms} ms"
    );
    let (recorded_lease_expiry, recorded_finished_at): (
        Option<OffsetDateTime>,
        Option<OffsetDateTime>,
    ) = sqlx::query_as("SELECT lease_expires_at, finished_at FROM worker_commands WHERE id = $1")
        .bind(first_claim.command.id)
        .fetch_one(&pool)
        .await
        .expect("first command timing row");
    let recorded_lease_expiry = recorded_lease_expiry.expect("lease expiry recorded");
    let recorded_finished_at = recorded_finished_at.expect("recovery time recorded");
    let measured_recovery_delay_ms =
        (recorded_finished_at - recorded_lease_expiry).whole_milliseconds();
    assert_eq!(recorded_lease_expiry, lease_expiry);
    assert_eq!(measured_recovery_delay_ms, 750);
    assert!(measured_recovery_delay_ms <= 30_000);
    eprintln!(
        "measured run_task lease recovery: sweep_elapsed_ms={sweep_elapsed_ms}, persisted_recovery_delay_ms={measured_recovery_delay_ms}"
    );
    let recovered_command = recovered
        .recovered_commands
        .iter()
        .find(|command| command.command_id == first_claim.command.id)
        .expect("first command recovered once");
    assert_eq!(
        recovered_command.failure_reason,
        atrium_core::FailureReason::LeaseExpired
    );
    assert_eq!(recovered_command.run_id, Some(first_run));
    assert_eq!(
        recovered_command.task_status,
        Some(atrium_core::TaskStatus::Ready)
    );
    assert_eq!(
        recovered_command.run_status,
        Some(atrium_core::RunStatus::Failed)
    );
    let replacement_run_task = recovered_command
        .new_command_id
        .expect("replacement run_task command");

    let first_run_row =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(first_run)
            .fetch_one(&pool)
            .await
            .expect("first run row");
    assert_eq!(first_run_row.get::<String, _>("status"), "failed");
    assert_eq!(
        first_run_row
            .get::<Option<String>, _>("failure_class")
            .as_deref(),
        Some("infrastructure")
    );
    assert_eq!(
        first_run_row
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("lease_expired")
    );
    let task_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(&pool)
            .await
            .expect("task row after outage");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(task_row.get::<i32, _>("infra_attempts"), 1);
    let failure_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'run.infrastructure_failure' LIMIT 1",
    )
    .bind(first_run)
    .fetch_optional(&pool)
    .await
    .expect("infrastructure failure event");
    let failure_event = failure_event.expect("infrastructure failure event");
    assert_eq!(failure_event["failure_reason"], "lease_expired");
    assert_eq!(failure_event["failure_class"], "infrastructure");
    assert_eq!(failure_event["outcome"], "auto_takeover");
    assert_eq!(failure_event["recovery_delay_ms"], json!(750));
    let lease_expires_at_ms = failure_event["lease_expires_at_ms"]
        .as_i64()
        .expect("lease expiry measurement persisted");
    let recovered_at_ms = failure_event["recovered_at_ms"]
        .as_i64()
        .expect("recovery time persisted");
    assert_eq!(recovered_at_ms - lease_expires_at_ms, 750);
    assert!(failure_event["next_step"].as_str().is_some());

    // Late reply from the old owner after expiry is rejected as lease_lost and changes nothing.
    let late_first = complete_run_task(
        &service,
        &hook,
        &first_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&format!("atrium/task-{task}"), "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(122),
    )
    .await
    .expect_err("late result must be lease_lost");
    assert!(matches!(late_first, QueueError::LeaseLost));
    let late_renew = service
        .renew_lease(&RenewLeaseRequest {
            command_id: first_claim.command.id,
            worker_id: worker_a,
            lease_id: first_claim.lease_id,
            lease_token: first_claim.lease_token.clone(),
            extend_ms: Some(30_000),
            now: at(122),
        })
        .await
        .expect_err("old owner cannot renew after expiry");
    assert!(matches!(late_renew, QueueError::LeaseLost));
    let late_events = service
        .append_worker_events(&AppendWorkerEventsRequest {
            command_id: first_claim.command.id,
            worker_id: worker_a,
            lease_id: first_claim.lease_id,
            lease_token: first_claim.lease_token.clone(),
            events: vec![WorkerEventInput {
                worker_seq: 1,
                event_type: "run.log".to_owned(),
                occurred_at: at(122),
                payload: json!({ "message": "late progress" }),
            }],
            now: at(122),
        })
        .await
        .expect_err("old owner cannot append events after expiry");
    assert!(matches!(late_events, QueueError::LeaseLost));

    // New worker takes over the requeued command; it is the single valid owner.
    let takeover_claim = claim_next(
        &service,
        worker_b,
        project,
        at(122),
        &[CommandKind::RunTask],
    )
    .await;
    assert_eq!(takeover_claim.command.id, replacement_run_task);
    let takeover_run = takeover_claim.run.as_ref().expect("takeover run").clone();
    assert_eq!(takeover_run.attempt_number, 2);
    assert_eq!(takeover_run.worker_id, Some(worker_b));
    let takeover_renew = service
        .renew_lease(&RenewLeaseRequest {
            command_id: takeover_claim.command.id,
            worker_id: worker_b,
            lease_id: takeover_claim.lease_id,
            lease_token: takeover_claim.lease_token.clone(),
            extend_ms: Some(30_000),
            now: at(123),
        })
        .await
        .expect("valid owner renews lease");
    assert!(takeover_renew.expires_at > at(123));
    let task_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(&pool)
            .await
            .expect("task row after takeover");
    assert_eq!(task_row.get::<String, _>("status"), "running");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 1);
    assert_eq!(task_row.get::<i32, _>("infra_attempts"), 1);
    let active_run_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task)
    .fetch_one(&pool)
    .await
    .expect("active run commands");
    assert_eq!(active_run_commands, 1);
    let late_after_takeover = complete_run_task(
        &service,
        &hook,
        &first_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&format!("atrium/task-{task}"), "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(124),
    )
    .await
    .expect_err("old owner stays rejected after takeover");
    assert!(matches!(late_after_takeover, QueueError::LeaseLost));

    // The takeover run completes once and enqueues exactly one queued merge command.
    let takeover_result = approve_result(&format!("atrium/task-{task}"), "verify.sh");
    complete_run_task(
        &service,
        &hook,
        &takeover_claim,
        CommandCompletionStatus::Succeeded,
        Some(takeover_result.clone()),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(130),
    )
    .await
    .expect("takeover run completes");
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task).await,
        "review"
    );
    assert_eq!(
        column_string(
            &pool,
            "SELECT status FROM runs WHERE id = $1",
            takeover_run.id
        )
        .await,
        "running"
    );
    let queued_merges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run' \
         AND status = 'queued'",
    )
    .bind(takeover_run.id)
    .fetch_one(&pool)
    .await
    .expect("queued merge count");
    assert_eq!(queued_merges, 1);

    // Completion is idempotent for the valid owner: an identical replay returns the stored
    // outcome without new events/audits/commands, and a conflicting resend is rejected.
    let events_before_completion_replay: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("events before completion replay");
    let audits_before_completion_replay: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("audits before completion replay");
    let completion_replay = complete_run_task(
        &service,
        &hook,
        &takeover_claim,
        CommandCompletionStatus::Succeeded,
        Some(takeover_result.clone()),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(130),
    )
    .await
    .expect("identical takeover completion replay");
    assert!(completion_replay.replayed);
    assert_eq!(completion_replay.status, CommandCompletionStatus::Succeeded);
    assert_eq!(completion_replay.run_id, Some(takeover_run.id));
    let conflicting_completion = complete_run_task(
        &service,
        &hook,
        &takeover_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(
            &format!("atrium/task-{task}-conflict"),
            "verify.sh",
        )),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(131),
    )
    .await
    .expect_err("conflicting terminal completion must be rejected");
    assert!(matches!(conflicting_completion, QueueError::Conflict(_)));
    let events_after_completion_conflict: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("events after completion conflict");
    let audits_after_completion_conflict: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("audits after completion conflict");
    assert_eq!(
        events_after_completion_conflict,
        events_before_completion_replay
    );
    assert_eq!(
        audits_after_completion_conflict,
        audits_before_completion_replay
    );
    let queued_merges_after_replay: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run' \
         AND status = 'queued'",
    )
    .bind(takeover_run.id)
    .fetch_one(&pool)
    .await
    .expect("queued merge count after replay");
    assert_eq!(queued_merges_after_replay, 1);

    // --- Result handoff outage during merge: lease expires, late merge result is ignored. ---
    let merge_claim = claim_next(
        &service,
        worker_a,
        project,
        at(131),
        &[CommandKind::MergeRun],
    )
    .await;
    assert_eq!(merge_claim.command.kind, CommandKind::MergeRun);
    assert_eq!(merge_claim.command.run_id, Some(takeover_run.id));
    assert_eq!(merge_claim.lease_expires_at, at(251));
    let early_merge = service
        .recover_expired(merge_claim.lease_expires_at - Duration::milliseconds(1))
        .await
        .expect("early merge sweep");
    assert!(
        early_merge
            .recovered_commands
            .iter()
            .all(|command| command.command_id != merge_claim.command.id)
    );
    let merge_lease_expiry = merge_claim.lease_expires_at;
    // A late merge result from the old owner that arrives after expiry but before the
    // recovery sweep is rejected without recording a merge or mutating task/run state.
    let late_merge_before_sweep = complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Succeeded,
        Some(MergeRunResult {
            target_branch: "dev".to_owned(),
            task_branch: Some(format!("atrium/task-{task}")),
            merge_commit: Some("merge-before-sweep".to_owned()),
            target_head: Some("devhead999".to_owned()),
            merged: true,
            conflict: None,
            failure_reason: None,
            failure: None,
            post_merge_status: Some("merged".to_owned()),
        }),
        None,
        merge_lease_expiry + Duration::milliseconds(250),
    )
    .await
    .expect_err("late merge result before recovery sweep must be rejected");
    assert!(matches!(late_merge_before_sweep, QueueError::LeaseLost));
    let merge_command_before_sweep: (String, Option<Value>) =
        sqlx::query_as("SELECT status, result FROM worker_commands WHERE id = $1")
            .bind(merge_claim.command.id)
            .fetch_one(&pool)
            .await
            .expect("merge command before sweep");
    assert!(
        matches!(merge_command_before_sweep.0.as_str(), "claimed" | "running"),
        "expired but unrecovered merge command must stay active: {merge_command_before_sweep:?}"
    );
    assert!(merge_command_before_sweep.1.is_none());
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task).await,
        "review"
    );
    assert_eq!(
        column_string(
            &pool,
            "SELECT status FROM runs WHERE id = $1",
            takeover_run.id
        )
        .await,
        "running"
    );
    let merge_commit_before_sweep: Option<String> =
        sqlx::query_scalar("SELECT merge_commit FROM runs WHERE id = $1")
            .bind(takeover_run.id)
            .fetch_one(&pool)
            .await
            .expect("merge commit before sweep");
    assert!(merge_commit_before_sweep.is_none());

    let merge_recovery_sweep_at = merge_lease_expiry + Duration::milliseconds(750);
    let merge_sweep_started = std::time::Instant::now();
    let recovered_merge = service
        .recover_expired(merge_recovery_sweep_at)
        .await
        .expect("recover merge lease");
    let merge_sweep_elapsed_ms =
        u64::try_from(merge_sweep_started.elapsed().as_millis()).unwrap_or(u64::MAX);
    assert!(
        merge_sweep_elapsed_ms <= 30_000,
        "merge lease recovery sweep took {merge_sweep_elapsed_ms} ms"
    );
    let (merge_recorded_expiry, merge_recorded_finished_at): (
        Option<OffsetDateTime>,
        Option<OffsetDateTime>,
    ) = sqlx::query_as("SELECT lease_expires_at, finished_at FROM worker_commands WHERE id = $1")
        .bind(merge_claim.command.id)
        .fetch_one(&pool)
        .await
        .expect("merge command timing row");
    let merge_recorded_expiry = merge_recorded_expiry.expect("merge lease expiry recorded");
    let merge_recorded_finished_at =
        merge_recorded_finished_at.expect("merge recovery time recorded");
    let merge_recovery_delay_ms =
        (merge_recorded_finished_at - merge_recorded_expiry).whole_milliseconds();
    assert_eq!(merge_recorded_expiry, merge_lease_expiry);
    assert_eq!(merge_recovery_delay_ms, 750);
    assert!(merge_recovery_delay_ms <= 30_000);
    eprintln!(
        "measured merge lease recovery: sweep_elapsed_ms={merge_sweep_elapsed_ms}, persisted_recovery_delay_ms={merge_recovery_delay_ms}"
    );
    let recovered_merge_command = recovered_merge
        .recovered_commands
        .iter()
        .find(|command| command.command_id == merge_claim.command.id)
        .expect("merge command recovered once");
    assert_eq!(
        recovered_merge_command.failure_reason,
        atrium_core::FailureReason::LeaseExpired
    );
    assert_eq!(recovered_merge_command.run_id, Some(takeover_run.id));
    assert_eq!(
        recovered_merge_command.task_status,
        Some(atrium_core::TaskStatus::Review)
    );
    assert_eq!(
        recovered_merge_command.run_status,
        Some(atrium_core::RunStatus::Running)
    );
    let retry_merge_command = recovered_merge_command
        .new_command_id
        .expect("retry merge command");
    let task_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(&pool)
            .await
            .expect("task row after merge lease loss");
    assert_eq!(task_row.get::<String, _>("status"), "review");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 1);
    assert_eq!(task_row.get::<i32, _>("infra_attempts"), 2);
    let merge_lease_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.lease_lost' LIMIT 1",
    )
    .bind(takeover_run.id)
    .fetch_optional(&pool)
    .await
    .expect("merge lease lost event");
    let merge_lease_event = merge_lease_event.expect("merge lease lost event");
    assert_eq!(merge_lease_event["failure_reason"], "lease_expired");
    assert_eq!(merge_lease_event["failure_class"], "infrastructure");
    assert_eq!(merge_lease_event["outcome"], "merge_retry");
    assert_eq!(merge_lease_event["recovery_delay_ms"], json!(750));
    assert_eq!(
        merge_lease_event["next_command_id"],
        json!(retry_merge_command)
    );
    assert!(merge_lease_event["next_step"].as_str().is_some());

    let merge_result = |merge_commit: &str, post_merge_status: &str| MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(format!("atrium/task-{task}")),
        merge_commit: Some(merge_commit.to_owned()),
        target_head: Some("devhead999".to_owned()),
        merged: true,
        conflict: None,
        failure_reason: None,
        failure: None,
        post_merge_status: Some(post_merge_status.to_owned()),
    };
    let late_merge = complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Succeeded,
        Some(merge_result("merge-old", "merged")),
        None,
        at(252),
    )
    .await
    .expect_err("late merge result must be rejected");
    assert!(matches!(late_merge, QueueError::LeaseLost));
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task).await,
        "review"
    );
    assert_eq!(
        column_string(
            &pool,
            "SELECT status FROM runs WHERE id = $1",
            takeover_run.id
        )
        .await,
        "running"
    );
    let run_merge_commit: Option<String> =
        sqlx::query_scalar("SELECT merge_commit FROM runs WHERE id = $1")
            .bind(takeover_run.id)
            .fetch_one(&pool)
            .await
            .expect("run merge commit");
    assert!(run_merge_commit.is_none());

    // New worker takes over the merge command; git-level merge is idempotent (already_merged)
    // and the server records exactly one merge completion.
    let retry_claim = claim_next(
        &service,
        worker_b,
        project,
        at(252),
        &[CommandKind::MergeRun],
    )
    .await;
    assert_eq!(retry_claim.command.id, retry_merge_command);
    assert_eq!(retry_claim.command.run_id, Some(takeover_run.id));
    complete_merge_run(
        &service,
        &hook,
        &retry_claim,
        CommandCompletionStatus::Succeeded,
        Some(merge_result("merge-final", "already_merged")),
        None,
        at(253),
    )
    .await
    .expect("retry merge completes once");
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task).await,
        "blocked"
    );
    let final_run = sqlx::query("SELECT status, merge_commit, finished_at FROM runs WHERE id = $1")
        .bind(takeover_run.id)
        .fetch_one(&pool)
        .await
        .expect("final run row");
    assert_eq!(final_run.get::<String, _>("status"), "succeeded");
    assert_eq!(
        final_run
            .get::<Option<String>, _>("merge_commit")
            .as_deref(),
        Some("merge-final")
    );
    // Merge completion replay is idempotent and a conflicting resend is rejected without
    // recording another merge or emitting duplicate completion events/audits.
    let events_before_merge_replay: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("events before merge replay");
    let audits_before_merge_replay: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("audits before merge replay");
    let merge_replay = complete_merge_run(
        &service,
        &hook,
        &retry_claim,
        CommandCompletionStatus::Succeeded,
        Some(merge_result("merge-final", "already_merged")),
        None,
        at(253),
    )
    .await
    .expect("identical merge completion replay");
    assert!(merge_replay.replayed);
    assert_eq!(merge_replay.run_id, Some(takeover_run.id));
    let conflicting_merge = complete_merge_run(
        &service,
        &hook,
        &retry_claim,
        CommandCompletionStatus::Succeeded,
        Some(merge_result("merge-conflicting-resend", "merged")),
        None,
        at(254),
    )
    .await
    .expect_err("conflicting merge completion must be rejected");
    assert!(matches!(conflicting_merge, QueueError::Conflict(_)));
    let events_after_merge_conflict: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("events after merge conflict");
    let audits_after_merge_conflict: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("audits after merge conflict");
    assert_eq!(events_after_merge_conflict, events_before_merge_replay);
    assert_eq!(audits_after_merge_conflict, audits_before_merge_replay);
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task).await,
        "blocked"
    );
    assert_eq!(
        column_string(
            &pool,
            "SELECT status FROM runs WHERE id = $1",
            takeover_run.id
        )
        .await,
        "succeeded"
    );

    // Old worker returning after takeover still cannot create a second merge.
    let late_merge_again = complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Succeeded,
        Some(merge_result("merge-old", "merged")),
        None,
        at(254),
    )
    .await
    .expect_err("old merge owner stays rejected after completion");
    assert!(matches!(late_merge_again, QueueError::LeaseLost));
    let merge_commands: Vec<(String, String)> = sqlx::query_as(
        "SELECT status, idempotency_key FROM worker_commands \
         WHERE run_id = $1 AND kind = 'merge_run' ORDER BY created_at ASC, id ASC",
    )
    .bind(takeover_run.id)
    .fetch_all(&pool)
    .await
    .expect("merge commands");
    assert_eq!(merge_commands.len(), 2);
    assert_eq!(
        merge_commands
            .iter()
            .filter(|(status, _)| status == "completed")
            .count(),
        1,
        "only one merge command completes: {merge_commands:?}"
    );
    assert_eq!(
        merge_commands
            .iter()
            .filter(|(status, _)| status == "failed")
            .count(),
        1
    );
    let merge_completed_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.completed'",
    )
    .bind(takeover_run.id)
    .fetch_one(&pool)
    .await
    .expect("merge completed events");
    assert_eq!(merge_completed_events, 1);
    let merge_completed_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'merge.completed' AND target_id = $1",
    )
    .bind(takeover_run.id)
    .fetch_one(&pool)
    .await
    .expect("merge completed audits");
    assert_eq!(merge_completed_audits, 1);
    let task_final = sqlx::query("SELECT attempts_used, infra_attempts FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(&pool)
        .await
        .expect("final task row");
    assert_eq!(task_final.get::<i32, _>("attempts_used"), 1);
    assert_eq!(task_final.get::<i32, _>("infra_attempts"), 2);

    // Merge infrastructure budget exhaustion never leaves a duplicate merge queued.
    let budget_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Merge budget exhausted",
        at(300),
    )
    .await;
    set_task_limits(&pool, budget_task, 3, 1).await;
    support::idle_heartbeat(&service, worker_a, at(300)).await;
    let budget_claim = claim_next(
        &service,
        worker_a,
        project,
        at(301),
        &[CommandKind::RunTask],
    )
    .await;
    complete_run_task(
        &service,
        &hook,
        &budget_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(
            &format!("atrium/task-{budget_task}"),
            "verify.sh",
        )),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(302),
    )
    .await
    .expect("budget run_task success");
    let budget_run = budget_claim.run.as_ref().expect("budget run").id;
    let budget_merge_claim = claim_next(
        &service,
        worker_a,
        project,
        at(303),
        &[CommandKind::MergeRun],
    )
    .await;
    assert_eq!(budget_merge_claim.command.run_id, Some(budget_run));
    // A worker heartbeat one second ago cannot revive an unrenewed legacy merge.
    sqlx::query("UPDATE workers SET last_heartbeat_at=$2 WHERE id=$1")
        .bind(worker_a)
        .bind(at(422))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE worker_commands SET lease_expires_at=$2 WHERE id=$1")
        .bind(budget_merge_claim.command.id)
        .bind(at(5703))
        .execute(&pool)
        .await
        .unwrap();
    let stale = service
        .renew_lease(&RenewLeaseRequest {
            command_id: budget_merge_claim.command.id,
            worker_id: worker_a,
            lease_id: budget_merge_claim.lease_id,
            lease_token: budget_merge_claim.lease_token.clone(),
            extend_ms: None,
            now: budget_merge_claim.lease_expires_at,
        })
        .await;
    assert!(matches!(stale, Err(QueueError::LeaseLost)));
    let budget_sweep_at = budget_merge_claim.lease_expires_at + Duration::milliseconds(750);
    // Keep this single-thread runtime parked at the return from renew_lease:
    // SQLx must not need a background pool task to release the command lock.
    // An independent sweeper using SKIP LOCKED gets exactly one pass.
    let url = db.url().to_owned();
    let budget_recovery = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("sweeper runtime")
            .block_on(async {
                let pool = PgPool::connect(&url).await.expect("sweeper pool");
                let report = QueueService::new(pool.clone())
                    .recover_expired(budget_sweep_at)
                    .await
                    .expect("recover budget merge");
                pool.close().await;
                report
            })
    })
    .join()
    .expect("independent sweeper");
    let budget_recovered = budget_recovery
        .recovered_commands
        .iter()
        .find(|command| command.command_id == budget_merge_claim.command.id)
        .expect("budget merge recovered");
    assert_eq!(
        budget_recovered.failure_reason,
        atrium_core::FailureReason::LeaseLost
    );
    assert!(
        budget_recovered.new_command_id.is_none(),
        "exhausted merge budget must not schedule another merge"
    );
    assert_eq!(
        budget_recovered.task_status,
        Some(atrium_core::TaskStatus::Blocked)
    );
    assert_eq!(
        budget_recovered.run_status,
        Some(atrium_core::RunStatus::Failed)
    );
    let budget_task_row = sqlx::query(
        "SELECT status, attempts_used, infra_attempts, needs_attention_reason FROM tasks WHERE id = $1",
    )
    .bind(budget_task)
    .fetch_one(&pool)
    .await
    .expect("budget task row");
    assert_eq!(budget_task_row.get::<String, _>("status"), "blocked");
    assert_eq!(budget_task_row.get::<i32, _>("attempts_used"), 1);
    assert_eq!(budget_task_row.get::<i32, _>("infra_attempts"), 1);
    assert_eq!(
        budget_task_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("infrastructure_exhausted")
    );
    let budget_merge_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run'",
    )
    .bind(budget_run)
    .fetch_one(&pool)
    .await
    .expect("budget merge commands");
    assert_eq!(budget_merge_commands, 1);
    let budget_merge_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.failed' LIMIT 1",
    )
    .bind(budget_run)
    .fetch_optional(&pool)
    .await
    .expect("budget merge event");
    let budget_merge_event = budget_merge_event.expect("budget merge event");
    assert_eq!(budget_merge_event["failure_class"], "infrastructure");
    assert_eq!(budget_merge_event["outcome"], "budget_blocked");
    assert_eq!(
        budget_merge_event["infrastructure_budget_exhausted"],
        json!(true)
    );
    assert_eq!(budget_merge_event["task_status"], "blocked");
    assert_eq!(budget_merge_event["run_status"], "failed");
    assert_eq!(budget_merge_event["recovery_delay_ms"], json!(750));
    assert!(budget_merge_event["next_step"].as_str().is_some());

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn merge_retry_after_completed_merge_deleted_branch_and_lost_result_never_merges_twice() {
    let Some(db) = migrated_test_db_or_skip(
        "merge_retry_after_completed_merge_deleted_branch_and_lost_result_never_merges_twice",
    )
    .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-merge-deleted@example.test").await;
    let project = seed_project(
        &pool,
        "p206-merge-deleted",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker_a = seed_worker(&pool, "p206-merge-deleted-worker-a").await;
    let worker_b = seed_worker(&pool, "p206-merge-deleted-worker-b").await;
    let fixture = GitFixture::new("merge-deleted");
    let project_id = project.to_string();
    let repo = fixture.init_repo(&project_id);
    let base = fixture.head_of(&repo, "dev");

    let task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Merge recovery after deleted branch",
        at(0),
    )
    .await;
    let task_id = task.to_string();
    let prepared = fixture
        .service
        .prepare(&PrepareRequest::new(&project_id, &task_id, "run-1"))
        .expect("prepare task branch");
    fs::write(prepared.path.join("feature.txt"), "feature work\n").expect("write feature");
    let task_head = fixture
        .service
        .commit_all(&prepared.path, "task: feature work")
        .expect("commit task")
        .expect("task commit created");
    assert_ne!(task_head, base);

    let run_claim = claim_next(&service, worker_a, project, at(1), &[CommandKind::RunTask]).await;
    let run_id = run_claim.run.as_ref().expect("claimed run").id;
    let mut run_result = approve_result(&format!("atrium/task-{task}"), "verify.sh");
    run_result.base_commit = Some(base.clone());
    run_result.head_commit = Some(task_head.clone());
    run_result.commits = vec![CommitSummary {
        sha: task_head.clone(),
        subject: "task: feature work".to_owned(),
    }];
    run_result.changed_files = vec!["feature.txt".to_owned()];
    complete_run_task(
        &service,
        &hook,
        &run_claim,
        CommandCompletionStatus::Succeeded,
        Some(run_result),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .expect("run_task completes and queues merge");
    let merge_claim =
        claim_next(&service, worker_a, project, at(3), &[CommandKind::MergeRun]).await;
    assert_eq!(merge_claim.command.kind, CommandKind::MergeRun);
    assert_eq!(merge_claim.command.run_id, Some(run_id));

    // Worker A performs the real Git merge and cleanup (deleting the merged task branch),
    // then its result is lost and the lease expires before the server records completion.
    let merge_request = MergeToDefaultRequest::new(&project_id, &task_id, &task_head, "dev")
        .with_expected_target_head(&base);
    let first_merge = fixture
        .service
        .merge_to_default(&merge_request)
        .expect("initial Git merge");
    assert!(!first_merge.already_merged);
    let cleanup = fixture
        .service
        .cleanup(&CleanupRequest::new(&project_id, &task_id).with_delete_branch(true))
        .expect("cleanup merged task");
    assert!(cleanup.removed_branch);
    let task_branch = format!("atrium/task-{task}");
    assert!(!fixture.branch_exists(&repo, &task_branch));
    let dev_after_first_merge = fixture.head_of(&repo, "dev");
    assert_eq!(dev_after_first_merge, first_merge.target_head);
    let rev_count_after_first = fixture.git_ok(&repo, &["rev-list", "--count", "dev"]);
    let merge_count_after_first =
        fixture.git_ok(&repo, &["rev-list", "--merges", "--count", "dev"]);

    let recovery_at = merge_claim.lease_expires_at + Duration::milliseconds(750);
    let recovered = service
        .recover_expired(recovery_at)
        .await
        .expect("recover lost merge lease");
    let recovered_merge = recovered
        .recovered_commands
        .iter()
        .find(|command| command.command_id == merge_claim.command.id)
        .expect("merge command recovered");
    let retry_command_id = recovered_merge
        .new_command_id
        .expect("merge retry command queued");
    assert_eq!(
        recovered_merge.task_status,
        Some(atrium_core::TaskStatus::Review)
    );
    assert_eq!(
        recovered_merge.run_status,
        Some(atrium_core::RunStatus::Running)
    );
    let task_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(&pool)
            .await
            .expect("task after lost merge result");
    assert_eq!(task_row.get::<String, _>("status"), "review");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 1);
    assert_eq!(task_row.get::<i32, _>("infra_attempts"), 1);
    let run_count: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE task_id = $1")
        .bind(task)
        .fetch_one(&pool)
        .await
        .expect("runs count");
    assert_eq!(
        run_count, 1,
        "merge recovery must not start another task attempt"
    );

    // Worker B claims the single replacement merge command and retries against the repo where
    // cleanup already deleted the merged branch. Git must detect already_merged without a
    // second merge commit.
    let retry_claim = claim_next(
        &service,
        worker_b,
        project,
        recovery_at + Duration::seconds(1),
        &[CommandKind::MergeRun],
    )
    .await;
    assert_eq!(retry_claim.command.id, retry_command_id);
    assert_eq!(retry_claim.command.run_id, Some(run_id));
    let retry_request = MergeToDefaultRequest::new(&project_id, &task_id, &task_head, "dev")
        .with_expected_target_head(&dev_after_first_merge);
    let retry_merge = fixture
        .service
        .merge_to_default(&retry_request)
        .expect("retry merge after deleted branch");
    assert!(retry_merge.already_merged);
    assert_eq!(retry_merge.merge_commit, dev_after_first_merge);
    assert_eq!(retry_merge.target_head, dev_after_first_merge);
    assert_eq!(fixture.head_of(&repo, "dev"), dev_after_first_merge);
    assert_eq!(
        fixture.git_ok(&repo, &["rev-list", "--count", "dev"]),
        rev_count_after_first,
        "retry must not create another Git merge commit"
    );
    assert_eq!(
        fixture.git_ok(&repo, &["rev-list", "--merges", "--count", "dev"]),
        merge_count_after_first
    );
    assert!(!fixture.branch_exists(&repo, &task_branch));

    let retry_result = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(task_branch.clone()),
        merge_commit: Some(retry_merge.merge_commit.clone()),
        target_head: Some(retry_merge.target_head.clone()),
        merged: true,
        conflict: None,
        failure_reason: None,
        failure: None,
        post_merge_status: Some("already_merged".to_owned()),
    };
    complete_merge_run(
        &service,
        &hook,
        &retry_claim,
        CommandCompletionStatus::Succeeded,
        Some(retry_result),
        None,
        recovery_at + Duration::seconds(2),
    )
    .await
    .expect("retry merge completes once");
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task).await,
        "blocked"
    );
    let final_run = sqlx::query("SELECT status, merge_commit FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(&pool)
        .await
        .expect("final run row");
    assert_eq!(final_run.get::<String, _>("status"), "succeeded");
    assert_eq!(
        final_run
            .get::<Option<String>, _>("merge_commit")
            .as_deref(),
        Some(dev_after_first_merge.as_str())
    );
    let task_final = sqlx::query("SELECT attempts_used, infra_attempts FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(&pool)
        .await
        .expect("final task row");
    assert_eq!(task_final.get::<i32, _>("attempts_used"), 1);
    assert_eq!(task_final.get::<i32, _>("infra_attempts"), 1);
    let final_run_count: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE task_id = $1")
        .bind(task)
        .fetch_one(&pool)
        .await
        .expect("final runs count");
    assert_eq!(final_run_count, 1);
    let merge_commands: Vec<(String, String)> = sqlx::query_as(
        "SELECT status, idempotency_key FROM worker_commands \
         WHERE run_id = $1 AND kind = 'merge_run' ORDER BY created_at ASC, id ASC",
    )
    .bind(run_id)
    .fetch_all(&pool)
    .await
    .expect("merge commands");
    assert_eq!(merge_commands.len(), 2);
    assert_eq!(
        merge_commands
            .iter()
            .filter(|(status, _)| status == "completed")
            .count(),
        1
    );
    assert_eq!(
        merge_commands
            .iter()
            .filter(|(status, _)| status == "failed")
            .count(),
        1
    );
    let merge_completed_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.completed'",
    )
    .bind(run_id)
    .fetch_one(&pool)
    .await
    .expect("merge completed events");
    assert_eq!(merge_completed_events, 1);
    let late_old_result = complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Succeeded,
        Some(MergeRunResult {
            target_branch: "dev".to_owned(),
            task_branch: Some(task_branch.clone()),
            merge_commit: Some("merge-old-worker".to_owned()),
            target_head: Some("target-old-worker".to_owned()),
            merged: true,
            conflict: None,
            failure_reason: None,
            failure: None,
            post_merge_status: Some("merged".to_owned()),
        }),
        None,
        recovery_at + Duration::seconds(3),
    )
    .await
    .expect_err("late result from old worker must be rejected");
    assert!(matches!(late_old_result, QueueError::LeaseLost));
    assert_eq!(fixture.head_of(&repo, "dev"), dev_after_first_merge);
    assert_eq!(
        fixture.git_ok(&repo, &["rev-list", "--merges", "--count", "dev"]),
        merge_count_after_first
    );

    // A genuinely missing task branch whose expected head was never merged still fails.
    let missing_task_id = Uuid::now_v7().to_string();
    let missing_prepared = fixture
        .service
        .prepare(&PrepareRequest::new(
            &project_id,
            &missing_task_id,
            "run-missing",
        ))
        .expect("prepare unmerged branch");
    fs::write(
        missing_prepared.path.join("unmerged.txt"),
        "unmerged work\n",
    )
    .expect("write unmerged file");
    let unmerged_head = fixture
        .service
        .commit_all(&missing_prepared.path, "task: unmerged work")
        .expect("commit unmerged task")
        .expect("unmerged commit created");
    let missing_cleanup = fixture
        .service
        .cleanup(&CleanupRequest::new(&project_id, &missing_task_id))
        .expect("cleanup unmerged worktree");
    assert!(missing_cleanup.branch_present);
    let missing_branch = format!("atrium/task-{missing_task_id}");
    fixture.git_ok(&repo, &["branch", "-D", &missing_branch]);
    assert!(!fixture.branch_exists(&repo, &missing_branch));
    let missing_error = fixture
        .service
        .merge_to_default(&MergeToDefaultRequest::new(
            &project_id,
            &missing_task_id,
            &unmerged_head,
            "dev",
        ))
        .expect_err("missing unmerged branch must fail");
    assert!(
        matches!(missing_error, WorktreeError::TaskBranchMissing { .. }),
        "unexpected error for missing unmerged branch: {missing_error:?}"
    );
    assert_eq!(fixture.head_of(&repo, "dev"), dev_after_first_merge);
    assert_eq!(
        fixture.git_ok(&repo, &["rev-list", "--count", "dev"]),
        rev_count_after_first
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn merge_retry_after_lease_expiry_with_advanced_target_persists_original_merge_sha() {
    let Some(db) = migrated_test_db_or_skip(
        "merge_retry_after_lease_expiry_with_advanced_target_persists_original_merge_sha",
    )
    .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-merge-advanced@example.test").await;
    let project = seed_project(
        &pool,
        "p206-merge-advanced",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker_a = seed_worker(&pool, "p206-merge-advanced-worker-a").await;
    let worker_b = seed_worker(&pool, "p206-merge-advanced-worker-b").await;
    let fixture = GitFixture::new("merge-advanced");
    let project_id = project.to_string();
    let repo = fixture.init_repo(&project_id);
    let base = fixture.head_of(&repo, "dev");

    let task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Merge recovery after target advanced",
        at(0),
    )
    .await;
    let task_id = task.to_string();
    let prepared = fixture
        .service
        .prepare(&PrepareRequest::new(&project_id, &task_id, "run-1"))
        .expect("prepare task branch");
    fs::write(prepared.path.join("feature.txt"), "feature work\n").expect("write feature");
    let task_head = fixture
        .service
        .commit_all(&prepared.path, "task: feature work")
        .expect("commit task")
        .expect("task commit created");
    assert_ne!(task_head, base);

    let run_claim = claim_next(&service, worker_a, project, at(1), &[CommandKind::RunTask]).await;
    let run_id = run_claim.run.as_ref().expect("claimed run").id;
    let mut run_result = approve_result(&format!("atrium/task-{task}"), "verify.sh");
    run_result.base_commit = Some(base.clone());
    run_result.head_commit = Some(task_head.clone());
    run_result.commits = vec![CommitSummary {
        sha: task_head.clone(),
        subject: "task: feature work".to_owned(),
    }];
    run_result.changed_files = vec!["feature.txt".to_owned()];
    complete_run_task(
        &service,
        &hook,
        &run_claim,
        CommandCompletionStatus::Succeeded,
        Some(run_result),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .expect("run_task completes and queues merge");
    let merge_claim =
        claim_next(&service, worker_a, project, at(3), &[CommandKind::MergeRun]).await;
    assert_eq!(merge_claim.command.kind, CommandKind::MergeRun);
    assert_eq!(merge_claim.command.run_id, Some(run_id));

    // Worker A performs the real Git merge and cleanup (deleting the merged task branch),
    // then its result is lost and the lease expires before the server records completion.
    let merge_request = MergeToDefaultRequest::new(&project_id, &task_id, &task_head, "dev")
        .with_expected_target_head(&base);
    let first_merge = fixture
        .service
        .merge_to_default(&merge_request)
        .expect("initial Git merge");
    assert!(!first_merge.already_merged);
    let original_merge_commit = first_merge.merge_commit.clone();
    assert_eq!(original_merge_commit, first_merge.target_head);
    let cleanup = fixture
        .service
        .cleanup(&CleanupRequest::new(&project_id, &task_id).with_delete_branch(true))
        .expect("cleanup merged task");
    assert!(cleanup.removed_branch);
    let task_branch = format!("atrium/task-{task}");
    assert!(!fixture.branch_exists(&repo, &task_branch));
    let dev_after_first_merge = fixture.head_of(&repo, "dev");
    assert_eq!(dev_after_first_merge, original_merge_commit);

    // Unrelated work advances dev before recovery; the retry must not merge the task again.
    fs::write(repo.join("unrelated.txt"), "later dev work\n").expect("write unrelated commit");
    fixture.git_ok(&repo, &["add", "unrelated.txt"]);
    fixture.git_ok(&repo, &["commit", "-m", "unrelated dev commit"]);
    let newer_target_head = fixture.head_of(&repo, "dev");
    assert_ne!(newer_target_head, original_merge_commit);
    let rev_count_before_retry = fixture.git_ok(&repo, &["rev-list", "--count", "dev"]);
    let merge_count_before_retry =
        fixture.git_ok(&repo, &["rev-list", "--merges", "--count", "dev"]);

    let recovery_at = merge_claim.lease_expires_at + Duration::milliseconds(750);
    let recovered = service
        .recover_expired(recovery_at)
        .await
        .expect("recover lost merge lease");
    let recovered_merge = recovered
        .recovered_commands
        .iter()
        .find(|command| command.command_id == merge_claim.command.id)
        .expect("merge command recovered");
    let retry_command_id = recovered_merge
        .new_command_id
        .expect("merge retry command queued");
    assert_eq!(
        recovered_merge.task_status,
        Some(atrium_core::TaskStatus::Review)
    );
    assert_eq!(fixture.head_of(&repo, "dev"), newer_target_head);
    assert_eq!(
        fixture.git_ok(&repo, &["rev-list", "--merges", "--count", "dev"]),
        merge_count_before_retry
    );

    // Worker B claims the single replacement merge command and retries after the lease expired.
    let retry_claim = claim_next(
        &service,
        worker_b,
        project,
        recovery_at + Duration::seconds(1),
        &[CommandKind::MergeRun],
    )
    .await;
    assert_eq!(retry_claim.command.id, retry_command_id);
    assert_eq!(retry_claim.command.run_id, Some(run_id));
    let retry_request = MergeToDefaultRequest::new(&project_id, &task_id, &task_head, "dev")
        .with_expected_target_head(&newer_target_head);
    let retry_merge = fixture
        .service
        .merge_to_default(&retry_request)
        .expect("retry merge after deleted branch and advanced target");
    assert!(retry_merge.already_merged);
    assert_eq!(
        retry_merge.merge_commit, original_merge_commit,
        "retry must report the original merge SHA, not the newer target head"
    );
    assert_eq!(retry_merge.target_head, newer_target_head);
    assert_eq!(fixture.head_of(&repo, "dev"), newer_target_head);
    assert_eq!(
        fixture.git_ok(&repo, &["rev-list", "--count", "dev"]),
        rev_count_before_retry,
        "retry must not add any commit to dev"
    );
    assert_eq!(
        fixture.git_ok(&repo, &["rev-list", "--merges", "--count", "dev"]),
        merge_count_before_retry,
        "retry must not create another Git merge commit"
    );
    assert!(!fixture.branch_exists(&repo, &task_branch));

    let retry_result = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(task_branch.clone()),
        merge_commit: Some(retry_merge.merge_commit.clone()),
        target_head: Some(retry_merge.target_head.clone()),
        merged: true,
        conflict: None,
        failure_reason: None,
        failure: None,
        post_merge_status: Some("already_merged".to_owned()),
    };
    complete_merge_run(
        &service,
        &hook,
        &retry_claim,
        CommandCompletionStatus::Succeeded,
        Some(retry_result),
        None,
        recovery_at + Duration::seconds(2),
    )
    .await
    .expect("retry merge completes once");
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task).await,
        "blocked"
    );
    let final_run = sqlx::query("SELECT status, merge_commit FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(&pool)
        .await
        .expect("final run row");
    assert_eq!(final_run.get::<String, _>("status"), "succeeded");
    assert_eq!(
        final_run
            .get::<Option<String>, _>("merge_commit")
            .as_deref(),
        Some(original_merge_commit.as_str()),
        "the original merge SHA must be persisted, not the advanced target head"
    );
    let merge_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.completed' LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(&pool)
    .await
    .expect("merge completed event");
    let merge_event = merge_event.expect("merge.completed persisted");
    assert_eq!(merge_event["merge_commit"], json!(original_merge_commit));
    assert_eq!(merge_event["target_head"], json!(newer_target_head));
    assert_eq!(merge_event["post_merge_status"], json!("already_merged"));
    assert_eq!(fixture.head_of(&repo, "dev"), newer_target_head);
    assert_eq!(
        fixture.git_ok(&repo, &["rev-list", "--count", "dev"]),
        rev_count_before_retry
    );
    assert_eq!(
        fixture.git_ok(&repo, &["rev-list", "--merges", "--count", "dev"]),
        merge_count_before_retry
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM runs WHERE task_id = $1")
            .bind(task)
            .fetch_one(&pool)
            .await
            .expect("run count"),
        1,
        "merge recovery must not start another task attempt"
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn expired_run_task_after_task_left_running_reports_no_action_guidance() {
    let Some(db) = migrated_test_db_or_skip(
        "expired_run_task_after_task_left_running_reports_no_action_guidance",
    )
    .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let account = seed_account(&pool, "p206-no-action@example.test").await;
    let project = seed_project(
        &pool,
        "p206-no-action",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-no-action-worker").await;
    let task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "No action stale lease",
        at(0),
    )
    .await;
    let claim = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    let run_id = claim.run.as_ref().expect("claimed run").id;

    // Simulate the task having already moved on (for example a manual review or cancellation
    // reconciliation) while the old worker's command lease is still active.
    sqlx::query("UPDATE tasks SET status = 'review', revision = revision + 1 WHERE id = $1")
        .bind(task)
        .execute(&pool)
        .await
        .expect("move task out of running");
    let before_recovery =
        sqlx::query("SELECT attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(&pool)
            .await
            .expect("task counters before no_action recovery");
    assert_eq!(
        before_recovery.get::<i32, _>("attempts_used"),
        1,
        "the interrupted claim spent one agent attempt before lease recovery"
    );
    assert_eq!(before_recovery.get::<i32, _>("infra_attempts"), 0);

    let recovery_at = claim.lease_expires_at + Duration::milliseconds(750);
    let recovered = service
        .recover_expired(recovery_at)
        .await
        .expect("recover stale command");
    let recovered_command = recovered
        .recovered_commands
        .iter()
        .find(|command| command.command_id == claim.command.id)
        .expect("stale command recovered once");
    assert_eq!(
        recovered_command.failure_reason,
        atrium_core::FailureReason::LeaseExpired
    );
    assert!(
        recovered_command.new_command_id.is_none(),
        "a task that already left running must not get a replacement command"
    );
    assert_eq!(
        recovered_command.task_status,
        Some(atrium_core::TaskStatus::Review)
    );
    assert_eq!(
        recovered_command.run_status,
        Some(atrium_core::RunStatus::Failed)
    );
    let queued_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task)
    .fetch_one(&pool)
    .await
    .expect("active commands");
    assert_eq!(queued_commands, 0);
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task).await,
        "review"
    );
    let task_after = sqlx::query("SELECT attempts_used, infra_attempts FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(&pool)
        .await
        .expect("task counters after no_action recovery");
    assert_eq!(
        task_after.get::<i32, _>("attempts_used"),
        0,
        "lease loss must refund the claimed agent attempt even when no replacement is queued"
    );
    assert_eq!(
        task_after.get::<i32, _>("infra_attempts"),
        1,
        "lease loss must be recorded on the separate infrastructure budget"
    );
    let task_updated: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE task_id = $1 AND type = 'task.updated' \
         AND payload->>'attempts_used' = '0' LIMIT 1",
    )
    .bind(task)
    .fetch_optional(&pool)
    .await
    .expect("no_action task counter event");
    let task_updated = task_updated.expect("task.updated records refunded counters");
    assert_eq!(task_updated["infra_attempts"], json!(1));
    assert_eq!(
        task_updated["changed_fields"],
        json!(["attempts_used", "infra_attempts"])
    );
    let event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'run.infrastructure_failure' LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(&pool)
    .await
    .expect("no_action event");
    let event = event.expect("no_action event");
    assert_eq!(event["outcome"], "no_action");
    assert_eq!(event["infrastructure_budget_exhausted"], json!(false));
    assert_eq!(event["attempts_used"], json!(0));
    assert_eq!(event["infra_attempts"], json!(1));
    assert_eq!(event["task_status"], "review");
    assert_eq!(event["run_status"], "failed");
    assert!(event["next_command_id"].is_null());
    assert_eq!(event["recovery_delay_ms"], json!(750));
    let next_step = event["next_step"]
        .as_str()
        .expect("no_action next_step guidance");
    assert!(next_step.contains("No task attempt was consumed"));
    assert!(next_step.contains("claimed attempt was refunded"));
    assert!(next_step.contains("separate infrastructure budget"));
    assert!(next_step.contains("no replacement command was enqueued"));
    assert!(next_step.contains("no longer running"));
    assert!(next_step.contains("Review the task state"));
    assert!(next_step.contains("worker or infrastructure health"));
    assert!(
        !next_step.contains("unblock"),
        "no_action guidance must not tell the operator to unblock an unblocked task: {next_step}"
    );

    db.cleanup().await.expect("cleanup");
}
fn auth_notification_error(message: &str) -> CommandError {
    CommandError {
        code: "opencode_config_invalid".to_owned(),
        classification: ProtocolFailureClass::Infrastructure,
        retryable: false,
        message: format!("OpenCode agent failed: {message}"),
        details: serde_json::Map::from_iter([
            ("opencode_error_code".to_owned(), json!("provider.auth")),
            ("provider_auth_required".to_owned(), json!(true)),
        ]),
    }
}

fn provider_auth_result(
    branch: &str,
    message: &str,
    reason: atrium_contracts::domain::FailureReason,
) -> RunTaskResult {
    let mut result = approve_result(branch, "verify.sh");
    result.verify = None;
    result.reviewer = None;
    result.agent = None;
    result.failure = Some(RunTaskFailure {
        reason,
        classification: ProtocolFailureClass::Infrastructure,
        retryable: false,
        message: format!("OpenCode agent failed: {message}"),
        diagnostics: serde_json::Map::from_iter([
            ("opencode_error_code".to_owned(), json!("provider.auth")),
            ("provider_auth_required".to_owned(), json!(true)),
        ]),
    });
    result
}

async fn task_counter_row(
    pool: &PgPool,
    task_id: Uuid,
) -> (String, Option<String>, i32, i32, i32, Option<String>) {
    let row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used, infra_attempts, \
                same_signature_streak, last_feedback_signature FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(pool)
    .await
    .expect("task counters");
    (
        row.get::<String, _>("status"),
        row.get::<Option<String>, _>("needs_attention_reason"),
        row.get::<i32, _>("attempts_used"),
        row.get::<i32, _>("infra_attempts"),
        row.get::<i32, _>("same_signature_streak"),
        row.get::<Option<String>, _>("last_feedback_signature"),
    )
}

async fn loop_gate_row(
    pool: &PgPool,
    project: Uuid,
) -> (String, Option<String>, Option<String>, i32) {
    let row = sqlx::query(
        "SELECT state, pause_reason, pause_detail, consecutive_configuration_failures \
         FROM project_loops WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("loop gate row");
    (
        row.get::<String, _>("state"),
        row.get::<Option<String>, _>("pause_reason"),
        row.get::<Option<String>, _>("pause_detail"),
        row.get::<i32, _>("consecutive_configuration_failures"),
    )
}

#[tokio::test]
async fn provider_auth_configuration_failures_pause_loop_without_attempts_or_review() {
    let Some(db) = migrated_test_db_or_skip("p206_provider_auth_configuration_loop").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-provider-auth@example.test").await;
    let project = seed_project(
        &pool,
        "p206-provider-auth",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-provider-auth-worker").await;
    let code_only_details =
        serde_json::Map::from_iter([("opencode_error_code".to_owned(), json!("provider.auth"))]);

    // Task 0: agent provider.auth RunTaskFailure with code-only structured diagnostics and a
    // generic message (no expired-sign-in text) still blocks as provider auth.
    let task0 = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Provider auth agent failure",
        at(0),
    )
    .await;
    let claim0 = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    let error0 = CommandError {
        code: "opencode_config_invalid".to_owned(),
        classification: ProtocolFailureClass::Infrastructure,
        retryable: false,
        message: "OpenCode agent failed: upstream request failed".to_owned(),
        details: code_only_details.clone(),
    };
    let mut result0 = provider_auth_result(
        &format!("atrium/task-{task0}"),
        "upstream request failed",
        atrium_contracts::domain::FailureReason::ConfigurationFailed,
    );
    result0.failure.as_mut().expect("failure").diagnostics = error0.details.clone();
    complete_run_task(
        &service,
        &hook,
        &claim0,
        CommandCompletionStatus::Failed,
        Some(result0),
        Some(error0),
        None,
        Vec::new(),
        at(2),
    )
    .await
    .expect("agent provider auth completion");
    let (status, attention, attempts, infra, streak, signature) =
        task_counter_row(&pool, task0).await;
    assert_eq!(status, "blocked");
    assert_eq!(attention.as_deref(), Some("provider_auth_required"));
    assert_eq!((attempts, infra, streak), (0, 0, 0));
    assert_eq!(signature, None);
    let decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(task0)
            .fetch_one(&pool)
            .await
            .expect("review decisions");
    assert_eq!(decisions, 0, "no fake review rejection on provider auth");
    let run0 = sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
        .bind(claim0.run.as_ref().expect("run").id)
        .fetch_one(&pool)
        .await
        .expect("run row");
    assert_eq!(run0.get::<String, _>("status"), "failed");
    assert_eq!(
        run0.get::<Option<String>, _>("failure_class").as_deref(),
        Some("configuration")
    );
    assert_eq!(
        run0.get::<Option<String>, _>("failure_reason").as_deref(),
        Some("configuration_failed")
    );
    let blocked_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE task_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'run.configuration_blocked' LIMIT 1",
    )
    .bind(task0)
    .fetch_optional(&pool)
    .await
    .expect("configuration event");
    let blocked_event = blocked_event.expect("run.configuration_blocked event");
    assert_eq!(blocked_event["attention_reason"], "provider_auth_required");
    assert_eq!(blocked_event["provider_auth_required"], json!(true));
    assert_eq!(blocked_event["attempt_refunded"], json!(true));
    assert!(blocked_event["next_step"].as_str().is_some_and(
        |step| step.contains("Connect again") && step.contains("No task attempt was consumed")
    ));
    assert_eq!(
        loop_gate_row(&pool, project).await,
        ("active".to_owned(), None, None, 1)
    );

    // Task 1: reviewer provider-auth failure (reviewer branch reports reviewer_config_failed with
    // the structured provider_auth_required diagnostic only, stops the task without a fake
    // rejection or infrastructure attempt consumption, and advances the global configuration gate).
    let task1 = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Provider auth reviewer failure",
        at(4),
    )
    .await;
    let claim1 = claim_next(&service, worker, project, at(5), &[CommandKind::RunTask]).await;
    let mut result1 = approve_result(&format!("atrium/task-{task1}"), "verify.sh");
    result1.reviewer = Some(ReviewerOutcome {
        verdict: None,
        findings: Vec::new(),
        feedback: None,
        summary: None,
        failure: Some(CommandError {
            code: "reviewer_config_failed".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: false,
            message: "Reviewer was unavailable: request failed".to_owned(),
            details: serde_json::Map::from_iter([
                ("stage".to_owned(), json!("reviewer")),
                ("provider_auth_required".to_owned(), json!(true)),
            ]),
        }),
        session_id: Some("rev_provider_auth".to_owned()),
        model: None,
    });
    complete_run_task(
        &service,
        &hook,
        &claim1,
        CommandCompletionStatus::Succeeded,
        Some(result1),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(6),
    )
    .await
    .expect("reviewer provider auth completion");
    let (status, attention, attempts, infra, streak, signature) =
        task_counter_row(&pool, task1).await;
    assert_eq!(status, "blocked");
    assert_eq!(attention.as_deref(), Some("provider_auth_required"));
    assert_eq!((attempts, infra, streak), (0, 0, 0));
    assert_eq!(signature, None);
    let decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(task1)
            .fetch_one(&pool)
            .await
            .expect("reviewer review decisions");
    assert_eq!(
        decisions, 0,
        "no fake review rejection on reviewer provider auth"
    );
    let run1 = sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
        .bind(claim1.run.as_ref().expect("run").id)
        .fetch_one(&pool)
        .await
        .expect("reviewer run row");
    assert_eq!(run1.get::<String, _>("status"), "failed");
    assert_eq!(
        run1.get::<Option<String>, _>("failure_class").as_deref(),
        Some("configuration")
    );
    assert_eq!(
        run1.get::<Option<String>, _>("failure_reason").as_deref(),
        Some("reviewer_config_failed")
    );
    let reviewer_evidence: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE task_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'run.evidence_recorded' LIMIT 1",
    )
    .bind(task1)
    .fetch_optional(&pool)
    .await
    .expect("reviewer evidence");
    let reviewer_evidence = reviewer_evidence.expect("reviewer evidence event");
    assert_eq!(
        reviewer_evidence["reviewer"]["failure"]["details"]["provider_auth_required"],
        json!(true)
    );
    assert_eq!(
        loop_gate_row(&pool, project).await,
        ("active".to_owned(), None, None, 2)
    );

    // Task 2: legacy task-attributed OpencodeFailed carrying code-only structured provider.auth
    // diagnostics and generic message; the server must reclassify it as configuration without
    // consuming attempts or review history.
    let task2 = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Legacy provider auth failure",
        at(8),
    )
    .await;
    let claim2 = claim_next(&service, worker, project, at(9), &[CommandKind::RunTask]).await;
    let error2 = CommandError {
        code: "opencode_failed".to_owned(),
        classification: ProtocolFailureClass::Task,
        retryable: false,
        message: "OpenCode agent failed: upstream request failed".to_owned(),
        details: code_only_details,
    };
    let mut result2 = provider_auth_result(
        &format!("atrium/task-{task2}"),
        "upstream request failed",
        atrium_contracts::domain::FailureReason::OpencodeFailed,
    );
    result2.failure.as_mut().expect("failure").diagnostics = error2.details.clone();
    complete_run_task(
        &service,
        &hook,
        &claim2,
        CommandCompletionStatus::Failed,
        Some(result2),
        Some(error2),
        None,
        Vec::new(),
        at(10),
    )
    .await
    .expect("legacy provider auth completion");
    let (status, attention, attempts, infra, streak, signature) =
        task_counter_row(&pool, task2).await;
    assert_eq!(status, "blocked");
    assert_eq!(attention.as_deref(), Some("provider_auth_required"));
    assert_eq!((attempts, infra, streak), (0, 0, 0));
    assert_eq!(signature, None);
    let decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(task2)
            .fetch_one(&pool)
            .await
            .expect("legacy review decisions");
    assert_eq!(decisions, 0);
    let run2 = sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
        .bind(claim2.run.as_ref().expect("run").id)
        .fetch_one(&pool)
        .await
        .expect("legacy run row");
    assert_eq!(
        run2.get::<Option<String>, _>("failure_class").as_deref(),
        Some("configuration")
    );
    assert_eq!(
        run2.get::<Option<String>, _>("failure_reason").as_deref(),
        Some("configuration_failed")
    );

    let loop_row = sqlx::query(
        "SELECT state, pause_reason, pause_detail, consecutive_configuration_failures, revision \
         FROM project_loops WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .expect("loop row");
    assert_eq!(loop_row.get::<String, _>("state"), "paused");
    assert_eq!(
        loop_row.get::<Option<String>, _>("pause_reason").as_deref(),
        Some("provider_auth_required")
    );
    assert_eq!(
        loop_row.get::<i32, _>("consecutive_configuration_failures"),
        3
    );
    let detail = loop_row
        .get::<Option<String>, _>("pause_detail")
        .expect("pause detail");
    assert!(detail.contains("Connect again"), "{detail}");
    assert!(detail.contains("No task attempt was consumed"), "{detail}");
    let loop_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id = $1 AND type = 'loop.updated' \
         AND payload->>'pause_reason' = 'provider_auth_required' LIMIT 1",
    )
    .bind(project)
    .fetch_optional(&pool)
    .await
    .expect("loop event");
    let loop_event = loop_event.expect("loop.updated pause event");
    assert_eq!(loop_event["state"], "paused");
    assert_eq!(loop_event["reason"], "provider_auth_required");
    assert_eq!(loop_event["consecutive_configuration_failures"], 3);
    assert!(
        loop_event["next_step"]
            .as_str()
            .is_some_and(|step| step.contains("Connect again"))
    );
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action = 'loop.configuration_paused'",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .expect("loop audit");
    assert_eq!(audits, 1);

    // The paused project loop refuses new claims while tasks stay Ready with untouched counters.
    let queued_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Queued after provider auth pause",
        at(12),
    )
    .await;
    let claim = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: at(13),
        })
        .await
        .expect("claim after pause");
    assert!(claim.is_none(), "paused loop must not claim new work");
    let queued_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(queued_task)
            .fetch_one(&pool)
            .await
            .expect("queued task");
    assert_eq!(queued_row.get::<String, _>("status"), "ready");
    assert_eq!(queued_row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(queued_row.get::<i32, _>("infra_attempts"), 0);
    let queued_command_status: String = sqlx::query_scalar(
        "SELECT status FROM worker_commands WHERE task_id = $1 AND kind = 'run_task'",
    )
    .bind(queued_task)
    .fetch_one(&pool)
    .await
    .expect("queued command");
    assert_eq!(queued_command_status, "queued");

    // Resuming the loop clears the automatic pause metadata/counter and allows claiming again.
    let resumed = service
        .set_project_loop_state(&SetProjectLoopStateRequest {
            project_id: project,
            state: ProjectLoopState::Active,
            expected_revision: Some(
                u64::try_from(loop_row.get::<i64, _>("revision")).expect("loop revision"),
            ),
            actor_account_id: Some(account),
            now: at(14),
        })
        .await
        .expect("resume loop");
    assert_eq!(resumed.state, ProjectLoopState::Active);
    assert!(resumed.pause_reason.is_none());
    assert!(resumed.pause_detail.is_none());
    assert_eq!(resumed.consecutive_configuration_failures, 0);
    let resumed_claim =
        claim_next(&service, worker, project, at(15), &[CommandKind::RunTask]).await;
    assert_eq!(resumed_claim.command.task_id, Some(queued_task));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn codeless_provider_configuration_failures_pause_loop_without_attempts_or_review() {
    let Some(db) = migrated_test_db_or_skip("p206_codeless_provider_configuration_loop").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-codeless-config@example.test").await;
    let worker = seed_worker(&pool, "p206-codeless-config-worker").await;
    let expired_text = "This ChatGPT sign-in has expired or was revoked. Connect again.";

    // Three code-less recognized provider-auth failures (agent and reviewer sessions) have no
    // upstream `opencode_error_code`: they carry only the normalized configuration marker and the
    // boolean auth flag. They must not spend task/infrastructure attempts or create review
    // decisions, and the third failure pauses the project loop with a re-login reason.
    let auth_project = seed_project(
        &pool,
        "p206-codeless-provider-auth",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    for index in 0..3_i64 {
        let task_id = create_task(
            &service,
            auth_project,
            account,
            TaskKind::Implementation,
            &format!("Code-less provider auth failure {index}"),
            at(index * 2),
        )
        .await;
        let claimed = claim_next(
            &service,
            worker,
            auth_project,
            at(index * 2 + 1),
            &[CommandKind::RunTask],
        )
        .await;
        if index == 1 {
            let mut result = approve_result(&format!("atrium/task-{task_id}"), "verify.sh");
            result.reviewer = Some(ReviewerOutcome {
                verdict: None,
                findings: Vec::new(),
                feedback: None,
                summary: None,
                failure: Some(CommandError {
                    code: "reviewer_config_failed".to_owned(),
                    classification: ProtocolFailureClass::Infrastructure,
                    retryable: false,
                    message: format!("Reviewer was unavailable: {expired_text}"),
                    details: serde_json::Map::from_iter([
                        ("stage".to_owned(), json!("reviewer")),
                        (
                            "configuration_error_code".to_owned(),
                            json!("provider.auth"),
                        ),
                        ("provider_auth_required".to_owned(), json!(true)),
                    ]),
                }),
                session_id: Some("rev_codeless_provider_auth".to_owned()),
                model: None,
            });
            complete_run_task(
                &service,
                &hook,
                &claimed,
                CommandCompletionStatus::Succeeded,
                Some(result),
                None,
                Some(sample_usage()),
                Vec::new(),
                at(index * 2 + 2),
            )
            .await
            .expect("code-less reviewer provider auth completion");
        } else {
            let details = serde_json::Map::from_iter([
                ("stage".to_owned(), json!("agent")),
                (
                    "configuration_error_code".to_owned(),
                    json!("provider.auth"),
                ),
                ("provider_auth_required".to_owned(), json!(true)),
            ]);
            let error = CommandError {
                code: "opencode_config_invalid".to_owned(),
                classification: ProtocolFailureClass::Infrastructure,
                retryable: false,
                message: format!("OpenCode agent failed: {expired_text}"),
                details: details.clone(),
            };
            let mut result = approve_result(&format!("atrium/task-{task_id}"), "verify.sh");
            result.verify = None;
            result.reviewer = None;
            result.agent = None;
            result.failure = Some(RunTaskFailure {
                reason: atrium_contracts::domain::FailureReason::ConfigurationFailed,
                classification: ProtocolFailureClass::Infrastructure,
                retryable: false,
                message: format!("OpenCode agent failed: {expired_text}"),
                diagnostics: details,
            });
            complete_run_task(
                &service,
                &hook,
                &claimed,
                CommandCompletionStatus::Failed,
                Some(result),
                Some(error),
                None,
                Vec::new(),
                at(index * 2 + 2),
            )
            .await
            .expect("code-less agent provider auth completion");
        }
        let (status, attention, attempts, infra, streak, signature) =
            task_counter_row(&pool, task_id).await;
        assert_eq!(status, "blocked", "auth task {index}");
        assert_eq!(
            attention.as_deref(),
            Some("provider_auth_required"),
            "auth task {index}"
        );
        assert_eq!((attempts, infra, streak), (0, 0, 0), "auth task {index}");
        assert_eq!(signature, None, "auth task {index}");
        let decisions: i64 =
            sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
                .bind(task_id)
                .fetch_one(&pool)
                .await
                .expect("code-less auth review decisions");
        assert_eq!(decisions, 0, "no fake review rejection on task {index}");
        let expected_gate = if index < 2 {
            (
                "active".to_owned(),
                None,
                None,
                i32::try_from(index).expect("task index") + 1,
            )
        } else {
            (
                "paused".to_owned(),
                Some("provider_auth_required".to_owned()),
                Some(String::new()),
                3,
            )
        };
        let gate = loop_gate_row(&pool, auth_project).await;
        assert_eq!(gate.0, expected_gate.0, "auth loop state after {index}");
        assert_eq!(
            gate.1, expected_gate.1,
            "auth loop pause reason after {index}"
        );
        assert_eq!(gate.3, expected_gate.3, "auth loop count after {index}");
        if index == 2 {
            let detail = gate.2.expect("auth pause detail");
            assert!(detail.contains("Connect again"), "{detail}");
            assert!(detail.contains("No task attempt was consumed"), "{detail}");
        } else {
            assert!(gate.2.is_none(), "auth loop must stay active after {index}");
        }
    }
    let auth_queued = create_task(
        &service,
        auth_project,
        account,
        TaskKind::Implementation,
        "Queued after code-less auth pause",
        at(20),
    )
    .await;
    assert!(
        service
            .claim_next(&ClaimContext {
                worker_id: worker,
                allowed_project_ids: vec![auth_project],
                supported_kinds: vec![CommandKind::RunTask],
                available_slots: 1,
                now: at(21),
            })
            .await
            .expect("claim after code-less auth pause")
            .is_none(),
        "paused auth loop must not claim new work"
    );
    let auth_queued_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(auth_queued)
            .fetch_one(&pool)
            .await
            .expect("queued auth task");
    assert_eq!(auth_queued_row.get::<String, _>("status"), "ready");
    assert_eq!(auth_queued_row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(auth_queued_row.get::<i32, _>("infra_attempts"), 0);

    // Three code-less recognized provider-config failures (no upstream code, normalized
    // `configuration_error_code=provider.config`) pause the loop with the configuration reason.
    let config_project = seed_project(
        &pool,
        "p206-codeless-provider-config",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    for index in 0..3_i64 {
        let task_id = create_task(
            &service,
            config_project,
            account,
            TaskKind::Implementation,
            &format!("Code-less provider config failure {index}"),
            at(index * 2),
        )
        .await;
        let claimed = claim_next(
            &service,
            worker,
            config_project,
            at(index * 2 + 1),
            &[CommandKind::RunTask],
        )
        .await;
        let details = serde_json::Map::from_iter([
            ("stage".to_owned(), json!("agent")),
            (
                "configuration_error_code".to_owned(),
                json!("provider.config"),
            ),
        ]);
        let error = CommandError {
            code: "opencode_config_invalid".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: false,
            message: "OpenCode agent failed: Provider is not configured.".to_owned(),
            details: details.clone(),
        };
        let mut result = approve_result(&format!("atrium/task-{task_id}"), "verify.sh");
        result.verify = None;
        result.reviewer = None;
        result.agent = None;
        result.failure = Some(RunTaskFailure {
            reason: atrium_contracts::domain::FailureReason::ConfigurationFailed,
            classification: ProtocolFailureClass::Infrastructure,
            retryable: false,
            message: "OpenCode agent failed: Provider is not configured.".to_owned(),
            diagnostics: details,
        });
        complete_run_task(
            &service,
            &hook,
            &claimed,
            CommandCompletionStatus::Failed,
            Some(result),
            Some(error),
            None,
            Vec::new(),
            at(index * 2 + 2),
        )
        .await
        .expect("code-less provider config completion");
        let (status, attention, attempts, infra, streak, signature) =
            task_counter_row(&pool, task_id).await;
        assert_eq!(status, "blocked", "config task {index}");
        assert_eq!(
            attention.as_deref(),
            Some("configuration_failed"),
            "config task {index}"
        );
        assert_eq!((attempts, infra, streak), (0, 0, 0), "config task {index}");
        assert_eq!(signature, None, "config task {index}");
        let decisions: i64 =
            sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
                .bind(task_id)
                .fetch_one(&pool)
                .await
                .expect("code-less config review decisions");
        assert_eq!(
            decisions, 0,
            "no fake review rejection on config task {index}"
        );
    }
    let (state, pause_reason, pause_detail, count) = loop_gate_row(&pool, config_project).await;
    assert_eq!(state, "paused");
    assert_eq!(pause_reason.as_deref(), Some("configuration_failed"));
    assert_eq!(count, 3);
    let detail = pause_detail.expect("code-less provider config pause detail");
    assert!(detail.contains("provider configuration"), "{detail}");
    assert!(detail.contains("No task attempt was consumed"), "{detail}");

    // Ordinary project-local configuration errors (no provider marker, no upstream provider code)
    // never increment or trip the global configuration gate even when three occur in a row.
    let local_project = seed_project(
        &pool,
        "p206-codeless-local-config-negative",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    for index in 0..3_i64 {
        let task_id = create_task(
            &service,
            local_project,
            account,
            TaskKind::Implementation,
            &format!("Local config failure {index}"),
            at(30 + index * 2),
        )
        .await;
        let claimed = claim_next(
            &service,
            worker,
            local_project,
            at(31 + index * 2),
            &[CommandKind::RunTask],
        )
        .await;
        let details = serde_json::Map::from_iter([("stage".to_owned(), json!("agent"))]);
        let error = CommandError {
            code: "opencode_config_invalid".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: false,
            message: "OpenCode agent failed: local adapter configuration is invalid".to_owned(),
            details: details.clone(),
        };
        let mut result = approve_result(&format!("atrium/task-{task_id}"), "verify.sh");
        result.verify = None;
        result.reviewer = None;
        result.agent = None;
        result.failure = Some(RunTaskFailure {
            reason: atrium_contracts::domain::FailureReason::ConfigurationFailed,
            classification: ProtocolFailureClass::Infrastructure,
            retryable: false,
            message: "OpenCode agent failed: local adapter configuration is invalid".to_owned(),
            diagnostics: details,
        });
        complete_run_task(
            &service,
            &hook,
            &claimed,
            CommandCompletionStatus::Failed,
            Some(result),
            Some(error),
            None,
            Vec::new(),
            at(32 + index * 2),
        )
        .await
        .expect("local config completion");
        let (status, attention, attempts, infra, streak, signature) =
            task_counter_row(&pool, task_id).await;
        assert_eq!(status, "blocked", "local task {index}");
        assert_eq!(
            attention.as_deref(),
            Some("configuration_failed"),
            "local task {index}"
        );
        assert_eq!((attempts, infra, streak), (0, 0, 0), "local task {index}");
        assert_eq!(signature, None, "local task {index}");
    }
    assert_eq!(
        loop_gate_row(&pool, local_project).await,
        ("active".to_owned(), None, None, 0)
    );
    let local_claimable = create_task(
        &service,
        local_project,
        account,
        TaskKind::Implementation,
        "Still claimable after local config failures",
        at(40),
    )
    .await;
    let local_claim = claim_next(
        &service,
        worker,
        local_project,
        at(41),
        &[CommandKind::RunTask],
    )
    .await;
    assert_eq!(local_claim.command.task_id, Some(local_claimable));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn repeated_provider_config_failures_pause_loop_with_configuration_reason() {
    let Some(db) = migrate_or_skip().await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-provider-config@example.test").await;
    let project = seed_project(
        &pool,
        "p206-provider-config",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-provider-config-worker").await;

    for index in 0..3_i64 {
        let task_id = create_task(
            &service,
            project,
            account,
            TaskKind::Implementation,
            &format!("Provider config failure {index}"),
            at(index * 2),
        )
        .await;
        let claimed = claim_next(
            &service,
            worker,
            project,
            at(index * 2 + 1),
            &[CommandKind::RunTask],
        )
        .await;
        let mut result = approve_result(&format!("atrium/task-{task_id}"), "verify.sh");
        result.verify = None;
        result.reviewer = None;
        result.agent = None;
        result.failure = Some(RunTaskFailure {
            reason: atrium_contracts::domain::FailureReason::OpencodeFailed,
            classification: ProtocolFailureClass::Task,
            retryable: false,
            message: "OpenCode agent failed: Provider is not configured.".to_owned(),
            diagnostics: serde_json::Map::from_iter([(
                "opencode_error_code".to_owned(),
                json!("provider.config"),
            )]),
        });
        let error = CommandError {
            code: "opencode_config_invalid".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: false,
            message: "OpenCode agent failed: Provider is not configured.".to_owned(),
            details: serde_json::Map::from_iter([(
                "opencode_error_code".to_owned(),
                json!("provider.config"),
            )]),
        };
        complete_run_task(
            &service,
            &hook,
            &claimed,
            CommandCompletionStatus::Failed,
            Some(result),
            Some(error),
            None,
            Vec::new(),
            at(index * 2 + 2),
        )
        .await
        .expect("provider config completion");
        let (status, attention, attempts, infra, streak, signature) =
            task_counter_row(&pool, task_id).await;
        assert_eq!(status, "blocked");
        assert_eq!(attention.as_deref(), Some("configuration_failed"));
        assert_eq!((attempts, infra, streak), (0, 0, 0));
        assert_eq!(signature, None);
        let decisions: i64 =
            sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
                .bind(task_id)
                .fetch_one(&pool)
                .await
                .expect("provider config review decisions");
        assert_eq!(decisions, 0);
        let run =
            sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
                .bind(claimed.run.as_ref().expect("run").id)
                .fetch_one(&pool)
                .await
                .expect("provider config run");
        assert_eq!(
            run.get::<Option<String>, _>("failure_class").as_deref(),
            Some("configuration")
        );
        assert_eq!(
            run.get::<Option<String>, _>("failure_reason").as_deref(),
            Some("configuration_failed")
        );
    }

    let (state, pause_reason, pause_detail, count) = loop_gate_row(&pool, project).await;
    assert_eq!(state, "paused");
    assert_eq!(pause_reason.as_deref(), Some("configuration_failed"));
    assert_eq!(count, 3);
    let detail = pause_detail.expect("provider config pause detail");
    assert!(detail.contains("provider configuration"), "{detail}");
    assert!(detail.contains("No task attempt was consumed"), "{detail}");
    let event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id = $1 AND type = 'loop.updated' \
         AND payload->>'pause_reason' = 'configuration_failed' LIMIT 1",
    )
    .bind(project)
    .fetch_optional(&pool)
    .await
    .expect("provider config loop event");
    let event = event.expect("loop pause event");
    assert_eq!(event["state"], "paused");
    assert_eq!(event["reason"], "configuration_failed");
    assert!(
        event["next_step"]
            .as_str()
            .is_some_and(|step| step.contains("provider configuration"))
    );

    let queued_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Queued after provider config pause",
        at(10),
    )
    .await;
    let claim = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: at(11),
        })
        .await
        .expect("claim after provider config pause");
    assert!(claim.is_none());
    let queued_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(queued_task)
            .fetch_one(&pool)
            .await
            .expect("queued task");
    assert_eq!(queued_row.get::<String, _>("status"), "ready");
    assert_eq!(queued_row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(queued_row.get::<i32, _>("infra_attempts"), 0);

    db.cleanup().await.expect("cleanup");
}

async fn migrate_or_skip() -> Option<support::db::TestDatabase> {
    migrated_test_db_or_skip("p206_provider_config_loop").await
}

#[tokio::test]
async fn ordinary_failures_and_local_config_do_not_trip_global_configuration_gate() {
    let Some(db) = migrated_test_db_or_skip("p206_global_configuration_gate_negative").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-config-negative@example.test").await;
    let verify_project = seed_project(
        &pool,
        "p206-config-negative-verify",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let agent_project = seed_project(
        &pool,
        "p206-config-negative-agent",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let reviewer_project = seed_project(
        &pool,
        "p206-config-negative-reviewer",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-config-negative-worker").await;

    // A verify failure whose output contains provider auth phrases is still task-attributable:
    // freeform verify output is never an upstream provider diagnostic.
    let verify_task = create_task(
        &service,
        verify_project,
        account,
        TaskKind::Implementation,
        "Verify output mentions auth",
        at(0),
    )
    .await;
    let verify_claim = claim_next(
        &service,
        worker,
        verify_project,
        at(1),
        &[CommandKind::RunTask],
    )
    .await;
    complete_run_task(
        &service,
        &hook,
        &verify_claim,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "verify.sh",
            "This ChatGPT sign-in has expired or was revoked. Connect again. provider.auth authentication failed",
        )),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .expect("verify failure completion");
    let (status, attention, attempts, infra, streak, signature) =
        task_counter_row(&pool, verify_task).await;
    assert_eq!(status, "ready");
    assert_eq!(attention, None);
    assert_eq!((attempts, infra), (1, 0));
    assert_eq!(streak, 1);
    assert!(signature.is_some());
    let verify_decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(verify_task)
            .fetch_one(&pool)
            .await
            .expect("verify review decisions");
    assert_eq!(
        verify_decisions, 1,
        "real task failure keeps review history"
    );
    assert_eq!(
        loop_gate_row(&pool, verify_project).await,
        ("active".to_owned(), None, None, 0)
    );

    // An agent failure mentioning generic auth words without structured upstream diagnostics stays
    // task-attributable and creates the normal review decision/signature.
    let agent_task = create_task(
        &service,
        agent_project,
        account,
        TaskKind::Implementation,
        "Agent message mentions auth",
        at(4),
    )
    .await;
    let agent_claim = claim_next(
        &service,
        worker,
        agent_project,
        at(5),
        &[CommandKind::RunTask],
    )
    .await;
    let mut agent_result = approve_result(&format!("atrium/task-{agent_task}"), "verify.sh");
    agent_result.verify = None;
    agent_result.reviewer = None;
    agent_result.agent = None;
    let expired_text = "This ChatGPT sign-in has expired or was revoked. Connect again.";
    agent_result.failure = Some(RunTaskFailure {
        reason: atrium_contracts::domain::FailureReason::OpencodeFailed,
        classification: ProtocolFailureClass::Task,
        retryable: false,
        message: format!("OpenCode agent failed: {expired_text}"),
        diagnostics: serde_json::Map::new(),
    });
    let agent_error = CommandError {
        code: "opencode_failed".to_owned(),
        classification: ProtocolFailureClass::Task,
        retryable: false,
        message: format!("OpenCode agent failed: {expired_text}"),
        details: serde_json::Map::new(),
    };
    complete_run_task(
        &service,
        &hook,
        &agent_claim,
        CommandCompletionStatus::Failed,
        Some(agent_result),
        Some(agent_error),
        None,
        Vec::new(),
        at(6),
    )
    .await
    .expect("agent failure completion");
    let (status, attention, attempts, infra, streak, signature) =
        task_counter_row(&pool, agent_task).await;
    assert_eq!(status, "ready");
    assert_eq!(attention, None);
    assert_eq!((attempts, infra), (1, 0));
    assert_eq!(streak, 1);
    assert!(signature.is_some());
    let agent_decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(agent_task)
            .fetch_one(&pool)
            .await
            .expect("agent review decisions");
    assert_eq!(agent_decisions, 1);
    assert_eq!(
        loop_gate_row(&pool, agent_project).await,
        ("active".to_owned(), None, None, 0)
    );

    // A non-auth reviewer configuration failure stays local (reviewer_config_failed) and does not
    // touch the global provider configuration counter.
    let reviewer_task = create_task(
        &service,
        reviewer_project,
        account,
        TaskKind::Implementation,
        "Reviewer config failure",
        at(8),
    )
    .await;
    let reviewer_claim = claim_next(
        &service,
        worker,
        reviewer_project,
        at(9),
        &[CommandKind::RunTask],
    )
    .await;
    let mut reviewer_result = approve_result(&format!("atrium/task-{reviewer_task}"), "verify.sh");
    reviewer_result.reviewer = Some(ReviewerOutcome {
        verdict: None,
        findings: Vec::new(),
        feedback: None,
        summary: None,
        failure: Some(CommandError {
            code: "reviewer_config_failed".to_owned(),
            classification: ProtocolFailureClass::Task,
            retryable: false,
            message: "Reviewer was unavailable: This ChatGPT sign-in has expired or was revoked. Connect again."
                .to_owned(),
            details: serde_json::Map::new(),
        }),
        session_id: None,
        model: None,
    });
    complete_run_task(
        &service,
        &hook,
        &reviewer_claim,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_result),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(10),
    )
    .await
    .expect("reviewer config completion");
    let (status, attention, attempts, infra, streak, signature) =
        task_counter_row(&pool, reviewer_task).await;
    assert_eq!(status, "blocked");
    assert_eq!(attention.as_deref(), Some("reviewer_config_failed"));
    assert_eq!((attempts, infra, streak), (0, 0, 0));
    assert_eq!(signature, None);
    assert_eq!(
        loop_gate_row(&pool, reviewer_project).await,
        ("active".to_owned(), None, None, 0)
    );

    // Repeated project-local configuration errors (missing verify_command) block each task but do
    // not increment or trip the global provider configuration gate.
    let local_project = seed_project(
        &pool,
        "p206-local-config-negative",
        account,
        "full_autonomy",
        None,
        "dev",
    )
    .await;
    for index in 0..3_i64 {
        let task_id = create_task(
            &service,
            local_project,
            account,
            TaskKind::Implementation,
            &format!("Local config failure {index}"),
            at(20 + index * 2),
        )
        .await;
        let claimed = claim_next(
            &service,
            worker,
            local_project,
            at(21 + index * 2),
            &[CommandKind::RunTask],
        )
        .await;
        complete_run_task(
            &service,
            &hook,
            &claimed,
            CommandCompletionStatus::Succeeded,
            Some(approve_result(
                &format!("atrium/task-{task_id}"),
                "verify.sh",
            )),
            None,
            Some(sample_usage()),
            Vec::new(),
            at(22 + index * 2),
        )
        .await
        .expect("local config completion");
        let (status, attention, attempts, infra, streak, signature) =
            task_counter_row(&pool, task_id).await;
        assert_eq!(status, "blocked");
        assert_eq!(attention.as_deref(), Some("configuration_failed"));
        assert_eq!((attempts, infra, streak), (0, 0, 0));
        assert_eq!(signature, None);
    }
    assert_eq!(
        loop_gate_row(&pool, local_project).await,
        ("active".to_owned(), None, None, 0)
    );
    // The loop is still active: a new task can be claimed normally.
    let claimable_task = create_task(
        &service,
        local_project,
        account,
        TaskKind::Implementation,
        "Still claimable after local config failures",
        at(30),
    )
    .await;
    let local_claim = claim_next(
        &service,
        worker,
        local_project,
        at(31),
        &[CommandKind::RunTask],
    )
    .await;
    assert_eq!(local_claim.command.kind, CommandKind::RunTask);
    assert_eq!(local_claim.command.task_id, Some(claimable_task));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn successful_run_resets_global_configuration_failure_streak() {
    let Some(db) = migrated_test_db_or_skip("p206_global_configuration_streak_reset").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-config-reset@example.test").await;
    let project = seed_project(
        &pool,
        "p206-config-reset",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-config-reset-worker").await;
    let message = "This ChatGPT sign-in has expired or was revoked. Connect again.";

    for index in 0..2_i64 {
        let task_id = create_task(
            &service,
            project,
            account,
            TaskKind::Implementation,
            &format!("Auth failure {index}"),
            at(index * 2),
        )
        .await;
        let claimed = claim_next(
            &service,
            worker,
            project,
            at(index * 2 + 1),
            &[CommandKind::RunTask],
        )
        .await;
        let error = auth_notification_error(message);
        let mut result = provider_auth_result(
            &format!("atrium/task-{task_id}"),
            message,
            atrium_contracts::domain::FailureReason::ConfigurationFailed,
        );
        result.failure.as_mut().expect("failure").diagnostics = error.details.clone();
        complete_run_task(
            &service,
            &hook,
            &claimed,
            CommandCompletionStatus::Failed,
            Some(result),
            Some(error),
            None,
            Vec::new(),
            at(index * 2 + 2),
        )
        .await
        .expect("auth failure completion");
    }
    assert_eq!(
        loop_gate_row(&pool, project).await,
        ("active".to_owned(), None, None, 2)
    );

    // A successful agent/reviewer run resets the consecutive global configuration failure streak.
    let good_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Successful run resets streak",
        at(6),
    )
    .await;
    let good_claim = claim_next(&service, worker, project, at(7), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &good_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(
            &format!("atrium/task-{good_task}"),
            "verify.sh",
        )),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(8),
    )
    .await
    .expect("success completion");
    assert_eq!(
        loop_gate_row(&pool, project).await,
        ("active".to_owned(), None, None, 0)
    );

    // The successful run still owns the project's only programmer until its
    // policy-approved merge is acknowledged. Exercise that release too.
    let merge = claim_next(&service, worker, project, at(9), &[CommandKind::MergeRun]).await;
    assert_eq!(merge.command.run_id, good_claim.command.run_id);
    complete_merge_run(
        &service,
        &hook,
        &merge,
        CommandCompletionStatus::Succeeded,
        Some(MergeRunResult {
            target_branch: "dev".to_owned(),
            task_branch: Some(format!("atrium/task-{good_task}")),
            merge_commit: Some("merge333".to_owned()),
            target_head: Some("merge333".to_owned()),
            merged: true,
            conflict: None,
            failure_reason: None,
            failure: None,
            post_merge_status: Some("merged".to_owned()),
        }),
        None,
        at(10),
    )
    .await
    .expect("complete merge before reusing programmer");
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id=$1", good_task).await,
        "blocked"
    );

    let third_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Auth failure after reset",
        at(10),
    )
    .await;
    let third_claim = claim_next(&service, worker, project, at(11), &[CommandKind::RunTask]).await;
    let error = auth_notification_error(message);
    let mut result = provider_auth_result(
        &format!("atrium/task-{third_task}"),
        message,
        atrium_contracts::domain::FailureReason::ConfigurationFailed,
    );
    result.failure.as_mut().expect("failure").diagnostics = error.details.clone();
    complete_run_task(
        &service,
        &hook,
        &third_claim,
        CommandCompletionStatus::Failed,
        Some(result),
        Some(error),
        None,
        Vec::new(),
        at(12),
    )
    .await
    .expect("post-reset auth failure");
    assert_eq!(
        loop_gate_row(&pool, project).await,
        ("active".to_owned(), None, None, 1)
    );

    db.cleanup().await.expect("cleanup");
}
