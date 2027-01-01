//! A failed run can have a successful verify step. Exercise the actual completion
//! hook, persisted receipts and both read endpoints against the same run.

use super::{
    CommandCompletionStatus, CompleteCommandRequest, Method, OffsetDateTime, QueueService,
    RunTaskResult, StatusCode, TaskKind, TestApp, Uuid, Value, approve_result, claim_task,
    configure_project, json, login, queue_task, seed_account, seed_project, send_json,
};
use crate::{p2_07_support::seed_worker_at, support::db::TestDatabase};
use atrium_contracts::domain::{
    FailureReason, ProtocolFailureClass, ReviewFinding, ReviewFindingSeverity, ReviewVerdict,
};
use atrium_contracts::worker::{CommandError, RunTaskFailure};
use time::Duration;

const EMAIL: &str = "verify-owner@example.test";

struct Receipt {
    db: TestDatabase,
    project: Uuid,
    task: Uuid,
    run: Uuid,
    worker: Uuid,
}

impl Receipt {
    async fn record(edit: impl FnOnce(&mut RunTaskResult) -> Option<CommandError>) -> Self {
        let db = TestDatabase::create_migrated().await.expect("PostgreSQL");
        let app = TestApp::new(&db, 4096);
        let pool = db.pool();
        let owner = seed_account(pool, EMAIL, "owner").await;
        let project = seed_project(pool, "verify-results", owner).await;
        configure_project(pool, project, "human_approval", "verify.sh").await;
        let service = QueueService::new(pool.clone());
        let now = OffsetDateTime::now_utc() - Duration::seconds(5);
        let task = queue_task(
            &service,
            project,
            owner,
            TaskKind::Implementation,
            "Work",
            now,
        )
        .await;
        let worker = seed_worker_at(pool, "verify-worker", now).await;
        let claim = claim_task(&service, worker, project, now + Duration::seconds(1)).await;
        let run = claim.run.as_ref().unwrap().id;
        // Only the reviewer uses OpenAI. Owner notification must select the failed role.
        sqlx::query(
            "UPDATE runs SET dispatched_model='fixture/builder', \
                     dispatched_reviewer_model='openai/reviewer' WHERE id=$1",
        )
        .bind(run)
        .execute(pool)
        .await
        .unwrap();
        let mut result = approve_result(&format!("atrium/task-{task}"));
        let error = edit(&mut result);
        let finished = now + Duration::seconds(2);
        let request = CompleteCommandRequest {
            command_id: claim.command.id,
            worker_id: worker,
            lease_id: claim.lease_id,
            lease_token: claim.lease_token,
            idempotency_key: Some(claim.command.idempotency_key),
            status: if error.is_some() {
                CommandCompletionStatus::Failed
            } else {
                CommandCompletionStatus::Succeeded
            },
            result: Some(json!(result)),
            error: error.map(|error| json!(error)),
            usage: None,
            artifacts: Vec::new(),
            started_at: claim.command.started_at,
            finished_at: Some(finished),
            now: finished,
        };
        for _ in 0..2 {
            service
                .complete_command(&request, app.state.worker_completion_hook())
                .await
                .expect("complete or replay the same receipt");
        }
        Self {
            db,
            project,
            task,
            run,
            worker,
        }
    }

    async fn event(&self, kind: &str) -> Value {
        let rows: Vec<Value> = sqlx::query_scalar(
            "SELECT payload FROM events WHERE run_id=$1 AND type='run.event' \
             AND payload->>'event_type'=$2",
        )
        .bind(self.run)
        .bind(kind)
        .fetch_all(self.db.pool())
        .await
        .unwrap();
        assert_eq!(rows.len(), 1, "{kind} after replay");
        rows.into_iter().next().unwrap()
    }

    async fn output(&self) -> Option<String> {
        sqlx::query_scalar("SELECT verify_output FROM runs WHERE id=$1")
            .bind(self.run)
            .fetch_one(self.db.pool())
            .await
            .unwrap()
    }

    async fn notices(&self) -> Vec<Value> {
        let app = TestApp::new(&self.db, 4096);
        let session = login(&app, EMAIL).await;
        let response = send_json(
            &app,
            Method::GET,
            "/api/v1/me/worker-sign-ins",
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK);
        response.body["items"].as_array().unwrap().clone()
    }

