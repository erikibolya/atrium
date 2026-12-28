//! Hub task mutations must use the displayed revision and remain authorized until commit.
//! A failed composer submission must leave neither a partial task nor an attachment.

mod p7_03_support;
mod support;

use axum::http::{HeaderMap, Method, StatusCode, header};
use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_pat, dt, insert_artifact, login, seed_account,
    seed_project, seed_task, send_json,
};
use serde_json::{Value, json};
use support::db::{TestDatabase, during_write, migrated_test_db_or_skip, with_one_connection};
use uuid::Uuid;

struct Hub {
    app: TestApp,
    project: Uuid,
    manager: Uuid,
    task: Uuid,
    headers: HeaderMap,
}

impl Hub {
    async fn new(db: &TestDatabase) -> Self {
        let app = TestApp::new(db, dt("2026-12-16T12:00:00.000Z"));
        let pool = &app.pool;
        let manager = seed_account(pool, "manager@example.test", "member").await;
        let project = seed_project(pool, "hub", "Hub", manager).await;
        add_membership(pool, project, manager, "manager", manager).await;
        let task = seed_task(pool, project, "Original", "backlog", 0, 0, 5, 5).await;
        let (file, _, _) = insert_artifact(&app, project, "original.txt", b"Original").await;
        sqlx::query("UPDATE artifacts SET task_id=$2 WHERE id=$1")
            .bind(file)
            .bind(task)
            .execute(pool)
            .await
            .unwrap();
        let headers = login(&app, "manager@example.test").await.mutation_headers();
        Self {
            app,
            project,
            manager,
            task,
            headers,
        }
    }

    async fn state(&self) -> Value {
        let mut stored: Value = sqlx::query_scalar(
            "SELECT jsonb_build_object(
                'tasks',(SELECT jsonb_agg(to_jsonb(t) ORDER BY id) FROM tasks t WHERE project_id=$1),
                'files',(SELECT jsonb_agg(to_jsonb(a) ORDER BY id) FROM artifacts a WHERE project_id=$1),
                'commands',(SELECT count(*) FROM worker_commands WHERE project_id=$1),
                'waits',(SELECT count(*) FROM budget_waits WHERE project_id=$1),
                'reservations',(SELECT count(*) FROM budget_reservations WHERE project_id=$1),
                'receipts',(SELECT count(*) FROM delete_receipts WHERE project_id=$1),
                'jobs',(SELECT count(*) FROM delete_cleanup_jobs WHERE project_id=$1),
                'events',(SELECT count(*) FROM events WHERE project_id=$1),
                'audit',(SELECT count(*) FROM audit_events WHERE project_id=$1 AND action LIKE 'task.%'),
                'uploads',(SELECT count(*) FROM audit_events WHERE project_id=$1 AND action LIKE 'artifact.%'))",
        )
        .bind(self.project)
        .fetch_one(&self.app.pool)
        .await
        .unwrap();
        let store = self.app.state.artifact_store();
        stored["blobs"] = json!(store.scan_stored_blobs().unwrap().len());
        stored["staged"] = json!(store.count_temp_files().unwrap());
        stored
    }

    fn task_path(&self) -> String {
        format!("/api/v1/tasks/{}", self.task)
    }

    fn intake(&self) -> String {
        format!("/api/v1/projects/{}/intake", self.project)
    }

    async fn revoke(&self) {
        sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
            .bind(self.manager)
            .fetch_one(&self.app.pool)
            .await
            .unwrap();
    }

    async fn require_approval(&self, approver: Uuid) {
        sqlx::query("UPDATE project_memberships SET task_approver_id=$3 WHERE project_id=$1 AND account_id=$2 RETURNING role")
            .bind(self.project).bind(self.manager).bind(approver).fetch_one(&self.app.pool).await.unwrap();
    }
}

fn submission() -> Value {
    json!({
        "message":"New task\nCheck both files",
        "attachments":[
            {"filename":"one.txt","data_base64":"b25l"},
            {"filename":"two.txt","data_base64":"dHdv"}
        ]
    })
}

