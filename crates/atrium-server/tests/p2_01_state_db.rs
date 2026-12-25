//! P2-01 real-PostgreSQL task/run persistence helpers and review decision tests: core enum
//! alignment, optimistic status/revision guards, cycle prevention, artifact/evidence redaction,
//! shared failure classification and review decision persistence/events.

#![allow(clippy::too_many_lines)]

mod support;

use atrium_core::{FailureClass, FailureReason, ReviewVerdict, RunStatus, TaskKind, TaskStatus};
use atrium_server::queue::{
    CreateTaskInput, EventQuery, InsertReviewDecisionInput, QueueActor, QueueError, QueueService,
    ReviewDecisionSource, ReviewDecisionVerdict, RunTransitionInput, TaskListFilter,
    TaskReviewStateInput, TaskTransitionInput, UpdateRunInput, UpdateTaskInput,
};
use serde_json::json;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("fixed timestamp")
}

fn new_id() -> Uuid {
    Uuid::now_v7()
}

async fn seed_project(pool: &PgPool, slug: &str) -> (Uuid, Uuid) {
    let account = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'State Test User')",
    )
    .bind(account)
    .bind(format!("{slug}@example.test"))
    .execute(pool)
    .await
    .expect("insert account");
    let project = new_id();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, $2, $3, $4)")
        .bind(project)
        .bind(format!("Project {slug}"))
        .bind(slug)
        .bind(account)
        .execute(pool)
        .await
        .expect("insert project");
    (account, project)
}