    async fn assert_listings(&self, expected: &Value) {
        let app = TestApp::new(&self.db, 4096);
        let owner = login(&app, EMAIL).await;
        for path in [
            format!("/api/v1/tasks/{}/runs", self.task),
            format!(
                "/api/v1/projects/{}/runs?task_id={}",
                self.project, self.task
            ),
        ] {
            let list = send_json(&app, Method::GET, &path, owner.read_headers(), None).await;
            assert_eq!(list.status, StatusCode::OK, "{path}");
            assert_eq!(list.body["items"].as_array().unwrap().len(), 1);
            assert_eq!(list.body["items"][0]["id"], self.run.to_string());
            for name in ["usage", "usage_status"] {
                assert_eq!(
                    list.body["items"][0].get(name),
                    expected.get(name),
                    "{path}/{name}"
                );
            }
            for name in ["timed_out", "duration_ms", "output_truncated"] {
                assert_eq!(
                    list.body["items"][0].get(format!("verify_{name}")),
                    expected["verify"].get(name),
                    "{path}/{name}"
                );
            }
            assert_eq!(
                list.body["items"][0]["verify_output"], expected["verify"]["output"],
                "{path}"
            );
            assert!(!list.text.contains("TEST_ReviewSecret"));
        }
    }

    async fn evidence(&self) -> Value {
        // Recreate the application to exclude transient in-process state.
        let app = TestApp::new(&self.db, 4096);
        let owner = login(&app, EMAIL).await;
        let url = format!("/api/v1/runs/{}", self.run);
        let detail = send_json(&app, Method::GET, &url, owner.read_headers(), None).await;
        let evidence = send_json(
            &app,
            Method::GET,
            &format!("{url}/evidence"),
            owner.read_headers(),
            None,
        )
        .await;
        assert_eq!(detail.status, StatusCode::OK);
        assert_eq!(evidence.status, StatusCode::OK);
        assert_eq!(detail.body["evidence"], evidence.body);
        for name in ["usage", "usage_status"] {
            assert_eq!(
                detail.body["run"].get(name),
                evidence.body.get(name),
                "detail/{name}"
            );
        }
        assert_eq!(
            detail.body["run"]["verify_output"],
            evidence.body["verify"]["output"]
        );
        for name in ["timed_out", "duration_ms", "output_truncated"] {
            assert_eq!(
                detail.body["run"].get(format!("verify_{name}")),
                evidence.body["verify"].get(name),
                "detail/{name}"
            );
        }
        for response in [&detail, &evidence] {
            assert!(!response.text.contains("TEST_ReviewSecret"));
        }
        evidence.body
    }
}

fn fail(result: &mut RunTaskResult, reason: FailureReason, message: &str) -> CommandError {
    result.reviewer = None;
    result.failure = Some(RunTaskFailure {
        reason,
        classification: ProtocolFailureClass::Infrastructure,
        message: message.to_owned(),
        diagnostics: serde_json::Map::default(),
        retryable: false,
    });
    CommandError {
        code: reason.as_str().to_owned(),
        classification: ProtocolFailureClass::Infrastructure,
        message: message.to_owned(),
        details: serde_json::Map::default(),
        retryable: false,
    }
}