#[tokio::test]
async fn backlog_create_requires_the_original_session_at_the_audit_write() {
    let Some(db) = migrated_test_db_or_skip("backlog_create").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let before = h.state().await;
    let response = during_write(
        &h.app.pool,
        "audit_events",
        send_json(
            &h.app,
            Method::POST,
            &format!("/api/v1/projects/{}/tasks", h.project),
            h.headers.clone(),
            Some(&json!({"title":"Unconfirmed"})),
        ),
        h.revoke(),
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert_eq!(h.state().await, before);
}

#[tokio::test]
async fn editing_requires_the_original_token_at_the_audit_write() {
    let Some(db) = migrated_test_db_or_skip("task_edit").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let (token, id) = create_pat(
        &h.app.pool,
        h.manager,
        &[h.project],
        &["task:write"],
        false,
        "editor",
    )
    .await;
    let before = h.state().await;
    let response = during_write(&h.app.pool, "audit_events", send_json(
        &h.app, Method::PATCH, &h.task_path(), bearer_headers(&token),
        Some(&json!({"title":"Changed","expected_revision":1}))
    ), async {
        sqlx::query("UPDATE personal_access_tokens SET scopes=ARRAY['task:read'] WHERE id=$1 RETURNING id")
            .bind(id).fetch_one(&h.app.pool).await.unwrap();
    }).await;
    assert_eq!(response.status, StatusCode::FORBIDDEN);
    assert_eq!(h.state().await, before);
}

#[tokio::test]
async fn removing_the_last_child_cannot_submit_its_unapproved_parent_for_acceptance() {
    let Some(db) = migrated_test_db_or_skip("hub_pending_parent").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let author = seed_account(&h.app.pool, "author@example.test", "member").await;
    add_membership(&h.app.pool, h.project, author, "member", h.manager).await;
    let parent = seed_task(
        &h.app.pool,
        h.project,
        "Original goal",
        "backlog",
        0,
        0,
        5,
        5,
    )
    .await;
    sqlx::query("UPDATE tasks SET pending_approver_id=$1,created_by=$2,parent_id=CASE WHEN id=$4 THEN $3 END WHERE id IN ($3,$4)")
        .bind(h.manager).bind(author).bind(parent).bind(h.task).execute(&h.app.pool).await.unwrap();
    let snapshot = async || {
        sqlx::query_scalar::<_, Value>("SELECT to_jsonb(t) FROM tasks t WHERE id=$1")
            .bind(parent)
            .fetch_one(&h.app.pool)
            .await
            .unwrap()
    };
    let before = snapshot().await;
    let unrelated = send_json(
        &h.app,
        Method::POST,
        &format!("/api/v1/projects/{}/tasks", h.project),
        h.headers.clone(),
        Some(&json!({"title":"Other submission","parent_id":parent})),
    )
    .await;
    assert_eq!(unrelated.status, StatusCode::UNPROCESSABLE_ENTITY);
    let removed = send_json(
        &h.app,
        Method::DELETE,
        &h.task_path(),
        h.headers.clone(),
        None,
    )
    .await;
    assert_eq!(removed.status, StatusCode::OK, "{}", removed.text);
    assert_eq!(snapshot().await, before);
    assert_eq!(h.state().await["commands"], 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delete_checks_the_locked_revision_and_keeps_files_on_conflict() {
    let Some(db) = migrated_test_db_or_skip("task_delete_revision").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let before = h.state().await;
    let delete = async |revision: &str| {
        let mut headers = h.headers.clone();
        headers.insert(header::IF_MATCH, revision.parse().unwrap());
        send_json(&h.app, Method::DELETE, &h.task_path(), headers, None).await
    };
    let stale = delete("W/\"2\"").await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale.body["error"]["details"]["revision"], 1);
    delete("invalid")
        .await
        .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(h.state().await, before);
    let accepted = delete("W/\"1\"").await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    let after = h.state().await;
    assert_eq!(after["tasks"][0]["revision"], 2);
    assert!(after["tasks"][0]["deleted_at"].is_string());
    assert!(after["files"][0]["deleted_at"].is_string());
    assert_eq!(after["audit"], 1);
    assert_eq!(after["receipts"], 0);
}

#[tokio::test]
async fn delete_requires_the_original_session_at_the_audit_write() {
    let Some(db) = migrated_test_db_or_skip("task_delete_session").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let before = h.state().await;
    let response = during_write(
        &h.app.pool,
        "audit_events",
        send_json(
            &h.app,
            Method::DELETE,
            &h.task_path(),
            h.headers.clone(),
            None,
        ),
        h.revoke(),
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert_eq!(h.state().await, before);
}

#[tokio::test]
async fn permanent_delete_needs_manager_rights_at_the_audit_write() {
    let Some(db) = migrated_test_db_or_skip("permanent_delete_role").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let before = h.state().await;
    let response = during_write(&h.app.pool, "audit_events", send_json(
        &h.app, Method::POST, &format!("{}/permanent-delete", h.task_path()), h.headers.clone(),
        Some(&json!({"confirmation":"Original","expected_revision":1}))
    ), async {
        sqlx::query("UPDATE project_memberships SET role='member' WHERE project_id=$1 AND account_id=$2 RETURNING role")
            .bind(h.project).bind(h.manager).fetch_one(&h.app.pool).await.unwrap();
    }).await;
    assert_eq!(response.status, StatusCode::FORBIDDEN);
    assert_eq!(h.state().await, before);
}

#[tokio::test]
async fn permanent_delete_and_receipt_replay_require_task_write_for_the_same_project() {
    let Some(db) = migrated_test_db_or_skip("permanent_delete_scope").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let pool = &h.app.pool;
    let second = seed_project(pool, "second", "Second", h.manager).await;
    add_membership(pool, second, h.manager, "manager", h.manager).await;
    let issue = async |project, scope, name| {
        let (value, _) = create_pat(pool, h.manager, &[project], &[scope], false, name).await;
        bearer_headers(&value)
    };
    let reader = issue(h.project, "task:read", "reader").await;
    let other = issue(second, "task:write", "other").await;
    let writer = issue(h.project, "task:write", "writer").await;
    let remove = async |headers| {
        send_json(
            &h.app,
            Method::POST,
            &format!("{}/permanent-delete", h.task_path()),
            headers,
            Some(&json!({"confirmation":"Original","expected_revision":1})),
        )
        .await
    };
    for replay in [false, true] {
        let before = h.state().await;
        remove(reader.clone())
            .await
            .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
        remove(other.clone())
            .await
            .assert_error(StatusCode::NOT_FOUND, "not_found");
        assert_eq!(h.state().await, before);
        let permitted = remove(writer.clone()).await;
        assert_eq!(permitted.status, StatusCode::OK, "{}", permitted.text);
        assert_eq!(permitted.body["already_deleted"], replay);
        let after = h.state().await;
        assert_eq!(after["receipts"], 1);
        assert_eq!(after["jobs"], 1);
        assert_eq!(after["audit"], 1);
    }
}

#[tokio::test]
async fn intake_does_not_publish_a_task_or_either_file_if_the_second_file_exceeds_quota() {
    let Some(db) = migrated_test_db_or_skip("intake_atomic_quota").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let before = h.state().await;
    sqlx::query("INSERT INTO project_artifact_quotas(project_id,max_count) VALUES ($1,2)")
        .bind(h.project)
        .execute(&h.app.pool)
        .await
        .unwrap();
    let submit = async || {
        send_json(
            &h.app,
            Method::POST,
            &h.intake(),
            h.headers.clone(),
            Some(&submission()),
        )
        .await
    };
    let rejected = submit().await;
    rejected.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(rejected.body["error"]["details"]["limit"], "project_count");
    assert_eq!(h.state().await, before);
    sqlx::query("UPDATE project_artifact_quotas SET max_count=3 WHERE project_id=$1")
        .bind(h.project)
        .execute(&h.app.pool)
        .await
        .unwrap();
    let accepted = with_one_connection(&h.app.pool, submit()).await;
    assert_eq!(accepted.status, StatusCode::CREATED, "{}", accepted.text);
    assert_eq!(accepted.body["task"]["status"], "ready");
    assert_eq!(accepted.body["artifacts"][0]["filename"], "one.txt");
    assert_eq!(accepted.body["artifacts"][1]["filename"], "two.txt");
    let after = h.state().await;
    assert_eq!(after["tasks"].as_array().unwrap().len(), 2);
    assert_eq!(after["files"].as_array().unwrap().len(), 3);
    assert_eq!(after["commands"], 1);
    assert_eq!(after["reservations"], 1);
    assert_eq!(after["blobs"], 3);
    assert_eq!(after["staged"], 0);
}

#[tokio::test]
async fn intake_rechecks_the_session_after_queueing_before_publishing_either_file() {
    let Some(db) = migrated_test_db_or_skip("intake_atomic_access").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let before = h.state().await;
    let response = during_write(
        &h.app.pool,
        "worker_commands",
        send_json(
            &h.app,
            Method::POST,
            &h.intake(),
            h.headers.clone(),
            Some(&submission()),
        ),
        h.revoke(),
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert_eq!(h.state().await, before);
}

#[tokio::test]
async fn held_intake_rechecks_membership_before_publishing_any_attachment() {
    let Some(db) = migrated_test_db_or_skip("intake_held_access").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let pool = &h.app.pool;
    let approver = seed_account(pool, "approver@example.test", "owner").await;
    sqlx::query("UPDATE project_memberships SET task_approver_id=$2 WHERE project_id=$1")
        .bind(h.project)
        .bind(approver)
        .execute(pool)
        .await
        .unwrap();
    let before = h.state().await;
    let response = during_write(pool, "artifacts", send_json(
        &h.app, Method::POST, &h.intake(), h.headers.clone(), Some(&submission())
    ), async {
        sqlx::query("DELETE FROM project_memberships WHERE project_id=$1 AND account_id=$2 RETURNING role")
            .bind(h.project).bind(h.manager).fetch_one(pool).await.unwrap();
    }).await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(h.state().await, before);
}

#[tokio::test]
async fn intake_refusal_by_budget_keeps_the_form_safe_to_submit_again() {
    use atrium_core::budget::BudgetLimit;
    use atrium_server::budgets::{BudgetActor, BudgetLimitService, ReplaceBudgetLimitsInput};
    let Some(db) = migrated_test_db_or_skip("intake_budget_refusal").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let limits = BudgetLimitService::new(h.app.pool.clone());
    let set = async |tokens| {
        limits
            .replace_limits(
                h.project,
                &ReplaceBudgetLimitsInput {
                    project_limit: BudgetLimit::new(None, tokens),
                    daily_limit: BudgetLimit::default(),
                    task_limits: Vec::new(),
                    expected_revision: None,
                    if_match: None,
                },
                h.app.clock.current(),
                None,
                &BudgetActor::system(),
            )
            .await
            .unwrap();
    };
    let submit = async || {
        send_json(
            &h.app,
            Method::POST,
            &h.intake(),
            h.headers.clone(),
            Some(&submission()),
        )
        .await
    };
    set(Some(1)).await;
    let before = h.state().await;
    let refused = submit().await;
    refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(
        refused.body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("budget")
    );
    assert_eq!(h.state().await, before);
    set(None).await;
    let retry = submit().await;
    assert_eq!(retry.status, StatusCode::CREATED, "{}", retry.text);
    let stored = h.state().await;
    assert_eq!(stored["tasks"].as_array().unwrap().len(), 2);
    assert_eq!(stored["files"].as_array().unwrap().len(), 3);
    assert_eq!(stored["commands"], 1);
    assert_eq!(stored["reservations"], 1);
    assert_eq!(stored["blobs"], 3);
    assert_eq!(stored["staged"], 0);
}

#[tokio::test]
async fn a_new_approval_requirement_during_admission_blocks_direct_execution() {
    let Some(db) = migrated_test_db_or_skip("intake_approval_change").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let pool = &h.app.pool;
    let approver = seed_account(pool, "approver@example.test", "owner").await;
    let before = h.state().await;
    let submit = async || {
        send_json(
            &h.app,
            Method::POST,
            &h.intake(),
            h.headers.clone(),
            Some(&submission()),
        )
        .await
    };
    let stale = during_write(
        pool,
        "worker_commands",
        submit(),
        h.require_approval(approver),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(h.state().await, before);
    let retry = with_one_connection(pool, submit()).await;
    assert_eq!(retry.status, StatusCode::CREATED, "{}", retry.text);
    assert_eq!(
        retry.body["task"]["pending_approver_id"],
        approver.to_string()
    );
    assert_eq!(retry.body["task"]["status"], "backlog");
    let stored = h.state().await;
    assert_eq!(stored["tasks"].as_array().unwrap().len(), 2);
    assert_eq!(stored["files"].as_array().unwrap().len(), 3);
    assert_eq!(stored["commands"], 0);
    assert_eq!(stored["reservations"], 0);
    assert_eq!(stored["blobs"], 3);
    assert_eq!(stored["staged"], 0);
}

#[tokio::test]
async fn requiring_approval_during_a_patch_cannot_modify_an_approved_task() {
    let Some(db) = migrated_test_db_or_skip("task_edit_approval_change").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let pool = &h.app.pool;
    let approver = seed_account(pool, "approver@example.test", "owner").await;
    let before = h.state().await;
    let response = during_write(
        pool,
        "audit_events",
        send_json(
            &h.app,
            Method::PATCH,
            &h.task_path(),
            h.headers.clone(),
            Some(&json!({"description":"Late edit","expected_revision":1})),
        ),
        h.require_approval(approver),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(h.state().await, before);
}

#[tokio::test]
async fn backlog_create_must_record_the_current_approver() {
    let Some(db) = migrated_test_db_or_skip("task_create_approval_change").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let pool = &h.app.pool;
    let approver = seed_account(pool, "approver@example.test", "owner").await;
    let before = h.state().await;
    let submit = async || {
        send_json(
            &h.app,
            Method::POST,
            &format!("/api/v1/projects/{}/tasks", h.project),
            h.headers.clone(),
            Some(&json!({"title":"Backlog submission"})),
        )
        .await
    };
    let response = during_write(pool, "audit_events", submit(), h.require_approval(approver)).await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(h.state().await, before);
    let accepted = submit().await;
    assert_eq!(accepted.status, StatusCode::OK);
    assert_eq!(accepted.body["pending_approver_id"], approver.to_string());
    let id = accepted.body["id"].as_str().unwrap();
    let edited = send_json(
        &h.app,
        Method::PATCH,
        &format!("/api/v1/tasks/{id}"),
        h.headers.clone(),
        Some(&json!({"title":"My pending draft", "expected_revision":1})),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    let stored = h.state().await;
    assert!(
        stored["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == id
                && t["title"] == "My pending draft"
                && t["revision"] == 2
                && t["pending_approver_id"] == approver.to_string()
                && t["status"] == "backlog")
    );
    assert_eq!(stored["commands"], 0);
}

#[tokio::test]
async fn retry_guidance_also_requires_current_edit_rights() {
    let Some(db) = migrated_test_db_or_skip("task_feedback_approval_change").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let pool = &h.app.pool;
    let approver = seed_account(pool, "approver@example.test", "owner").await;
    let before = h.state().await;
    let response = during_write(
        pool,
        "audit_events",
        send_json(
            &h.app,
            Method::PATCH,
            &format!("{}/feedback", h.task_path()),
            h.headers.clone(),
            Some(&json!({"retry_guidance":"Late edit","expected_revision":1})),
        ),
        h.require_approval(approver),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(h.state().await, before);
}

#[tokio::test]
async fn split_cannot_leave_one_child_without_the_new_approver() {
    let Some(db) = migrated_test_db_or_skip("task_split_approval_change").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let pool = &h.app.pool;
    let approver = seed_account(pool, "approver@example.test", "owner").await;
    sqlx::query("UPDATE tasks SET status='blocked' WHERE id=$1")
        .bind(h.task)
        .execute(pool)
        .await
        .unwrap();
    let before = h.state().await;
    let response = during_write(pool, "audit_events", send_json(
        &h.app, Method::POST, &format!("{}/split", h.task_path()), h.headers.clone(),
        Some(&json!({"children":[{"key":"form","title":"Check the form"},{"key":"save","title":"Check persistence"}],"expected_revision":1}))
    ), h.require_approval(approver)).await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(h.state().await, before);
}

#[tokio::test]
async fn a_bad_shared_blob_cannot_publish_the_other_intake_file() {
    let Some(db) = migrated_test_db_or_skip("intake_corrupt_dedup").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let (_, key, _) = insert_artifact(&h.app, h.project, "reused.txt", b"two").await;
    let path = h.app.artifact_root.join(key);
    std::fs::write(&path, b"bad").unwrap();
    let before = h.state().await;
    let refused = send_json(
        &h.app,
        Method::POST,
        &h.intake(),
        h.headers.clone(),
        Some(&submission()),
    )
    .await;
    refused.assert_error(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable");
    assert_eq!(std::fs::read(path).unwrap(), b"bad");
    assert_eq!(h.state().await, before);
}

#[tokio::test]
async fn a_late_io_failure_removes_only_new_files_and_keeps_shared_bytes() {
    let Some(db) = migrated_test_db_or_skip("intake_io_rollback").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let (_, key, _) = insert_artifact(&h.app, h.project, "reused.txt", b"one").await;
    let shared = h.app.artifact_root.join(key);
    let mut body = submission();
    body["attachments"].as_array_mut().unwrap().extend([
        json!({"filename":"duplicate.txt","data_base64":"dHdv"}),
        json!({"filename":"late.txt","data_base64":"bGF0ZQ=="}),
    ]);
    let submit = async || {
        send_json(
            &h.app,
            Method::POST,
            &h.intake(),
            h.headers.clone(),
            Some(&body),
        )
        .await
    };
    let before = h.state().await;
    let refused = during_write(&h.app.pool, "worker_commands", submit(), async {
        let last = std::fs::read_dir(h.app.artifact_root.join(".tmp"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| std::fs::read(path).unwrap() == b"late")
            .unwrap();
        std::fs::remove_file(last).unwrap();
    })
    .await;
    refused.assert_error(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable");
    assert_eq!(std::fs::read(&shared).unwrap(), b"one");
    assert_eq!(h.state().await, before);
    let accepted = submit().await;
    assert_eq!(accepted.status, StatusCode::CREATED, "{}", accepted.text);
    let stored = h.state().await;
    assert_eq!(stored["blobs"], 4);
    assert_eq!(stored["files"].as_array().unwrap().len(), 6);
    assert_eq!(stored["staged"], 0);
    assert_eq!(std::fs::read(shared).unwrap(), b"one");
}

#[tokio::test]
async fn a_changed_staging_file_is_never_installed_as_verified_content() {
    let Some(db) = migrated_test_db_or_skip("intake_changed_staging").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let before = h.state().await;
    let refused = during_write(
        &h.app.pool,
        "worker_commands",
        send_json(
            &h.app,
            Method::POST,
            &h.intake(),
            h.headers.clone(),
            Some(&submission()),
        ),
        async {
            let last = std::fs::read_dir(h.app.artifact_root.join(".tmp"))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| std::fs::read(path).unwrap() == b"two")
                .unwrap();
            std::fs::write(last, b"bad").unwrap();
        },
    )
    .await;
    refused.assert_error(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable");
    assert_eq!(h.state().await, before);
}

#[tokio::test]
async fn permanent_delete_hides_a_project_outside_the_token_grant_before_role_checks() {
    let Some(db) = migrated_test_db_or_skip("permanent_delete_hidden").await else {
        return;
    };
    let h = Hub::new(&db).await;
    let pool = &h.app.pool;
    let other = seed_project(pool, "other", "Other", h.manager).await;
    let member = seed_account(pool, "member@example.test", "member").await;
    add_membership(pool, other, member, "manager", h.manager).await;
    add_membership(pool, h.project, member, "member", h.manager).await;
    let (token, _) = create_pat(pool, member, &[other], &["task:write"], false, "other").await;
    let before = h.state().await;
    let response = send_json(
        &h.app,
        Method::POST,
        &format!("{}/permanent-delete", h.task_path()),
        bearer_headers(&token),
        Some(&json!({"confirmation":"Original"})),
    )
    .await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(h.state().await, before);
}