#[tokio::test]
async fn task_helpers_validate_guard_events_and_prevent_parent_cycles() {
    let Some(db) =
        migrated_test_db_or_skip("task_helpers_validate_guard_events_and_prevent_parent_cycles")
            .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let (account, project) = seed_project(&pool, "state-tasks").await;
    let (_, other_project) = seed_project(&pool, "state-tasks-other").await;

    let parent = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: "Parent goal".to_owned(),
            description: Some("Goal description".to_owned()),
            kind: TaskKind::Implementation,
            priority: 5,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: Some("Acceptance".to_owned()),
            retry_guidance: Some("Guidance".to_owned()),
            actor: QueueActor::User(account),
            now: at(0),
        })
        .await
        .expect("create parent");
    assert_eq!(parent.kind, TaskKind::Implementation);
    assert_eq!(parent.status, TaskStatus::Backlog);
    assert_eq!(parent.priority, 5);
    assert_eq!(parent.attempts_used, 0);
    assert_eq!(parent.max_attempts, atrium_core::DEFAULT_MAX_ATTEMPTS);
    assert_eq!(parent.max_attempts, 5);
    assert_eq!(parent.infra_attempts, 0);
    assert_eq!(parent.revision, 1);
    assert_eq!(parent.created_by, Some(account));

    let child = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: Some(parent.id),
            title: "Child task".to_owned(),
            description: None,
            kind: TaskKind::VisualTask,
            priority: 1,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(account),
            now: at(1),
        })
        .await
        .expect("create child");
    assert_eq!(child.parent_id, Some(parent.id));
    assert_eq!(child.kind, TaskKind::VisualTask);

    // Cross-project parent is rejected by the service.
    assert!(matches!(
        service
            .create_task(&CreateTaskInput {
                required_capabilities: Vec::new(),
                team_id: None,
                project_id: other_project,
                parent_id: Some(parent.id),
                title: "Wrong project parent".to_owned(),
                description: None,
                kind: TaskKind::Implementation,
                priority: 0,
                role_key: None,
                acceptance_criteria: None,
                retry_guidance: None,
                actor: QueueActor::User(account),
                now: at(2),
            })
            .await
            .expect_err("cross-project parent"),
        QueueError::Validation(_)
    ));
    assert!(matches!(
        service
            .create_task(&CreateTaskInput {
                required_capabilities: Vec::new(),
                team_id: None,
                project_id: new_id(),
                parent_id: None,
                title: "Missing project".to_owned(),
                description: None,
                kind: TaskKind::Implementation,
                priority: 0,
                role_key: None,
                acceptance_criteria: None,
                retry_guidance: None,
                actor: QueueActor::User(account),
                now: at(2),
            })
            .await
            .expect_err("unknown project"),
        QueueError::NotFound(_)
    ));

    // Update fields with optimistic revision guard and cycle prevention.
    let updated = service
        .update_task(&UpdateTaskInput {
            required_capabilities: None,
            team_id: None,
            task_id: child.id,
            expected_revision: Some(1),
            title: Some("Child task renamed".to_owned()),
            description: Some(Some("New description".to_owned())),
            priority: Some(9),
            parent_id: None,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(account),
            now: at(3),
        })
        .await
        .expect("update child");
    assert_eq!(updated.title, "Child task renamed");
    assert_eq!(updated.description, "New description");
    assert_eq!(updated.priority, 9);
    assert_eq!(updated.revision, 2);
    assert_eq!(updated.updated_by, Some(account));
    assert!(matches!(
        service
            .update_task(&UpdateTaskInput {
                required_capabilities: None,
                team_id: None,
                task_id: child.id,
                expected_revision: Some(1),
                title: Some("Stale".to_owned()),
                description: None,
                priority: None,
                parent_id: None,
                role_key: None,
                acceptance_criteria: None,
                retry_guidance: None,
                actor: QueueActor::User(account),
                now: at(4),
            })
            .await
            .expect_err("stale revision"),
        QueueError::RevisionConflict { current: 2 }
    ));
    assert!(matches!(
        service
            .update_task(&UpdateTaskInput {
                required_capabilities: None,
                team_id: None,
                task_id: parent.id,
                expected_revision: None,
                title: None,
                description: None,
                priority: None,
                parent_id: Some(Some(child.id)),
                role_key: None,
                acceptance_criteria: None,
                retry_guidance: None,
                actor: QueueActor::User(account),
                now: at(4),
            })
            .await
            .expect_err("cycle"),
        QueueError::Conflict(_)
    ));
    assert!(matches!(
        service
            .update_task(&UpdateTaskInput {
                required_capabilities: None,
                team_id: None,
                task_id: parent.id,
                expected_revision: None,
                title: None,
                description: None,
                priority: None,
                parent_id: Some(Some(parent.id)),
                role_key: None,
                acceptance_criteria: None,
                retry_guidance: None,
                actor: QueueActor::User(account),
                now: at(4),
            })
            .await
            .expect_err("self parent"),
        QueueError::Validation(_)
    ));
    assert!(matches!(
        service
            .update_task(&UpdateTaskInput {
                required_capabilities: None,
                team_id: None,
                task_id: parent.id,
                expected_revision: None,
                title: None,
                description: None,
                priority: None,
                parent_id: None,
                role_key: None,
                acceptance_criteria: None,
                retry_guidance: None,
                actor: QueueActor::User(account),
                now: at(4),
            })
            .await
            .expect_err("empty update"),
        QueueError::Validation(_)
    ));

    let listed = service
        .list_tasks(&TaskListFilter {
            team_id: None,
            project_id: project,
            status: Some(TaskStatus::Backlog),
            kind: None,
            parent_id: None,
            limit: Some(10),
        })
        .await
        .expect("list tasks");
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].id, child.id, "higher priority first");
    assert!(matches!(
        service
            .list_tasks(&TaskListFilter {
                project_id: project,
                limit: Some(0),
                ..TaskListFilter::default()
            })
            .await
            .expect_err("invalid limit"),
        QueueError::Validation(_)
    ));

    // Core transition alignment and guards.
    let ready = service
        .transition_task(&TaskTransitionInput {
            task_id: parent.id,
            expected_status: Some(TaskStatus::Backlog),
            expected_revision: Some(1),
            to: TaskStatus::Ready,
            reason: None,
            attempt_budget: None,
            actor: QueueActor::User(account),
            now: at(5),
        })
        .await
        .expect("backlog -> ready");
    assert_eq!(ready.status, TaskStatus::Ready);
    assert_eq!(ready.revision, 2);
    assert!(matches!(
        service
            .transition_task(&TaskTransitionInput {
                task_id: parent.id,
                expected_status: Some(TaskStatus::Backlog),
                expected_revision: None,
                to: TaskStatus::Running,
                reason: None,
                attempt_budget: None,
                actor: QueueActor::User(account),
                now: at(6),
            })
            .await
            .expect_err("stale expected status"),
        QueueError::Conflict(_)
    ));
    assert!(matches!(
        service
            .transition_task(&TaskTransitionInput {
                task_id: parent.id,
                expected_status: None,
                expected_revision: None,
                to: TaskStatus::Done,
                reason: None,
                attempt_budget: None,
                actor: QueueActor::User(account),
                now: at(6),
            })
            .await
            .expect_err("invalid core transition"),
        QueueError::Conflict(_)
    ));
    let running = service
        .transition_task(&TaskTransitionInput {
            task_id: parent.id,
            expected_status: Some(TaskStatus::Ready),
            expected_revision: Some(2),
            to: TaskStatus::Running,
            reason: Some("claimed".to_owned()),
            attempt_budget: Some(atrium_core::AttemptBudget {
                agent_attempts: 1,
                max_attempts: 3,
                infrastructure_attempts: 0,
                max_infrastructure_attempts: 5,
            }),
            actor: QueueActor::Worker(new_id()),
            now: at(7),
        })
        .await
        .expect("ready -> running");
    assert_eq!(running.attempts_used, 1);
    assert_eq!(running.revision, 3);

    let events = service
        .fetch_events(&EventQuery {
            project_id: Some(project),
            event_type: Some("task.status_changed".to_owned()),
            ..EventQuery::default()
        })
        .await
        .expect("task status events");
    assert!(events.iter().any(|event| {
        event.task_id == Some(parent.id)
            && event.payload["from_status"] == "backlog"
            && event.payload["to_status"] == "ready"
    }));
    assert!(events.iter().any(|event| {
        event.task_id == Some(parent.id)
            && event.payload["from_status"] == "ready"
            && event.payload["to_status"] == "running"
    }));

    // Review-gate state helper persists signature/streak/attention/branch/guidance with guard.
    let review_state = service
        .update_task_review_state(&TaskReviewStateInput {
            task_id: parent.id,
            expected_revision: Some(3),
            last_feedback_signature: Some(Some("sig-abc".to_owned())),
            same_signature_streak: Some(2),
            needs_attention_reason: Some(Some("needs human review".to_owned())),
            branch_name: Some(Some("atrium/task-parent".to_owned())),
            retry_guidance: Some(Some("address feedback".to_owned())),
            actor: QueueActor::User(account),
            now: at(8),
        })
        .await
        .expect("update review state");
    assert_eq!(review_state.revision, 4);
    assert_eq!(
        review_state.last_feedback_signature.as_deref(),
        Some("sig-abc")
    );
    assert_eq!(review_state.same_signature_streak, 2);
    assert_eq!(
        review_state.needs_attention_reason.as_deref(),
        Some("needs human review")
    );
    assert_eq!(
        review_state.branch_name.as_deref(),
        Some("atrium/task-parent")
    );
    assert_eq!(
        review_state.retry_guidance.as_deref(),
        Some("address feedback")
    );
    assert!(matches!(
        service
            .update_task_review_state(&TaskReviewStateInput {
                task_id: parent.id,
                expected_revision: Some(3),
                last_feedback_signature: None,
                same_signature_streak: Some(3),
                needs_attention_reason: None,
                branch_name: None,
                retry_guidance: None,
                actor: QueueActor::User(account),
                now: at(9),
            })
            .await
            .expect_err("stale review state revision"),
        QueueError::RevisionConflict { current: 4 }
    ));
    assert!(matches!(
        service
            .update_task_review_state(&TaskReviewStateInput {
                task_id: parent.id,
                expected_revision: None,
                last_feedback_signature: None,
                same_signature_streak: None,
                needs_attention_reason: None,
                branch_name: None,
                retry_guidance: None,
                actor: QueueActor::User(account),
                now: at(9),
            })
            .await
            .expect_err("empty review state update"),
        QueueError::Validation(_)
    ));
    let review_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'task.review_state_updated' AND target_id = $1",
    )
    .bind(parent.id)
    .fetch_one(&pool)
    .await
    .expect("review state audit");
    assert_eq!(review_audit, 1);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn run_helpers_persist_core_classification_evidence_redaction_and_review_decisions() {
    let Some(db) = migrated_test_db_or_skip(
        "run_helpers_persist_core_classification_evidence_redaction_and_review_decisions",
    )
    .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let (account, project) = seed_project(&pool, "state-runs").await;
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: "Run helper task".to_owned(),
            description: None,
            kind: TaskKind::Implementation,
            priority: 0,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(account),
            now: at(0),
        })
        .await
        .expect("create task");
    let run_id = new_id();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status) VALUES ($1, $2, 1, 'starting')",
    )
    .bind(run_id)
    .bind(task.id)
    .execute(&pool)
    .await
    .expect("insert run");

    let running = service
        .transition_run(&RunTransitionInput {
            run_id,
            expected_status: Some(RunStatus::Starting),
            expected_revision: Some(1),
            to: RunStatus::Running,
            failure_reason: None,
            failure_feedback: None,
            failure_message: None,
            actor: QueueActor::Worker(new_id()),
            now: at(1),
        })
        .await
        .expect("starting -> running");
    assert_eq!(running.status, RunStatus::Running);
    assert_eq!(running.revision, 2);
    assert!(matches!(
        service
            .transition_run(&RunTransitionInput {
                run_id,
                expected_status: None,
                expected_revision: None,
                to: RunStatus::Running,
                failure_reason: None,
                failure_feedback: None,
                failure_message: None,
                actor: QueueActor::Worker(new_id()),
                now: at(2),
            })
            .await
            .expect_err("same status invalid"),
        QueueError::Conflict(_)
    ));

    // VerifyFailed with an MSBuild lock marker is reclassified infrastructure by atrium-core.
    let verify_output = format!(
        "error MSB3026: could not copy password=TEST_VerifySecretPassword {}",
        "x".repeat(crate::adversarial_long_output_len())
    );
    let failed = service
        .transition_run(&RunTransitionInput {
            run_id,
            expected_status: Some(RunStatus::Running),
            expected_revision: Some(2),
            to: RunStatus::Failed,
            failure_reason: Some(FailureReason::VerifyFailed),
            failure_feedback: Some("error MSB3026: file locked".to_owned()),
            failure_message: Some(verify_output),
            actor: QueueActor::Worker(new_id()),
            now: at(3),
        })
        .await
        .expect("running -> failed");
    assert_eq!(failed.status, RunStatus::Failed);
    assert_eq!(failed.failure_class, Some(FailureClass::Infrastructure));
    assert_eq!(failed.failure_reason, Some(FailureReason::VerifyFailed));
    assert_eq!(failed.finished_at, Some(at(3)));
    let stored_output = failed.verify_output.clone().expect("verify output stored");
    assert!(stored_output.chars().count() <= atrium_server::queue::MAX_VERIFY_OUTPUT_CHARS);
    assert!(stored_output.contains("[REDACTED]"));
    assert!(!stored_output.contains("TEST_VerifySecretPassword"));

    // Evidence/usage update and redaction with revision guard.
    let updated = service
        .update_run(&UpdateRunInput {
            run_id,
            expected_revision: Some(3),
            branch_name: Some(Some("atrium/task-state-runs".to_owned())),
            base_branch: Some(Some("dev".to_owned())),
            base_commit: Some(Some("abc123".to_owned())),
            head_commit: Some(Some("def456".to_owned())),
            merge_commit: Some(None),
            verify_command: Some(Some("cargo test --locked".to_owned())),
            verify_exit_code: Some(Some(1)),
            verify_output: Some(Some("output password=TEST_UpdateSecret".to_owned())),
            tokens_in: Some(1200),
            tokens_out: Some(300),
            cost_usd: Some(0.25),
            started_at: Some(at(1)),
            finished_at: Some(at(3)),
            actor: QueueActor::Worker(new_id()),
            now: at(4),
        })
        .await
        .expect("update run evidence");
    assert_eq!(
        updated.branch_name.as_deref(),
        Some("atrium/task-state-runs")
    );
    assert_eq!(updated.base_branch.as_deref(), Some("dev"));
    assert_eq!(updated.verify_exit_code, Some(1));
    assert_eq!(updated.tokens_in, Some(1200));
    assert_eq!(updated.tokens_out, Some(300));
    assert_eq!(updated.cost_usd, Some(0.25));
    assert_eq!(
        updated.verify_output.as_deref(),
        Some("output password=[REDACTED]")
    );
    assert_eq!(updated.revision, 4);
    assert!(matches!(
        service
            .update_run(&UpdateRunInput {
                run_id,
                expected_revision: Some(3),
                branch_name: None,
                base_branch: None,
                base_commit: None,
                head_commit: None,
                merge_commit: None,
                verify_command: None,
                verify_exit_code: None,
                verify_output: None,
                tokens_in: None,
                tokens_out: None,
                cost_usd: None,
                started_at: None,
                finished_at: None,
                actor: QueueActor::System,
                now: at(5),
            })
            .await
            .expect_err("stale update revision"),
        QueueError::RevisionConflict { current: 4 }
    ));
    assert!(matches!(
        service
            .update_run(&UpdateRunInput {
                run_id,
                expected_revision: None,
                branch_name: None,
                base_branch: None,
                base_commit: None,
                head_commit: None,
                merge_commit: None,
                verify_command: None,
                verify_exit_code: None,
                verify_output: None,
                tokens_in: Some(-1),
                tokens_out: None,
                cost_usd: None,
                started_at: None,
                finished_at: None,
                actor: QueueActor::System,
                now: at(5),
            })
            .await
            .expect_err("negative tokens"),
        QueueError::Validation(_)
    ));
    assert!(matches!(
        service
            .transition_run(&RunTransitionInput {
                run_id,
                expected_status: None,
                expected_revision: None,
                to: RunStatus::Running,
                failure_reason: None,
                failure_feedback: None,
                failure_message: None,
                actor: QueueActor::System,
                now: at(5),
            })
            .await
            .expect_err("terminal run transition"),
        QueueError::Conflict(_)
    ));

    // Review decisions: validation, persistence, events and listing.
    assert!(matches!(
        service
            .insert_review_decision(&InsertReviewDecisionInput {
                run_id,
                task_id: task.id,
                source: ReviewDecisionSource::Human,
                actor_account_id: None,
                verdict: ReviewDecisionVerdict::Approve,
                feedback: None,
                feedback_signature: None,
                findings: json!([]),
                policy_snapshot: json!({}),
                actor: QueueActor::System,
                now: at(6),
            })
            .await
            .expect_err("human without account"),
        QueueError::Validation(_)
    ));
    assert!(matches!(
        service
            .insert_review_decision(&InsertReviewDecisionInput {
                run_id,
                task_id: new_id(),
                source: ReviewDecisionSource::System,
                actor_account_id: None,
                verdict: ReviewDecisionVerdict::Approve,
                feedback: None,
                feedback_signature: None,
                findings: json!([]),
                policy_snapshot: json!({}),
                actor: QueueActor::System,
                now: at(6),
            })
            .await
            .expect_err("task mismatch"),
        QueueError::Validation(_)
    ));
    let reviewer = service
        .insert_review_decision(&InsertReviewDecisionInput {
            run_id,
            task_id: task.id,
            source: ReviewDecisionSource::ReviewerAgent,
            actor_account_id: None,
            verdict: ReviewDecisionVerdict::RequestChanges,
            feedback: Some("please fix password=TEST_ReviewSecret".to_owned()),
            feedback_signature: Some("abc123".to_owned()),
            findings: json!([{"file": "src/lib.rs", "severity": "major", "message": "fix"}]),
            policy_snapshot: json!({"review_policy": "human_approval", "secret": "TEST_PolicySecret"}),
            actor: QueueActor::Agent(new_id()),
            now: at(7),
        })
        .await
        .expect("reviewer decision");
    assert_eq!(reviewer.verdict, ReviewDecisionVerdict::RequestChanges);
    assert_eq!(
        reviewer.feedback.as_deref(),
        Some("please fix password=[REDACTED]")
    );
    assert_eq!(reviewer.policy_snapshot["secret"], "[REDACTED]");
    let serialized = format!("{:?} {}", reviewer.feedback, reviewer.policy_snapshot);
    assert!(!serialized.contains("TEST_ReviewSecret"));
    assert!(!serialized.contains("TEST_PolicySecret"));
    let human = service
        .insert_review_decision(&InsertReviewDecisionInput {
            run_id,
            task_id: task.id,
            source: ReviewDecisionSource::Human,
            actor_account_id: Some(account),
            verdict: ReviewDecisionVerdict::Approve,
            feedback: Some("looks good".to_owned()),
            feedback_signature: None,
            findings: json!([]),
            policy_snapshot: json!({"review_policy": "human_approval"}),
            actor: QueueActor::User(account),
            now: at(8),
        })
        .await
        .expect("human decision");
    assert_eq!(human.source, ReviewDecisionSource::Human);
    assert_eq!(human.actor_account_id, Some(account));
    let decisions = service
        .list_review_decisions_for_run(run_id)
        .await
        .expect("list decisions");
    assert_eq!(decisions.len(), 2);
    assert_eq!(decisions[0].id, reviewer.id);
    assert_eq!(decisions[1].id, human.id);
    let review_events = service
        .fetch_events(&EventQuery {
            run_id: Some(run_id),
            event_type: Some("review.decision".to_owned()),
            ..EventQuery::default()
        })
        .await
        .expect("review events");
    assert_eq!(review_events.len(), 2);
    let run_events = service
        .fetch_events(&EventQuery {
            run_id: Some(run_id),
            event_type: Some("run.status_changed".to_owned()),
            ..EventQuery::default()
        })
        .await
        .expect("run status events");
    assert_eq!(run_events.len(), 2);
    assert_eq!(run_events[1].payload["to_status"], "failed");
    assert_eq!(run_events[1].payload["failure_class"], "infrastructure");
    assert_eq!(run_events[1].payload["failure_reason"], "verify_failed");
    let status_in_db: (String, Option<String>, Option<String>) =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(run_id)
            .fetch_one(&pool)
            .await
            .map(|row| {
                (
                    row.get::<String, _>(0),
                    row.get::<Option<String>, _>(1),
                    row.get::<Option<String>, _>(2),
                )
            })
            .expect("read stored run");
    assert_eq!(
        status_in_db,
        (
            "failed".to_owned(),
            Some("infrastructure".to_owned()),
            Some("verify_failed".to_owned())
        )
    );
    // Core ReviewVerdict conversion sanity: review decisions never fabricate a shadow enum.
    assert_eq!(ReviewVerdict::Reject.as_str(), "reject");

    db.cleanup().await.expect("cleanup");
}

fn adversarial_long_output_len() -> usize {
    atrium_server::queue::MAX_VERIFY_OUTPUT_CHARS + 500
}