#[tokio::test]
async fn timeout_preserves_partial_verify_output_and_attempt_accounting() {
    let receipt = Receipt::record(|result| {
        let verify = result.verify.as_mut().unwrap();
        verify.timed_out = true;
        verify.exit_code = None;
        verify.duration_ms = 900_023;
        verify.output_truncated = true;
        verify.output = "進捗\npassword=TEST_ReviewSecret\nlast test".to_owned();
        Some(fail(
            result,
            FailureReason::Timeout,
            "Verify exceeded its deadline.",
        ))
    })
    .await;
    let expected = "進捗\npassword=[REDACTED]\nlast test";
    assert_eq!(receipt.output().await.as_deref(), Some(expected));
    let data = receipt.evidence().await;
    assert_eq!(
        data["verify"],
        json!({
            "command": "verify.sh", "timed_out": true, "passed": false,
            "duration_ms": 900_023, "output": expected, "output_truncated": true
        })
    );
    assert_eq!(data["failure"]["reason"], "timeout");
    assert_eq!(data["failure"]["class"], "infrastructure");
    assert_eq!(data["failure"]["message"], "Verify exceeded its deadline.");
    let failure = receipt.event("run.infrastructure_failure").await;
    assert_eq!(failure["attempts_used"], 0);
    assert_eq!(failure["infra_attempts"], 1);
    assert_eq!(failure["outcome"], "auto_takeover");
    assert_eq!(failure["message"], data["failure"]["message"]);
    assert_eq!(
        receipt.event("run.evidence_recorded").await["verify"]["output"],
        expected
    );
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn successful_verify_is_distinct_from_subsequent_reviewer_failure() {
    let receipt = Receipt::record(|result| {
        Some(fail(
            result,
            FailureReason::ReviewerConfigFailed,
            "Reviewer unavailable.",
        ))
    })
    .await;
    assert_eq!(receipt.output().await.as_deref(), Some("tests passed"));
    let data = receipt.evidence().await;
    assert_eq!(
        data["verify"],
        json!({
            "command":"verify.sh", "exit_code":0, "passed":true, "timed_out":false,
            "duration_ms":12, "output":"tests passed", "output_truncated":false
        })
    );
    assert_eq!(data["failure"]["reason"], "reviewer_config_failed");
    assert_eq!(data["failure"]["message"], "Reviewer unavailable.");
    assert_eq!(data["failure"]["provider_auth_required"], false);
    assert_eq!(
        receipt.event("run.configuration_blocked").await["attempt_refunded"],
        true
    );
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn pre_verify_error_has_no_command_output_or_verify_result() {
    let receipt = Receipt::record(|result| {
        result.verify = None;
        Some(fail(
            result,
            FailureReason::ConfigurationFailed,
            "Check the builder configuration.",
        ))
    })
    .await;
    assert_eq!(receipt.output().await, None);
    let data = receipt.evidence().await;
    assert!(data.get("verify").is_none());
    assert_eq!(
        data["failure"]["message"],
        "Check the builder configuration."
    );
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn legacy_compacted_reviewer_failure_uses_structured_outer_diagnostics() {
    let receipt = Receipt::record(|result| {
        // A previous worker could drop both inner copies when fitting the command result.
        let mut error = fail(
            result,
            FailureReason::ReviewerConfigFailed,
            "Review failed.",
        );
        error
            .details
            .insert("configuration_error_code".into(), json!("provider.auth"));
        Some(error)
    })
    .await;
    let reason: String = sqlx::query_scalar("SELECT needs_attention_reason FROM tasks WHERE id=$1")
        .bind(receipt.task)
        .fetch_one(receipt.db.pool())
        .await
        .unwrap();
    assert_eq!(reason, "provider_auth_required");
    let event = receipt.event("run.configuration_blocked").await;
    assert_eq!(event["provider_auth_required"], true);
    assert_eq!(event["attempts_used"], 0);
    let step = event["next_step"].as_str().unwrap().to_lowercase();
    assert!(step.find("unblock").unwrap() < step.find("resume").unwrap());
    let audit: Vec<Value> = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE target_id=$1 AND action='run.configuration_blocked'",
    ).bind(receipt.run).fetch_all(receipt.db.pool()).await.unwrap();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["provider_auth_required"], true);
    let data = receipt.evidence().await;
    assert_eq!(data["failure"]["reason"], "reviewer_config_failed");
    assert_eq!(data["failure"]["provider_auth_required"], true);
    let notices = receipt.notices().await;
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0]["worker_id"], receipt.worker.to_string());
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn event_truncation_is_independent_of_the_successful_verify_result() {
    for len in [8_000, 8_001] {
        let text = format!("{}✓", "ř".repeat(len - 1));
        let receipt = Receipt::record(|result| {
            result.verify.as_mut().unwrap().output.clone_from(&text);
            None
        })
        .await;
        let event = receipt.event("run.evidence_recorded").await;
        assert_eq!(event["verify"]["output_truncated"], len > 8_000);
        assert_eq!(
            event["verify"]["output"].as_str().unwrap().chars().count(),
            8_000
        );
        assert_eq!(receipt.output().await.as_deref(), Some(text.as_str()));
        let data = receipt.evidence().await;
        assert_eq!(data["verify"]["passed"], true);
        assert_eq!(data["verify"]["duration_ms"], 12);
        assert_eq!(data["verify"]["output_truncated"], false);
        assert_eq!(data["verify"]["output"], text);
        assert!(data.get("failure").is_none());
        receipt.db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn compact_event_retains_verify_metadata_and_marks_omitted_output() {
    let receipt = Receipt::record(|result| {
        result.changed_files = (0..180)
            .map(|i| format!("src/{i}/{}.rs", "x".repeat(300)))
            .collect();
        None
    })
    .await;
    let event = receipt.event("run.evidence_recorded").await;
    assert_eq!(event["truncated"], true);
    assert_eq!(event["verify_timed_out"], false);
    assert_eq!(event["verify_exit_code"], 0);
    assert_eq!(event["verify_duration_ms"], 12);
    assert_eq!(event["verify_output_omitted"], true);
    assert_eq!(event["verify_output_truncated"], false);
    assert!(event.get("verify").is_none());
    assert_eq!(receipt.evidence().await["verify"]["output"], "tests passed");
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn compact_stats_cannot_make_the_evidence_event_too_large_for_postgres() {
    let receipt = Receipt::record(|result| {
        let stats = &mut result.agent.as_mut().unwrap().stats;
        stats.insert("samples".into(), json!(vec![1.23e-300; 220]));
        assert!(serde_json::to_vec(stats).unwrap().len() < 4_000);
        None
    })
    .await;
    let event = receipt.event("run.evidence_recorded").await;
    assert_eq!(event["agent"]["stats"]["truncated"], true);
    assert!(event["agent"]["stats"].get("samples").is_none());
    assert_eq!(event["verify"]["output"], "tests passed");
    let retained: i32 = sqlx::query_scalar(
        "SELECT jsonb_array_length(result#>'{result,agent,stats,samples}') FROM worker_commands
         WHERE run_id=$1 AND kind='run_task'",
    )
    .bind(receipt.run)
    .fetch_one(receipt.db.pool())
    .await
    .unwrap();
    assert_eq!(retained, 220);
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn large_reviewer_decision_keeps_the_full_signature_and_human_evidence_gate() {
    let findings = (1..=40)
        .map(|line| ReviewFinding {
            file: "src/lib.rs".into(),
            line: Some(line),
            severity: ReviewFindingSeverity::Major,
            message: format!(
                "{}{} {line}",
                if line == 40 {
                    "[requires_human_evidence] "
                } else {
                    ""
                },
                "🚦".repeat(1_000)
            ),
        })
        .collect::<Vec<_>>();
    let bytes = serde_json::to_vec(&findings).unwrap().len();
    assert!((131_073..240_000).contains(&bytes));
    for verdict in [ReviewVerdict::Reject, ReviewVerdict::Approve] {
        let receipt = Receipt::record(|result| {
            let reviewer = result.reviewer.as_mut().unwrap();
            reviewer.verdict = Some(verdict);
            reviewer.summary = None;
            reviewer.feedback = None;
            reviewer.findings.clone_from(&findings);
            None
        })
        .await;
        let data = receipt.evidence().await;
        let decision = &data["review"]["latest_decision"];
        assert_eq!(decision["verdict"], verdict.as_str());
        assert_eq!(decision["policy_snapshot"]["findings_truncated"], true);
        assert_eq!(decision["policy_snapshot"]["findings_count"], 40);
        let saved = decision["findings"].as_array().unwrap();
        assert_eq!(saved.len(), findings.len());
        for (original, item) in findings.iter().zip(saved) {
            assert_eq!(item["line"], original.line.unwrap());
            assert_eq!(item["file"], original.file);
            assert_eq!(item["severity"], "major");
            assert!(
                item["message"]
                    .as_str()
                    .unwrap()
                    .ends_with(atrium_core::redaction::TRUNCATION_SUFFIX)
            );
        }
        let (raw, bytes): (Value, i32) = sqlx::query_as(
            "SELECT c.result#>'{result,reviewer,findings}', octet_length(d.findings::text)
             FROM worker_commands c JOIN review_decisions d ON d.run_id=c.run_id
             WHERE c.run_id=$1 AND c.kind='run_task'",
        )
        .bind(receipt.run)
        .fetch_one(receipt.db.pool())
        .await
        .unwrap();
        assert_eq!(raw, json!(findings));
        assert!(bytes <= 131_072);
        if verdict == ReviewVerdict::Reject {
            let full = findings.iter().cloned().map(Into::into).collect::<Vec<_>>();
            let signature = atrium_core::ReviewFeedbackSignature::compute_parts(
                Some(atrium_core::ReviewVerdict::Reject),
                None,
                None,
                &full,
                None,
                None,
            )
            .unwrap();
            assert_eq!(decision["feedback_signature"], signature);
            assert_eq!(decision["policy_snapshot"]["requires_human_evidence"], true);
            let status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id=$1")
                .bind(receipt.task)
                .fetch_one(receipt.db.pool())
                .await
                .unwrap();
            assert_eq!(status, "blocked");
        } else {
            assert_eq!(data["review"]["awaiting_human"], true);
        }
        receipt.db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn compacted_review_preserves_the_owner_request_for_display_and_retry() {
    let owner = "Requires deployment-owner evidence: signed Linux manifest";
    let receipt = Receipt::record(|result| {
        let reviewer = result.reviewer.as_mut().unwrap();
        reviewer.verdict = Some(ReviewVerdict::Reject);
        reviewer.findings = (1..=40)
            .map(|line| ReviewFinding {
                file: "src/lib.rs".into(),
                line: Some(line),
                severity: if line == 40 {
                    ReviewFindingSeverity::Blocker
                } else {
                    ReviewFindingSeverity::Minor
                },
                message: if line == 40 {
                    format!("{}. {owner}. More detail.", "🚦".repeat(900))
                } else {
                    "🚦".repeat(1_000)
                },
            })
            .collect();
        None
    })
    .await;
    let evidence = receipt.evidence().await;
    let decision = &evidence["review"]["latest_decision"];
    assert_eq!(decision["policy_snapshot"]["requires_human_evidence"], true);
    assert_eq!(decision["policy_snapshot"]["findings_truncated"], true);
    let saved = decision["findings"].as_array().unwrap();
    assert_eq!(saved.len(), 40);
    assert!(saved[39]["message"].as_str().unwrap().contains(owner));
    let feedback =
        atrium_server::runs::load_task_feedback_for_run(receipt.db.pool(), receipt.task, None)
            .await
            .unwrap()
            .unwrap()
            .previous_feedback
            .unwrap();
    assert!(feedback.contains(owner));
    assert!(feedback.contains("src/lib.rs:40"));
    assert!(feedback.chars().count() <= 16_000);
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn retry_feedback_prioritizes_late_blockers_and_owner_requests_over_minor_comments() {
    let owner = "Only the deployment owner can provide the signed Linux manifest";
    let receipt = Receipt::record(|result| {
        let reviewer = result.reviewer.as_mut().unwrap();
        reviewer.verdict = Some(ReviewVerdict::Reject);
        reviewer.feedback = Some("General feedback.".to_owned());
        reviewer.summary = Some(format!("Review. {owner}."));
        reviewer.findings = (1..=20)
            .map(|line| ReviewFinding {
                file: "src/lib.rs".into(),
                line: Some(line),
                severity: if line == 20 {
                    ReviewFindingSeverity::Blocker
                } else {
                    ReviewFindingSeverity::Minor
                },
                message: if line == 20 {
                    "Fix the retry.".to_owned()
                } else {
                    "x".repeat(1000)
                },
            })
            .collect();
        None
    })
    .await;
    let feedback =
        atrium_server::runs::load_task_feedback_for_run(receipt.db.pool(), receipt.task, None)
            .await
            .unwrap()
            .unwrap()
            .previous_feedback
            .unwrap();
    assert!(feedback.contains("src/lib.rs:20: Fix the retry."));
    assert!(feedback.contains(owner));
    assert!(feedback.chars().count() <= 16_000);
    receipt.db.cleanup().await.unwrap();
}

fn blocker(file: &str, line: u32, message: &str) -> ReviewFinding {
    ReviewFinding {
        file: file.to_owned(),
        line: Some(line),
        severity: ReviewFindingSeverity::Blocker,
        message: message.to_owned(),
    }
}

async fn rejection_handoff(findings: Vec<ReviewFinding>, independent: usize) -> (Value, String) {
    let receipt = Receipt::record(|result| {
        let reviewer = result.reviewer.as_mut().unwrap();
        reviewer.verdict = Some(ReviewVerdict::Reject);
        reviewer.feedback = None;
        reviewer.summary = None;
        reviewer.findings.clone_from(&findings);
        None
    })
    .await;
    let evidence = receipt.evidence().await;
    let decision = &evidence["review"]["latest_decision"];
    assert_eq!(decision["findings"], json!(findings));
    let policy = decision["policy_snapshot"].clone();
    assert_eq!(policy["independent_blockers"], independent);
    let feedback =
        atrium_server::runs::load_task_feedback_for_run(receipt.db.pool(), receipt.task, None)
            .await
            .unwrap()
            .unwrap()
            .previous_feedback
            .unwrap();
    assert!(feedback.chars().count() <= 16_000);
    receipt.db.cleanup().await.unwrap();
    (policy, feedback)
}

#[tokio::test]
async fn independent_blockers_ignore_redundant_message_whitespace() {
    let (policy, feedback) = rejection_handoff(
        vec![
            blocker("foo bar.rs", 7, "Fix retry"),
            blocker("foo bar.rs", 7, "Fix  retry"),
            blocker("foo bar.rs", 7, "Fix\t retry"),
        ],
        1,
    )
    .await;
    assert_eq!(policy["action"], "retry");
    assert_eq!(feedback, "- [blocker] foo bar.rs:7: Fix retry");
}

#[tokio::test]
async fn independent_blockers_keep_literal_paths_lines_and_distinct_tails() {
    let common = "x".repeat(3_900);
    let first = format!("{common} first");
    let (_, feedback) = rejection_handoff(
        vec![
            blocker("foo bar.rs", 7, &first),
            blocker("foo  bar.rs", 7, &first),
            blocker("foo bar.rs", 8, &first),
            blocker("foo bar.rs", 7, &format!("{common} second")),
        ],
        4,
    )
    .await;
    assert!(feedback.contains(&format!("foo  bar.rs:7: {first}")));
    assert!(feedback.contains(&format!("foo bar.rs:8: {first}")));
    assert!(feedback.contains(&format!("foo bar.rs:7: {first}")));
    assert!(feedback.contains(&format!("foo bar.rs:7: {common} second")));
}

#[tokio::test]
async fn retry_feedback_repeated_blocker_cannot_displace_another() {
    let long = format!("Fix retry {}", "x".repeat(3_980));
    let mut findings = vec![blocker("a.rs", 1, &long); 4];
    findings.push(blocker("a.rs", 1, &long.replace("Fix retry", "Fix  retry")));
    findings.push(blocker("b.rs", 2, "Restore the lease."));
    let (_, feedback) = rejection_handoff(findings, 2).await;
    assert_eq!(
        feedback,
        format!("- [blocker] a.rs:1: {long}\n- [blocker] b.rs:2: Restore the lease.")
    );
}

#[tokio::test]
async fn retry_feedback_shares_space_across_long_blockers_and_keeps_short_findings() {
    let mut findings: Vec<_> = (1..=6)
        .map(|n| blocker("a.rs", 1, &format!("Fix {} tail-{n}", "🚦".repeat(3_900))))
        .collect();
    let mut major = blocker("b.rs", 2, "Keep this short major.");
    major.severity = ReviewFindingSeverity::Major;
    findings.insert(0, major);
    findings.push(blocker("c.rs", 3, "Keep this short blocker."));
    let (_, feedback) = rejection_handoff(findings, 7).await;
    assert!(feedback.starts_with("- [blocker] a.rs:1: Fix "));
    for n in 1..=6 {
        assert!(feedback.contains(&format!("tail-{n}")));
    }
    assert!(feedback.contains("c.rs:3: Keep this short blocker."));
    assert!(feedback.ends_with("b.rs:2: Keep this short major."));
}

#[tokio::test]
async fn retry_feedback_keeps_owner_requests_from_the_middle_of_long_blockers() {
    let padding = "x".repeat(1_900);
    let findings = (1..=6)
        .map(|line| {
            blocker(
                "release.rs",
                line,
                &format!(
                    "{padding}. Requires deployment-owner evidence: signed manifest {line}. {padding}"
                ),
            )
        })
        .collect();
    let (policy, feedback) = rejection_handoff(findings, 6).await;
    assert_eq!(policy["requires_human_evidence"], true);
    for line in 1..=6 {
        assert!(feedback.contains(&format!("release.rs:{line}: ")));
        assert!(feedback.contains(&format!(
            "Requires deployment-owner evidence: signed manifest {line}."
        )));
    }
}

#[tokio::test]
async fn retry_feedback_prefers_duplicate_with_concrete_owner_request() {
    let request = "Requires deployment-owner evidence: signed Linux manifest.";
    let (policy, feedback) = rejection_handoff(
        vec![
            blocker("a.rs", 1, &format!("Review {request}")),
            blocker("a.rs", 1, &format!("Review\n{request}")),
        ],
        1,
    )
    .await;
    assert_eq!(policy["requires_human_evidence"], true);
    assert_eq!(feedback, format!("- [blocker] a.rs:1: Review\n{request}"));
}

#[tokio::test]
async fn historical_usage_uses_only_billed_phases_then_legacy_observations_then_columns() {
    let receipt = Receipt::record(|_| None).await;
    sqlx::query("UPDATE runs SET tokens_in=12, tokens_out=NULL, cost_usd=0 WHERE id=$1")
        .bind(receipt.run)
        .execute(receipt.db.pool())
        .await
        .unwrap();
    for (stored, totals, status) in [
        (
            json!({"result":{"agent":{"stats":{"ai_usage":{
                "agent":{"input_tokens":8,"output_tokens":4,"tokens_known":false,
                         "input_tokens_known":false,"output_tokens_known":true},
                "reviewer":{"input_tokens":2,"output_tokens":0,"tokens_known":true,"cost_micros":1},
                "debug":{"input_tokens":999}
            }}}}, "usage":{"input_tokens":999,"output_tokens":999,"cost_micros":999}}),
            [10, 4, 1],
            ["partial", "known", "partial"],
        ),
        (
            json!({"result":{"agent":{"stats":{"ai_usage":{"agent":{
                "input_tokens":10,"output_tokens":4,"cost_micros":0,
                "tokens_known":false,"input_tokens_known":true,"output_tokens_known":true,
                "cost_known":"yes"
            }}}}}}),
            [10, 4, 0],
            ["partial", "partial", "partial"],
        ),
        (
            json!({"result":{"agent":{"usage":{"input_tokens":99}}}, "usage":{
                "input_tokens":0,"output_tokens":8,"cost_known":false,"cost_micros":0}}),
            [0, 8, 0],
            ["known", "known", "partial"],
        ),
        (
            json!({"result":{"agent":{"usage":{"input_tokens":0,"output_tokens":0,"cost_micros":0}}}}),
            [0, 0, 0],
            ["known", "known", "known"],
        ),
        (
            json!({"result":{"agent":{"stats":{"ai_usage":{"agent":{},"not_billed":{"input_tokens":9}}}}}}),
            [0, 0, 0],
            ["unknown", "unknown", "unknown"],
        ),
        (
            json!({"result":{"agent":{"stats":{"ai_usage":{"debug":{"input_tokens":999}}}}}}),
            [12, 0, 0],
            ["known", "unknown", "known"],
        ),
    ] {
        sqlx::query("UPDATE worker_commands SET result=$2 WHERE run_id=$1 AND kind='run_task'")
            .bind(receipt.run)
            .bind(&stored)
            .execute(receipt.db.pool())
            .await
            .unwrap();
        let evidence = receipt.evidence().await;
        for (i, key) in ["input_tokens", "output_tokens", "cost_micros"]
            .iter()
            .enumerate()
        {
            assert_eq!(evidence["usage"][*key], totals[i], "{stored} / {key}");
            assert_eq!(
                evidence["usage_status"][*key], status[i],
                "{stored} / {key}"
            );
        }
        receipt.assert_listings(&evidence).await;
    }
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn historical_partial_verify_has_no_output_from_a_later_failure() {
    let receipt = Receipt::record(|result| {
        Some(fail(
            result,
            FailureReason::ReviewerConfigFailed,
            "Reviewer unavailable.",
        ))
    })
    .await;
    sqlx::query(
        "UPDATE runs SET verify_output='Reviewer unavailable.', verify_exit_code=NULL WHERE id=$1",
    )
    .bind(receipt.run)
    .execute(receipt.db.pool())
    .await
    .unwrap();
    for step in [
        json!({"exit_code":0, "timed_out":false}),
        json!({"exit_code":0, "timed_out":false, "output":null}),
    ] {
        sqlx::query("UPDATE worker_commands SET result=jsonb_set(result,'{result,verify}',$2) WHERE run_id=$1 AND kind='run_task'")
            .bind(receipt.run).bind(step).execute(receipt.db.pool()).await.unwrap();
        let data = receipt.evidence().await;
        assert!(data["verify"].get("output").is_none(), "{}", data["verify"]);
        assert_eq!(data["verify"]["passed"], true);
        assert_eq!(data["verify"]["exit_code"], 0);
        assert_eq!(data["failure"]["message"], "Reviewer unavailable.");
        receipt.assert_listings(&data).await;
    }
    assert_eq!(
        receipt.output().await.as_deref(),
        Some("Reviewer unavailable.")
    );
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn historical_file_paths_are_redacted_before_returning_http_evidence() {
    let receipt = Receipt::record(|_| None).await;
    let files = json!(["src/code.rs", "password=TEST_ReviewSecret", "p".repeat(513)]);
    sqlx::query("UPDATE worker_commands SET result=jsonb_set(result,'{result,changed_files}',$2) WHERE run_id=$1 AND kind='run_task'")
        .bind(receipt.run).bind(&files).execute(receipt.db.pool()).await.unwrap();
    let data = receipt.evidence().await;
    assert_eq!(data["changed_files"][0], "src/code.rs");
    assert_eq!(data["changed_files"][1], "password=[REDACTED]");
    assert_eq!(
        data["changed_files"][2].as_str().unwrap().chars().count(),
        512
    );
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn historical_reviewer_diagnostic_cannot_replace_an_empty_or_full_verify_output() {
    for output in ["", "✓".repeat(16_384).as_str()] {
        let receipt = Receipt::record(|result| {
            result.verify.as_mut().unwrap().output = output.to_owned();
            Some(fail(
                result,
                FailureReason::ReviewerConfigFailed,
                "Reviewer unavailable.",
            ))
        })
        .await;
        assert_eq!(receipt.output().await.as_deref(), Some(output));
        // Recreate the legacy row while keeping the original command receipt intact.
        sqlx::query("UPDATE runs SET verify_output='Reviewer unavailable.' WHERE id=$1")
            .bind(receipt.run)
            .execute(receipt.db.pool())
            .await
            .unwrap();
        let data = receipt.evidence().await;
        assert_eq!(data["verify"]["output"], output);
        assert_eq!(data["verify"]["output_truncated"], false);
        assert_eq!(data["verify"]["passed"], true);
        assert_eq!(data["failure"]["message"], "Reviewer unavailable.");
        receipt.assert_listings(&data).await;
        assert_eq!(
            receipt.output().await.as_deref(),
            Some("Reviewer unavailable.")
        );
        receipt.db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn historical_pre_verify_diagnostic_is_absent_from_detail_and_lists() {
    let receipt = Receipt::record(|result| {
        result.verify = None;
        Some(fail(
            result,
            FailureReason::ConfigurationFailed,
            "Missing configuration.",
        ))
    })
    .await;
    sqlx::query("UPDATE runs SET verify_output='Missing configuration.' WHERE id=$1")
        .bind(receipt.run)
        .execute(receipt.db.pool())
        .await
        .unwrap();
    let data = receipt.evidence().await;
    assert!(data.get("verify").is_none());
    receipt.assert_listings(&data).await;
    assert_eq!(
        receipt.output().await.as_deref(),
        Some("Missing configuration.")
    );
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn missing_step_metadata_stays_unknown_and_flat_legacy_timing_still_works() {
    let receipt = Receipt::record(|_| None).await;
    let partial = json!({"payload":{"run_task":{
        "verify":{"command":"verify.sh","output":"tests passed","exit_code":0},
        "agent":{"duration_ms":999}, "duration_ms":900, "timed_out":true
    }}});
    for (inner, timing) in [
        (partial, None),
        (
            json!({"summary":"Early worker", "duration_ms":72, "timed_out":false}),
            Some(72),
        ),
        (
            json!({"summary":"No timing", "agent":{"duration_ms":77}}),
            None,
        ),
    ] {
        sqlx::query("UPDATE worker_commands SET result=jsonb_set(result,'{result}',$2) WHERE run_id=$1 AND kind='run_task'")
            .bind(receipt.run).bind(inner).execute(receipt.db.pool()).await.unwrap();
        let data = receipt.evidence().await;
        assert_eq!(data["verify"]["output"], "tests passed");
        assert_eq!(data["verify"]["passed"], true);
        assert_eq!(data["verify"]["duration_ms"], json!(timing));
        assert_eq!(data["verify"]["timed_out"], json!(timing.map(|_| false)));
        assert!(data["verify"].get("output_truncated").is_none());
    }
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn timeout_outweighs_zero_exit_and_unrelated_provider_diagnostics() {
    for typed_failure in [true, false] {
        let receipt = Receipt::record(|result| {
            let verify = result.verify.as_mut().unwrap();
            verify.timed_out = true;
            verify.exit_code = Some(0);
            let mut error = fail(result, FailureReason::VerifyFailed, "Verify timed out.");
            error
                .details
                .insert("configuration_error_code".into(), json!("provider.auth"));
            if typed_failure {
                result
                    .failure
                    .as_mut()
                    .unwrap()
                    .diagnostics
                    .clone_from(&error.details);
            } else {
                result.failure = None;
            }
            Some(error)
        })
        .await;
        let data = receipt.evidence().await;
        assert_eq!(data["verify"]["exit_code"], 0);
        assert_eq!(data["verify"]["passed"], false);
        assert_eq!(data["verify"]["timed_out"], true);
        receipt.assert_listings(&data).await;
        assert_eq!(data["failure"]["reason"], "timeout");
        assert_eq!(data["failure"]["class"], "infrastructure");
        assert_eq!(data["failure"]["provider_auth_required"], false);
        assert_eq!(
            receipt.event("run.infrastructure_failure").await["attempts_used"],
            0
        );
        assert_eq!(receipt.notices().await.len(), 0);
        receipt.db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn worktree_failure_with_an_unrelated_outer_marker_never_requests_provider_sign_in() {
    let receipt = Receipt::record(|result| {
        result.verify = None;
        let mut error = fail(
            result,
            FailureReason::WorktreeFailed,
            "Failed to prepare checkout.",
        );
        error
            .details
            .insert("provider_auth_required".into(), json!(true));
        Some(error)
    })
    .await;
    let data = receipt.evidence().await;
    assert_eq!(data["failure"]["reason"], "worktree_failed");
    assert_eq!(data["failure"]["provider_auth_required"], false);
    assert!(data.get("verify").is_none());
    assert_eq!(receipt.notices().await.len(), 0);
    receipt.db.cleanup().await.unwrap();
}

#[tokio::test]
async fn compacted_configuration_code_survives_each_copy_without_a_sign_in_notice() {
    for source in ["command", "reviewer", "run"] {
        let receipt = Receipt::record(|result| {
            let mut reviewer = result.reviewer.take().unwrap();
            let mut error = fail(
                result,
                FailureReason::ReviewerConfigFailed,
                "Reviewer unavailable.",
            );
            let mut details = serde_json::Map::new();
            details.insert("opencode_error_code".into(), json!("provider.config"));
            match source {
                "command" => error.details = details,
                "reviewer" => {
                    reviewer.verdict = None;
                    reviewer.failure = Some(CommandError {
                        details,
                        ..error.clone()
                    });
                    result.reviewer = Some(reviewer);
                }
                _ => result.failure.as_mut().unwrap().diagnostics = details,
            }
            Some(error)
        })
        .await;
        let event = receipt.event("run.configuration_blocked").await;
        assert_eq!(event["attention_reason"], "reviewer_config_failed");
        assert_eq!(event["attempts_used"], 0);
        assert_eq!(event["provider_auth_required"], false);
        assert!(
            event["next_step"]
                .as_str()
                .is_some_and(|s| s.contains("provider configuration")),
            "{source}"
        );
        let count: i32 = sqlx::query_scalar(
            "SELECT consecutive_configuration_failures FROM project_loops WHERE project_id=$1",
        )
        .bind(receipt.project)
        .fetch_one(receipt.db.pool())
        .await
        .unwrap();
        assert_eq!(count, 1, "{source} after replay");
        assert_eq!(
            receipt.evidence().await["failure"]["provider_auth_required"],
            false
        );
        assert_eq!(receipt.notices().await.len(), 0);
        receipt.db.cleanup().await.unwrap();
    }
}
